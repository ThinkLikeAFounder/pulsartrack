"use client";

import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  callContract,
  callReadOnly,
  ContractCallOptions,
  ReadOnlyOptions,
  type ContractArg,
  type ScValArg,
} from "../lib/soroban-client";
import { CONTRACT_IDS, xlmToStroops } from "../lib/stellar-config";
import { useWalletStore } from "../store/wallet-store";
import {
  u64ToScVal,
  stringToScVal,
  i128ToScVal,
  addressToScVal,
  boolToScVal,
  u32ToScVal,
} from "../lib/soroban-client";

/**
 * Hook for contract write operations
 */
export function useContractCall() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: async (options: ContractCallOptions) => {
      return await callContract(options);
    },
    onSuccess: (data, variables) => {
      queryClient.invalidateQueries({
        queryKey: ["contract", variables.contractId],
      });
      // These list queries aggregate several individual contract reads under
      // their own key (not "contract"), so a write anywhere needs to
      // invalidate them explicitly too or the UI won't reflect it until the
      // next scheduled refetch.
      queryClient.invalidateQueries({ queryKey: ["advertiser_campaigns"] });
      queryClient.invalidateQueries({ queryKey: ["publisher_auctions"] });
      queryClient.invalidateQueries({ queryKey: ["open_auctions"] });
      queryClient.invalidateQueries({ queryKey: ["governance_proposals"] });
      queryClient.invalidateQueries({ queryKey: ["governance_vote_history"] });
    },
  });
}

/**
 * Hook for contract read-only operations
 */
function isScValArg(arg: ContractArg): arg is ScValArg {
  return typeof (arg as { __type?: unknown }).__type !== "undefined";
}

function getArgsKey(args: ContractArg[]): string {
  return args
    .map((arg) => {
      if (!arg || !isScValArg(arg)) return JSON.stringify(arg);
      return `${arg.__type}:${String(arg.value)}`;
    })
    .join(",");
}

export function useContractRead<T = unknown>(
  options: ReadOnlyOptions,
  enabled = true,
) {
  const argsKey = options.args ? getArgsKey(options.args) : "";
  return useQuery<T, Error>({
    queryKey: ["contract", options.contractId, options.method, argsKey],
    queryFn: () => callReadOnly(options),
    enabled: enabled && !!options.contractId,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });
}

/**
 * Hook to get campaign details
 */
export function useCampaign(campaignId: number, enabled = true) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "get_campaign",
      args: [u64ToScVal(campaignId)],
    },
    enabled && campaignId > 0,
  );
}

/**
 * Hook to get publisher reputation
 */
export function usePublisherReputation(
  publisherAddress: string,
  enabled = true,
) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.PUBLISHER_REPUTATION,
      method: "get_reputation",
      args: publisherAddress ? [addressToScVal(publisherAddress)] : [],
    },
    enabled && !!publisherAddress,
  );
}

export interface AdvertiserStats {
  active_campaigns?: bigint | number;
  total_views?: bigint | number;
  total_spent: bigint | number;
  [key: string]: unknown;
}

/**
 * Hook to get advertiser stats
 */
export function useAdvertiserStats(advertiserAddress: string, enabled = true) {
  return useContractRead<AdvertiserStats>(
    {
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "get_advertiser_stats",
      args: advertiserAddress ? [addressToScVal(advertiserAddress)] : [],
    },
    enabled && !!advertiserAddress,
  );
}

/**
 * Hook to get campaign count
 */
export function useCampaignCount(enabled = true) {
  return useContractRead<number>(
    {
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "get_campaign_count",
      args: [],
    },
    enabled,
  );
}

export interface AdvertiserCampaign {
  id: number;
  advertiser?: string;
  budget?: bigint | number;
  target_views?: bigint | number;
  current_views?: bigint | number;
  status?: Record<string, unknown> | string;
}

export interface GovernanceProposal {
  id: number;
  title?: string;
  description?: string;
  proposer?: string;
  votes_for?: bigint;
  votes_against?: bigint;
  votes_abstain?: bigint;
  end_time?: bigint | number;
  is_active?: boolean;
  [key: string]: unknown;
}

