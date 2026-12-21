import pool from "../config/database";
import type { QueryResult } from "pg";
import { projectEvent } from "./event-projector";

interface EventProjectionBackfillRow {
  id: string;
  ledger_sequence: string;
  tx_hash: string;
  event_type: string;
  event_data: unknown;
}

/** Replays stored ledger events in bounded, deterministic batches. */
export async function backfillEventProjections(batchSize = 500) {
  if (!Number.isInteger(batchSize) || batchSize < 1) {
    throw new Error("Event projection backfill batch size must be a positive integer");
  }

  let cursorSequence: string | null = null;
  let cursorId: string | null = null;
  let processed = 0;

  while (true) {
    const result: QueryResult<EventProjectionBackfillRow> = cursorSequence === null || cursorId === null
      ? await pool.query<EventProjectionBackfillRow>(
          `SELECT id, ledger_sequence, tx_hash, event_type, event_data
           FROM ledger_events
           ORDER BY ledger_sequence ASC, id ASC
           LIMIT $1`,
          [batchSize],
        )
      : await pool.query<EventProjectionBackfillRow>(
          `SELECT id, ledger_sequence, tx_hash, event_type, event_data
           FROM ledger_events
           WHERE (ledger_sequence, id) > ($1::BIGINT, $2::UUID)
           ORDER BY ledger_sequence ASC, id ASC
           LIMIT $3`,
          [cursorSequence, cursorId, batchSize],
        );

    if (result.rows.length === 0) break;

    for (const event of result.rows) {
      await projectEvent(
        {
          event_type: event.event_type,
          event_data: event.event_data,
          tx_hash: event.tx_hash,
          ledger_sequence: BigInt(event.ledger_sequence),
        },
        { throwOnError: true },
      );
      cursorSequence = event.ledger_sequence;
      cursorId = event.id;
      processed++;
    }
  }

  return processed;
}