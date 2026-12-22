import type { GovernanceProposal } from '@/types/contracts';
import { enumTag } from '@/lib/contract-adapters';

type Scalar = bigint | number | string | null | undefined;

/**
 * Proposals arrive in different shapes: contract reads use the snake_case
 * struct fields, while the demo store uses `id`, `end_time` and `is_active`.
 * Contract reads also decode `status` as a Soroban enum, not a plain string,
 * so it is normalized with `enumTag` before it is mapped. Everything is
 * normalized before it reaches the shared governance components.
 */
export interface RawGovernanceProposal {
  id?: Scalar;
  proposal_id?: Scalar;
  status?: unknown;
  is_active?: boolean;
  voting_ends_at?: Scalar;
  end_time?: Scalar;
  end_ledger?: Scalar;
  created_at?: Scalar;
  proposer?: string | null;
  title?: string | null;
  description?: string | null;
  votes_for?: Scalar;
  votes_against?: Scalar;
  votes_abstain?: Scalar;
  quorum_bps?: Scalar;
  threshold_pct?: Scalar;
  pass_threshold?: Scalar;
  snapshot_ledger?: Scalar;
}

function toBigInt(value: Scalar, fallback = 0n): bigint {
  if (value === null || value === undefined || value === '') return fallback;
  try {
    return BigInt(value);
  } catch {
    return fallback;
  }
}

const PROPOSAL_STATUS: Record<string, GovernanceProposal['status']> = {
  Active: 'Active',
  Passed: 'Passed',
  Rejected: 'Rejected',
  Executed: 'Executed',
  Cancelled: 'Cancelled',
  // The contract's `Expired` has no counterpart in the UI union; an expired
  // proposal did not pass, so it is reported as rejected rather than guessed.
  Expired: 'Rejected',
};

function toNumber(value: Scalar, fallback = 0): number {
  if (value === null || value === undefined || value === '') return fallback;
  const n = Number(value);
  return Number.isFinite(n) ? Math.max(0, Math.trunc(n)) : fallback;
}

export function toGovernanceProposal(raw: RawGovernanceProposal): GovernanceProposal {
  return {
    proposal_id: toBigInt(raw.proposal_id ?? raw.id),
    proposer: raw.proposer ?? '',
    title: raw.title ?? '',
    description: raw.description ?? '',
    status: PROPOSAL_STATUS[enumTag(raw.status)] ?? (raw.is_active ? 'Active' : 'Passed'),
    votes_for: toBigInt(raw.votes_for),
    votes_against: toBigInt(raw.votes_against),
    votes_abstain: toBigInt(raw.votes_abstain),
    quorum_bps: toNumber(raw.quorum_bps),
    threshold_pct: toNumber(raw.threshold_pct ?? raw.pass_threshold),
    snapshot_ledger: toNumber(raw.snapshot_ledger),
    created_at: toBigInt(raw.created_at),
    voting_ends_at: toBigInt(raw.voting_ends_at ?? raw.end_time ?? raw.end_ledger),
  };
}

export function normalizeProposals(
  proposals: readonly RawGovernanceProposal[] | undefined,
): GovernanceProposal[] {
  return (proposals ?? []).map(toGovernanceProposal);
}

const VOTE_TYPES = {
  for: 'For',
  against: 'Against',
  abstain: 'Abstain',
} as const;

export type ProposalVote = keyof typeof VOTE_TYPES;

export function toVoteType(vote: ProposalVote): 'For' | 'Against' | 'Abstain' {
  return VOTE_TYPES[vote];
}