export interface GovernanceVoteHistoryEntry {
  proposalId: number;
  choice: "For" | "Against" | "Abstain";
  power: bigint | number;
  votedAt: bigint | number;
}

export interface PublisherAuction {
  id: number;
  publisher?: string;
  status?: string;
  current_bid?: bigint;
  [key: string]: unknown;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function toBigintOrNumber(value: unknown): bigint | number | undefined {
  if (typeof value === "bigint" || typeof value === "number") return value;
  return undefined;
}

function normalizeStatus(
  value: unknown,
): Record<string, unknown> | string | undefined {
  if (typeof value === "string") return value;
  if (isRecord(value)) return value;
  return undefined;
}

/**
 * Hook to get all campaigns for an advertiser
 */
export function useAdvertiserCampaigns(
  advertiserAddress: string,
  campaignCount: number | undefined,
  enabled = true,
) {
  return useQuery<AdvertiserCampaign[]>({
    queryKey: ["advertiser_campaigns", advertiserAddress, campaignCount],
    queryFn: async () => {
      if (!campaignCount) return [];
      const campaigns: AdvertiserCampaign[] = [];
      // Fetch concurrently for better performance
      const promises = [];
      for (let i = 1; i <= campaignCount; i++) {
        promises.push(
          callReadOnly({
            contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
            method: "get_campaign",
            args: [u64ToScVal(i)],
          })
            .then((campaign) => {
              if (!isRecord(campaign)) return;

              const advertiser =
                typeof campaign.advertiser === "string"
                  ? campaign.advertiser
                  : undefined;
              if (!advertiser || advertiser !== advertiserAddress) return;

              campaigns.push({
                id: i,
                advertiser,
                budget: toBigintOrNumber(campaign.budget),
                target_views: toBigintOrNumber(campaign.target_views),
                current_views: toBigintOrNumber(campaign.current_views),
                status: normalizeStatus(campaign.status),
              });
            })
            .catch((err) => {
              console.error(`Failed to fetch campaign ${i}:`, err);
              return null;
            }),
        );
      }
      await Promise.all(promises);
      return campaigns.sort((a, b) => Number(b.id) - Number(a.id));
    },
    enabled: enabled && !!advertiserAddress && (campaignCount ?? 0) > 0,
  });
}

/**
 * Hook to get subscription status
 */
export function useSubscription(subscriberAddress: string, enabled = true) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.SUBSCRIPTION_MANAGER,
      method: "get_subscription",
      args: subscriberAddress ? [addressToScVal(subscriberAddress)] : [],
    },
    enabled && !!subscriberAddress,
  );
}

/**
 * Hook to get privacy consent
 */
export function usePrivacyConsent(userAddress: string, enabled = true) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.PRIVACY_LAYER,
      method: "get_consent",
      args: userAddress ? [addressToScVal(userAddress)] : [],
    },
    enabled && !!userAddress,
  );
}

/**
 * Hook to get auction details
 */
export function useAuction(auctionId: number, enabled = true) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.AUCTION_ENGINE,
      method: "get_auction",
      args: [u64ToScVal(auctionId)],
    },
    enabled && auctionId > 0,
  );
}

/**
 * Hook to create a campaign
 */
export function useCreateCampaign() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const createCampaign = async (params: {
    title?: string;
    contentId?: string;
    campaignType: number;
    budgetXlm: number;
    costPerViewXlm: number;
    durationDays: number;
    targetViews: number;
    dailyViewLimit: number;
    refundable: boolean;
  }) => {
    if (!address) throw new Error("Wallet not connected");

    // Convert duration from days to ledgers (assuming ~5 seconds per ledger)
    const durationLedgers = params.durationDays * 17280; // 86400 seconds / 5 seconds per ledger

    return mutateAsync({
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "create_campaign",
      source: address,
      args: [
        addressToScVal(address), // advertiser
        u32ToScVal(params.campaignType), // campaign_type (u32)
        i128ToScVal(xlmToStroops(params.budgetXlm)), // budget in stroops
        i128ToScVal(xlmToStroops(params.costPerViewXlm)), // cost_per_view in stroops
        u32ToScVal(durationLedgers), // duration in ledgers (u32)
        u64ToScVal(params.targetViews), // target_views
        u64ToScVal(params.dailyViewLimit), // daily_view_limit
        boolToScVal(params.refundable), // refundable
      ],
    });
  };

  return { createCampaign, ...rest };
}

