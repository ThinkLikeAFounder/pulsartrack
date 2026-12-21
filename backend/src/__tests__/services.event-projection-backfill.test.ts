import { beforeEach, describe, expect, it, vi } from "vitest";

const { mockQuery, mockProjectEvent } = vi.hoisted(() => ({
  mockQuery: vi.fn(),
  mockProjectEvent: vi.fn(),
}));

vi.mock("../config/database", () => ({ default: { query: mockQuery } }));
vi.mock("../services/event-projector", () => ({ projectEvent: mockProjectEvent }));

import pool from "../config/database";
import { projectEvent } from "../services/event-projector";
import { backfillEventProjections } from "../services/event-projection-backfill";

describe("backfillEventProjections", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockProjectEvent.mockResolvedValue(undefined);
  });

  it("projects all rows in ledger order using bounded keyset batches", async () => {
    mockQuery
      .mockResolvedValueOnce({
        rows: [
          {
            id: "00000000-0000-0000-0000-000000000001",
            ledger_sequence: "10",
            tx_hash: "tx-1",
            event_type: "campaign_created",
            event_data: { campaign_id: 1 },
          },
          {
            id: "00000000-0000-0000-0000-000000000002",
            ledger_sequence: "10",
            tx_hash: "tx-2",
            event_type: "publisher_registered",
            event_data: { address: "G..." },
          },
        ],
      })
      .mockResolvedValueOnce({
        rows: [
          {
            id: "00000000-0000-0000-0000-000000000003",
            ledger_sequence: "11",
            tx_hash: "tx-3",
            event_type: "proposal_created",
            event_data: { proposal_id: 3 },
          },
        ],
      })
      .mockResolvedValueOnce({ rows: [] });

    await expect(backfillEventProjections(2)).resolves.toBe(3);

    expect(pool.query).toHaveBeenCalledTimes(3);
    expect(pool.query).toHaveBeenNthCalledWith(
      1,
      expect.stringContaining("ORDER BY ledger_sequence ASC, id ASC"),
      [2],
    );
    expect(pool.query).toHaveBeenNthCalledWith(
      2,
      expect.stringContaining("WHERE (ledger_sequence, id) > ($1::BIGINT, $2::UUID)"),
      ["10", "00000000-0000-0000-0000-000000000002", 2],
    );
    expect(projectEvent).toHaveBeenCalledTimes(3);
    expect(projectEvent).toHaveBeenNthCalledWith(1, {
      event_type: "campaign_created",
      event_data: { campaign_id: 1 },
      tx_hash: "tx-1",
      ledger_sequence: 10n,
    }, { throwOnError: true });
    expect(projectEvent).toHaveBeenNthCalledWith(3, {
      event_type: "proposal_created",
      event_data: { proposal_id: 3 },
      tx_hash: "tx-3",
      ledger_sequence: 11n,
    }, { throwOnError: true });
  });

  it("rejects an invalid batch size", async () => {
    await expect(backfillEventProjections(0)).rejects.toThrow(
      "batch size must be a positive integer",
    );
    expect(pool.query).not.toHaveBeenCalled();
  });

  it("stops and propagates a projection failure", async () => {
    mockQuery.mockResolvedValueOnce({
      rows: [
        {
          id: "00000000-0000-0000-0000-000000000001",
          ledger_sequence: "10",
          tx_hash: "tx-1",
          event_type: "campaign_created",
          event_data: { campaign_id: 1 },
        },
      ],
    });
    mockProjectEvent.mockRejectedValueOnce(new Error("projection failure"));

    await expect(backfillEventProjections()).rejects.toThrow("projection failure");
    expect(projectEvent).toHaveBeenCalledTimes(1);
  });
});