import { beforeEach, describe, expect, it, vi } from "vitest";

const { mockUpsert } = vi.hoisted(() => ({
  mockUpsert: vi.fn(),
}));

vi.mock("../db/prisma", () => ({
  default: {
    campaign: { upsert: mockUpsert },
    auction: { upsert: vi.fn() },
    publisher: { upsert: vi.fn() },
    governanceProposal: { upsert: vi.fn() },
    impression: { create: vi.fn() },
  },
}));

vi.mock("../lib/logger", () => ({
  logger: { warn: vi.fn(), info: vi.fn(), error: vi.fn() },
}));

import { projectEvent } from "../services/event-projector";

describe("projectEvent campaign creation", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockUpsert.mockResolvedValue({});
  });

  it("captures daily budget and expiry from a decoded campaign creation tuple", async () => {
    await projectEvent(
      {
        event_type: "campaign_created",
        event_data: {
          vec: [
            { u64: "7" },
            { address: "GADVERTISER" },
            { i128: { hi: "0", lo: "1000000" } },
            { i128: { hi: "0", lo: "500000" } },
            { u32: "1000" },
            { u32: "50000" },
          ],
        },
        tx_hash: "tx-1",
        ledger_sequence: 100,
      },
      { throwOnError: true },
    );

    expect(mockUpsert).toHaveBeenCalledWith(
      expect.objectContaining({
        where: { campaignId: 7n },
        create: expect.objectContaining({
          campaignId: 7n,
          advertiser: "GADVERTISER",
          budgetStroops: 1_000_000n,
          dailyBudgetStroops: 500_000n,
        }),
      }),
    );
    const create = mockUpsert.mock.calls[0][0].create;
    expect(create.expiresAt).toBeInstanceOf(Date);
    expect(create.expiresAt.getTime()).toBeGreaterThan(Date.now());
  });

  it("accepts named fields with an explicit expiry timestamp", async () => {
    await projectEvent(
      {
        event_type: "campaign_created",
        event_data: {
          campaign_id: 8,
          advertiser: "GADVERTISER",
          budget: "2000000",
          daily_budget: "400000",
          expires_at: "1800000000",
        },
        tx_hash: "tx-2",
        ledger_sequence: 101,
      },
      { throwOnError: true },
    );

    expect(mockUpsert).toHaveBeenCalledWith(
      expect.objectContaining({
        create: expect.objectContaining({
          campaignId: 8n,
          dailyBudgetStroops: 400_000n,
          expiresAt: new Date(1_800_000_000_000),
        }),
      }),
    );
  });
});