/**
 * Hook to place a bid in an auction
 */
export function usePlaceBid() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const placeBid = async (params: {
    auctionId: number;
    amountStroops: bigint;
    campaignId: number;
  }) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.AUCTION_ENGINE,
      method: "place_bid",
      source: address,
      args: [
        addressToScVal(address),
        u64ToScVal(params.auctionId),
        i128ToScVal(params.amountStroops),
        u64ToScVal(params.campaignId),
      ],
    });
  };

  return { placeBid, ...rest };
}

/**
 * Hook to set privacy consent
 */
export function useSetConsent() {
  const { mutate, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const setConsent = (params: {
    dataProcessing: boolean;
    targetedAds: boolean;
    analytics: boolean;
    thirdPartySharing: boolean;
    expiresInDays?: number;
  }) => {
    if (!address) return;

    const expirationTs = params.expiresInDays
      ? Math.floor(Date.now() / 1000) + params.expiresInDays * 86400
      : 0; // 0 = no expiry

    mutate({
      contractId: CONTRACT_IDS.PRIVACY_LAYER,
      method: "set_consent",
      source: address,
      args: [
        addressToScVal(address),
        boolToScVal(params.dataProcessing),
        boolToScVal(params.targetedAds),
        boolToScVal(params.analytics),
        boolToScVal(params.thirdPartySharing),
        u64ToScVal(expirationTs),
      ],
    });
  };

  return { setConsent, ...rest };
}

/**
 * Hook to get PULSAR token balance
 */
export function useGovernanceBalance(userAddress: string, enabled = true) {
  return useContractRead<bigint>(
    {
      contractId: CONTRACT_IDS.GOVERNANCE_TOKEN,
      method: "balance",
      args: userAddress ? [addressToScVal(userAddress)] : [],
    },
    enabled && !!userAddress,
  );
}

/**
 * Hook to get governance proposal count
 */
export function useProposalCount(enabled = true) {
  return useContractRead<number>(
    {
      contractId: CONTRACT_IDS.GOVERNANCE_DAO,
      method: "get_proposal_count",
      args: [],
    },
    enabled,
  );
}

/**
 * Hook to get a specific governance proposal
 */
export function useGovernanceProposal(proposalId: number, enabled = true) {
  return useContractRead(
    {
      contractId: CONTRACT_IDS.GOVERNANCE_DAO,
      method: "get_proposal",
      args: [u64ToScVal(proposalId)],
    },
    enabled && proposalId > 0,
  );
}

/**
 * Hook to get all governance proposals
 */
export function useGovernanceProposals(
  proposalCount: number | undefined,
  enabled = true,
) {
  return useQuery({
    queryKey: ["governance_proposals", proposalCount],
    queryFn: async () => {
      if (!proposalCount || proposalCount === 0) return [];
      const proposals: GovernanceProposal[] = [];
      const promises = [];
      for (let i = 1; i <= proposalCount; i++) {
        promises.push(
          callReadOnly({
            contractId: CONTRACT_IDS.GOVERNANCE_DAO,
            method: "get_proposal",
            args: [u64ToScVal(i)],
          })
            .then((proposal: unknown) => {
              if (isRecord(proposal)) {
                proposals.push({ ...proposal, id: i });
              }
            })
            .catch(() => null),
        );
      }
      await Promise.all(promises);
      return proposals.sort((a, b) => Number(b.id) - Number(a.id));
    },
    enabled: enabled && (proposalCount ?? 0) > 0,
  });
}

function normalizeVoteChoice(
  value: unknown,
): GovernanceVoteHistoryEntry["choice"] | undefined {
  if (typeof value === "string") {
    if (value === "For" || value === "Against" || value === "Abstain") {
      return value;
    }
    return undefined;
  }

  if (isRecord(value)) {
    const choice = Object.keys(value)[0];
    if (choice === "For" || choice === "Against" || choice === "Abstain") {
      return choice;
    }
  }

  return undefined;
}

/**
 * Hook to get the connected wallet's on-chain voting history.
 */
export function useVoteHistory(
  voterAddress: string,
  proposalCount: number | undefined,
  enabled = true,
) {
  return useQuery<GovernanceVoteHistoryEntry[]>({
    queryKey: ["governance_vote_history", voterAddress, proposalCount],
    queryFn: async () => {
      if (!proposalCount) return [];

      const entries = await Promise.all(
        Array.from({ length: proposalCount }, (_, index) => {
          const proposalId = index + 1;
          return callReadOnly<unknown>({
            contractId: CONTRACT_IDS.GOVERNANCE_DAO,
            method: "get_vote",
            args: [u64ToScVal(proposalId), addressToScVal(voterAddress)],
          }).then((vote) => {
            if (!isRecord(vote)) return null;

            const choice = normalizeVoteChoice(vote.choice);
            const power = toBigintOrNumber(vote.power);
            const votedAt = toBigintOrNumber(vote.voted_at);
            if (!choice || power === undefined || votedAt === undefined) {
              return null;
            }

            return { proposalId, choice, power, votedAt };
          });
        }),
      );

      return entries
        .filter(
          (entry): entry is GovernanceVoteHistoryEntry => entry !== null,
        )
        .sort((a, b) => b.proposalId - a.proposalId);
    },
    enabled:
      enabled &&
      !!voterAddress &&
      proposalCount !== undefined &&
      CONTRACT_IDS.GOVERNANCE_DAO !== "",
  });
}

export function useProposalSnapshotSupplies(
  proposals: readonly { snapshot_ledger: number }[] | undefined,
  enabled = true,
) {
  const list = proposals ?? [];
  const results = useQueries({
    queries: list.map((proposal) => ({
      queryKey: [
        "contract",
        CONTRACT_IDS.GOVERNANCE_TOKEN,
        "get_past_total_supply",
        `u32:${proposal.snapshot_ledger}`,
      ],
      queryFn: () =>
        callReadOnly<bigint | number>({
          contractId: CONTRACT_IDS.GOVERNANCE_TOKEN,
          method: "get_past_total_supply",
          args: [u32ToScVal(proposal.snapshot_ledger)],
        }),
      enabled:
        enabled &&
        !!CONTRACT_IDS.GOVERNANCE_TOKEN &&
        proposal.snapshot_ledger > 0,
      staleTime: 30_000,
    })),
  });

  return new Map<number, bigint>(
    list.map((proposal, index) => {
      const value = results[index]?.data;
      return [
        proposal.snapshot_ledger,
        value === undefined ? 0n : BigInt(value),
      ] as const;
    }),
  );
}

/**
 * Hook to cast a vote on a governance proposal
 */
export function useCastVote() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const castVote = async (params: {
    proposalId: number;
    voteType: "For" | "Against" | "Abstain";
    votePower: bigint;
  }) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.GOVERNANCE_DAO,
      method: "cast_vote",
      source: address,
      args: [
        addressToScVal(address),
        u64ToScVal(params.proposalId),
        stringToScVal(params.voteType),
        i128ToScVal(params.votePower),
      ],
    });
  };

  return { castVote, ...rest };
}

