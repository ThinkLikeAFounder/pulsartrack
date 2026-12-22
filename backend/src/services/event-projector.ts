import prisma from "../db/prisma";
import { logger } from "../lib/logger";

type EventRecord = Record<string, unknown>;

const LEDGER_CLOSE_SECONDS = 5;

const SCVAL_KINDS = new Set([
  "vec",
  "map",
  "i128",
  "u128",
  "i64",
  "u64",
  "i32",
  "u32",
  "string",
  "symbol",
  "address",
  "contract",
  "bool",
]);
const MAX_DURATION_LEDGERS = 100_000;

function decodeScValKind(kind: string, inner: unknown): unknown {
  switch (kind) {
    case "vec": {
      if (Array.isArray(inner)) return inner.map(decodeScVal);
      if (inner && typeof inner === "object" && "toArray" in inner) {
        const arr = (inner as { toArray: () => unknown[] }).toArray();
        return Array.isArray(arr) ? arr.map(decodeScVal) : [];
      }
      return [];
    }
    case "map": {
      if (!Array.isArray(inner)) return {};
      const result: EventRecord = {};
      for (const entry of inner) {
        const pair = record(entry);
        const key = decodeScVal(pair.key ?? pair.k);
        if (typeof key === "string" || typeof key === "number" || typeof key === "bigint") {
          result[String(key)] = decodeScVal(pair.val ?? pair.v);
        }
      }
      return result;
    }
    case "i128":
    case "u128": {
      const parts = record(inner);
      return (BigInt(String(parts.hi ?? 0)) << 64n) + BigInt(String(parts.lo ?? 0));
    }
    case "i64":
    case "u64":
    case "i32":
    case "u32":
      return BigInt(String(inner));
    case "string":
    case "symbol":
    case "address":
    case "contract":
      return String(inner);
    case "bool":
      return Boolean(inner);
    default:
      return inner;
  }
}

function decodeScVal(value: unknown): unknown {
  if (value === null || typeof value !== "object") return value;
  const obj = value as Record<string, unknown>;
  if (typeof obj.switch === "function") {
    const kind = (obj.switch as () => { name: string })().name;
    const getter = obj[kind];
    if (typeof getter === "function") {
      return decodeScValKind(kind, (getter as () => unknown).call(obj));
    }
  }
  const entries = Object.entries(obj);
  if (entries.length === 1) {
    const [kind, inner] = entries[0];
    if (SCVAL_KINDS.has(kind)) return decodeScValKind(kind, inner);
  }
  return value;
}

function record(value: unknown): EventRecord {
  const decoded = decodeScVal(value);
  return decoded && typeof decoded === "object" && !Array.isArray(decoded)
    ? (decoded as EventRecord)
    : {};
}

function campaignEventData(value: unknown): EventRecord {
  const decoded = decodeScVal(value);
  if (Array.isArray(decoded)) {
    return {
      campaign_id: decoded[0],
      advertiser: decoded[1],
      budget: decoded[2],
      daily_budget: decoded[3],
      duration: decoded[4],
      end_ledger: decoded[5],
    };
  }
  return record(value);
}

function campaignExpiresAt(data: EventRecord): Date | null {
  const explicit = data.expires_at ?? data.expiresAt;
  if (explicit !== undefined && explicit !== null) {
    const ts = Number(integer(explicit, 0n));
    if (ts > 0) return new Date(ts < 1e12 ? ts * 1000 : ts);
  }
  const duration = Number(integer(data.duration ?? data.duration_ledgers, 0n));
  if (duration > 0 && duration <= MAX_DURATION_LEDGERS) {
    const createdAt = Number(integer(data.created_at, 0n));
    const startMs = createdAt > 0 ? (createdAt < 1e12 ? createdAt * 1000 : createdAt) : Date.now();
    return new Date(startMs + duration * LEDGER_CLOSE_SECONDS * 1000);
  }
  return null;
}

function text(value: unknown, fallback = "") {
  return typeof value === "string"
    ? value
    : value == null
      ? fallback
      : String(value);
}

