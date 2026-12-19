import pool from '../config/database';
import { logger } from '../lib/logger';
import { errorMessage } from '../lib/errors';

/**
 * Background job that resolves governance proposals whose voting period has
 * ended.
 *
 * Once `voting_ends_at` passes, an Active proposal is marked Passed when
 * `votes_for` exceeds `votes_against`, and Rejected otherwise. Everything
 * happens in a single statement with `FOR UPDATE SKIP LOCKED` so concurrent
 * API instances cannot race and a crash cannot leave a proposal half-updated.
 */

const DEFAULT_INTERVAL_MS = 30_000;

function resolveIntervalMs(): number {
  const parsed = parseInt(process.env.GOVERNANCE_RESOLVE_INTERVAL_MS || '', 10);
  return Number.isInteger(parsed) && parsed >= 1000 ? parsed : DEFAULT_INTERVAL_MS;
}

export const RESOLVE_EXPIRED_PROPOSALS_SQL = `
  WITH expired AS (
    SELECT proposal_id
    FROM governance_proposals
    WHERE status = 'Active' AND voting_ends_at <= NOW()
    FOR UPDATE SKIP LOCKED
  )
  UPDATE governance_proposals p
  SET status = CASE
        WHEN p.votes_for > p.votes_against THEN 'Passed'
        ELSE 'Rejected'
      END
  FROM expired e
  WHERE p.proposal_id = e.proposal_id
  RETURNING p.proposal_id, p.status
`;

/** Resolve every ended proposal once. Returns the number of proposals updated. */
export async function resolveExpiredProposals(): Promise<number> {
  const { rows } = await pool.query(RESOLVE_EXPIRED_PROPOSALS_SQL);
  if (rows.length > 0) {
    logger.info(
      { proposals: rows.map((r) => ({ proposalId: r.proposal_id, status: r.status })) },
      `[GovernanceResolver] Resolved ${rows.length} ended proposal(s)`,
    );
  }
  return rows.length;
}

let running = false;
let timer: ReturnType<typeof setTimeout> | null = null;

async function tick() {
  if (!running) return;
  try {
    await resolveExpiredProposals();
  } catch (err) {
    // Transient DB errors must not kill the loop — retry on the next tick.
    logger.warn({ err: errorMessage(err) }, '[GovernanceResolver] Resolution run failed, will retry');
  }
  if (running) {
    timer = setTimeout(tick, resolveIntervalMs());
  }
}

export function startGovernanceProposalResolver() {
  if (running) return;
  running = true;
  logger.info('[GovernanceResolver] Starting governance proposal resolver');
  void tick();
}

export function stopGovernanceProposalResolver() {
  running = false;
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
  logger.info('[GovernanceResolver] Stopped');
}