/**
 * Hook to create a governance proposal
 */
export function useCreateProposal() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const LEDGERS_PER_DAY = 17_280;

  const createProposal = async (params: {
    title: string;
    description: string;
    votingPeriodDays: number;
  }) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.GOVERNANCE_DAO,
      method: "create_proposal",
      source: address,
      args: [
        addressToScVal(address),
        stringToScVal(params.title),
        stringToScVal(params.description),
        u64ToScVal(params.votingPeriodDays * LEDGERS_PER_DAY),
      ],
    });
  };

  return { createProposal, ...rest };
}

export interface PublisherData {
  status?: unknown;
  impressions_served?: bigint | number | string;
  [key: string]: unknown;
}

/**
 * Hook to get publisher info
 */
export function usePublisherData(publisherAddress: string, enabled = true) {
  return useContractRead<PublisherData>(
    {
      contractId: CONTRACT_IDS.PUBLISHER_VERIFICATION,
      method: "get_publisher",
      args: publisherAddress ? [addressToScVal(publisherAddress)] : [],
    },
    enabled && !!publisherAddress,
  );
}

export interface PublisherKyc {
  verified?: boolean;
  [key: string]: unknown;
}

/**
 * Hook to get KYC record for publisher
 */
export function usePublisherKyc(publisherAddress: string, enabled = true) {
  return useContractRead<PublisherKyc>(
    {
      contractId: CONTRACT_IDS.PUBLISHER_VERIFICATION,
      method: "get_kyc_record",
      args: publisherAddress ? [addressToScVal(publisherAddress)] : [],
    },
    enabled && !!publisherAddress,
  );
}