function integer(value: unknown, fallback = 0n) {
  try {
    return BigInt(value as string | number | bigint);
  } catch {
    return fallback;
  }
}

/** Projects known Soroban events into queryable domain tables. Unknown events remain in ledger_events. */
export async function projectEvent(
  event: {
    event_type: string;
    event_data: unknown;
    tx_hash: string;
    ledger_sequence: number | bigint;
  },
  options: { throwOnError?: boolean } = {},
) {
  const type = (event.event_type ?? "").toLowerCase().replace(/[^a-z0-9]/g, "_");
  const data = record(event.event_data);
  try {
    if (
      type.includes("campaign") &&
      (type.includes("create") || type.includes("launch"))
    ) {
      const campaign = campaignEventData(event.event_data);
      const campaignId = integer(
        campaign.campaign_id ?? campaign.campaignId ?? campaign.id,
      );
      if (campaignId === 0n) return;
      await prisma.campaign.upsert({
        where: { campaignId },
        create: {
          campaignId,
          advertiser: text(campaign.advertiser ?? campaign.owner, "unknown"),
          title: text(campaign.title, "Untitled campaign"),
          contentId: text(campaign.content_id ?? campaign.contentId, ""),
          budgetStroops: integer(campaign.budget),
          dailyBudgetStroops: integer(
            campaign.daily_budget ?? campaign.dailyBudget,
          ),
          expiresAt: campaignExpiresAt(campaign),
          txHash: event.tx_hash,
          ledgerSequence: BigInt(event.ledger_sequence),
        },
        update: {
          txHash: event.tx_hash,
          ledgerSequence: BigInt(event.ledger_sequence),
        },
      });
    } else if (
      type.includes("auction") &&
      (type.includes("create") || type.includes("open"))
    ) {
      const auctionId = integer(data.auction_id ?? data.auctionId ?? data.id);
      if (auctionId === 0n) return;
      await prisma.auction.upsert({
        where: { auctionId },
        create: {
          auctionId,
          publisher: text(data.publisher ?? data.owner, "unknown"),
          impressionSlot: text(data.impression_slot ?? data.slot),
          endTime: new Date(Date.now() + 86_400_000),
          txHash: event.tx_hash,
        },
        update: { txHash: event.tx_hash },
      });
    } else if (
      type.includes("publisher") &&
      (type.includes("register") || type.includes("create"))
    ) {
      const address = text(data.publisher ?? data.owner ?? data.address);
      if (!address) return;
      await prisma.publisher.upsert({
        where: { address },
        create: {
          address,
          displayName: text(data.display_name ?? data.displayName, address),
        },
        update: { lastActivity: new Date() },
      });
    } else if (
      type.includes("proposal") &&
      (type.includes("create") || type.includes("submit"))
    ) {
      const proposalId = integer(
        data.proposal_id ?? data.proposalId ?? data.id,
      );
      if (proposalId === 0n) return;
      await prisma.governanceProposal.upsert({
        where: { proposalId },
        create: {
          proposalId,
          proposer: text(data.proposer ?? data.owner, "unknown"),
          title: text(data.title),
          description: text(data.description),
          votingEndsAt: new Date(Date.now() + 7 * 86_400_000),
        },
        update: {},
      });
    } else if (type.includes("impression") || type.includes("view")) {
      const campaignId = integer(data.campaign_id ?? data.campaignId);
      const publisher = text(data.publisher ?? data.publisher_address);
      if (campaignId === 0n || !publisher) return;
      await prisma.impression.create({
        data: {
          campaignId,
          publisher,
          payoutStroops: integer(data.payout ?? data.payout_stroops),
          verified: Boolean(data.verified),
          ledgerSequence: BigInt(event.ledger_sequence),
        },
      });
    }
  } catch (error) {
    logger.warn(
      { error, eventType: event.event_type, txHash: event.tx_hash },
      "Failed to project indexed event",
    );
    if (options.throwOnError) throw error;
  }
}