/**
 * Hook to get publisher earnings
 */
export function usePublisherEarnings(publisherAddress: string, enabled = true) {
  return useContractRead<bigint>(
    {
      contractId: CONTRACT_IDS.REVENUE_SETTLEMENT,
      method: "get_publisher_balance",
      args: publisherAddress ? [addressToScVal(publisherAddress)] : [],
    },
    enabled && !!publisherAddress,
  );
}

/** Claim the connected publisher's accumulated revenue from the settlement contract. */
export function useClaimPublisherBalance() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const claimPublisherBalance = async () => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.REVENUE_SETTLEMENT,
      method: "claim_publisher_balance",
      source: address,
      args: [addressToScVal(address)],
      txType: "publisher_claim",
      description: "Claim publisher earnings",
    });
  };

  return { claimPublisherBalance, ...rest };
}

/**
 * On-chain revenue pool. The *_pct fields are the configured revenue split in
 * basis points (10_000 = 100%) — they are contract state, not constants.
 */
export interface RevenuePoolData {
  platform_pct: number | bigint;
  publisher_pct: number | bigint;
  treasury_pct: number | bigint;
  burn_pct: number | bigint;
  [key: string]: unknown;
}

/**
 * Hook to get the revenue-settlement pool (includes the configured split)
 */
export function useRevenuePool(enabled = true) {
  return useContractRead<RevenuePoolData>(
    {
      contractId: CONTRACT_IDS.REVENUE_SETTLEMENT,
      method: "get_revenue_pool",
      args: [],
    },
    enabled,
  );
}

/**
 * Hook to get active auctions count
 */
export function useAuctionCount(enabled = true) {
  return useContractRead<number>(
    {
      contractId: CONTRACT_IDS.AUCTION_ENGINE,
      method: "get_auction_count",
      args: [],
    },
    enabled,
  );
}

/**
 * Hook to get all auctions for a publisher
 */
export function usePublisherAuctions(
  publisherAddress: string,
  auctionCount: number | undefined,
  enabled = true,
) {
  return useQuery({
    queryKey: ["publisher_auctions", publisherAddress, auctionCount],
    queryFn: async () => {
      if (!auctionCount || auctionCount === 0) return [];
      const auctions: PublisherAuction[] = [];
      const promises = [];
      for (let i = 1; i <= auctionCount; i++) {
        promises.push(
          callReadOnly({
            contractId: CONTRACT_IDS.AUCTION_ENGINE,
            method: "get_auction",
            args: [u64ToScVal(i)],
          })
            .then((auction: unknown) => {
              if (isRecord(auction) && auction.publisher === publisherAddress) {
                auctions.push({ ...auction, id: i });
              }
            })
            .catch(() => null),
        );
      }
      await Promise.all(promises);
      return auctions.sort((a, b) => Number(b.id) - Number(a.id));
    },
    enabled: enabled && !!publisherAddress && (auctionCount ?? 0) > 0,
  });
}

/**
 * Hook to get every open auction across all publishers, for advertisers
 * browsing the RTB marketplace to bid on.
 */
export function useOpenAuctions(auctionCount: number | undefined, enabled = true) {
  return useQuery({
    queryKey: ["open_auctions", auctionCount],
    queryFn: async () => {
      if (!auctionCount || auctionCount === 0) return [];
      const auctions: Record<string, unknown>[] = [];
      const promises = [];
      for (let i = 1; i <= auctionCount; i++) {
        promises.push(
          callReadOnly({
            contractId: CONTRACT_IDS.AUCTION_ENGINE,
            method: "get_auction",
            args: [u64ToScVal(i)],
          })
            .then((auction: unknown) => {
              if (isRecord(auction)) {
                auctions.push({ ...auction, auction_id: BigInt(i) });
              }
            })
            .catch(() => null),
        );
      }
      await Promise.all(promises);
      return auctions.sort((a, b) => Number(b.auction_id) - Number(a.auction_id));
    },
    enabled: enabled && (auctionCount ?? 0) > 0,
  });
}

/**
 * Hook for a publisher to list a new impression slot for real-time bidding.
 */
export function useCreateAuction() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const createAuction = async (params: {
    impressionSlot: string;
    floorPriceXlm: number;
    reservePriceXlm: number;
    durationHours: number;
  }) => {
    if (!address) throw new Error("Wallet not connected");
    const STROOPS = 10_000_000;
    return mutateAsync({
      contractId: CONTRACT_IDS.AUCTION_ENGINE,
      method: "create_auction",
      source: address,
      args: [
        addressToScVal(address),
        stringToScVal(params.impressionSlot),
        i128ToScVal(Math.floor(params.floorPriceXlm * STROOPS)),
        i128ToScVal(Math.floor(params.reservePriceXlm * STROOPS)),
        u64ToScVal(Math.floor(params.durationHours * 3600)),
      ],
    });
  };

  return { createAuction, ...rest };
}

/**
 * Hook to subscribe to a plan
 */
export function useSubscribe() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();

  const subscribe = async (params: { planName: string; amountXlm: number }) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.SUBSCRIPTION_MANAGER,
      method: "subscribe",
      source: address,
      args: [
        addressToScVal(address),
        stringToScVal(params.planName),
        i128ToScVal(xlmToStroops(params.amountXlm)),
      ],
    });
  };

  return { subscribe, ...rest };
}


/**
 * Hook to pause a campaign
 * #1546: pause_campaign contract method
 */
export function usePauseCampaign() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();
  const pauseCampaign = async (campaignId: number) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "pause_campaign",
      source: address,
      args: [u32ToScVal(campaignId)],
    });
  };
  return { pauseCampaign, ...rest };
}

/**
 * Hook to resume a campaign
 * #1546: resume_campaign contract method
 */
export function useResumeCampaign() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();
  const resumeCampaign = async (campaignId: number) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.CAMPAIGN_ORCHESTRATOR,
      method: "resume_campaign",
      source: address,
      args: [u32ToScVal(campaignId)],
    });
  };
  return { resumeCampaign, ...rest };
}

/**
 * #1554: publisher-network self-service hooks.
 */
export function useJoinNetwork() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();
  const joinNetwork = async (params: {
    nodeType: number;
    capacity: number | bigint;
    minCpm: number | bigint;
    geographicZone: string;
    contentCategories: string[];
  }) => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.PUBLISHER_NETWORK,
      method: "join_network",
      source: address,
      args: [
        addressToScVal(address),
        u32ToScVal(params.nodeType),
        u64ToScVal(BigInt(params.capacity)),
        i128ToScVal(BigInt(params.minCpm)),
        stringToScVal(params.geographicZone),
        params.contentCategories.map(stringToScVal),
      ],
    });
  };
  return { joinNetwork, ...rest };
}

export function useHeartbeat() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();
  const heartbeat = async () => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.PUBLISHER_NETWORK,
      method: "heartbeat",
      source: address,
      args: [addressToScVal(address)],
    });
  };
  return { heartbeat, ...rest };
}

export function useDeactivateNode() {
  const { mutateAsync, ...rest } = useContractCall();
  const { address } = useWalletStore();
  const deactivateNode = async () => {
    if (!address) throw new Error("Wallet not connected");
    return mutateAsync({
      contractId: CONTRACT_IDS.PUBLISHER_NETWORK,
      method: "deactivate",
      source: address,
      args: [addressToScVal(address)],
    });
  };
  return { deactivateNode, ...rest };
}
