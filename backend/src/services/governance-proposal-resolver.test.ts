import { describe, it, expect, vi, beforeEach } from 'vitest';

const { mockQuery } = vi.hoisted(() => ({ mockQuery: vi.fn() }));

vi.mock('../config/database', () => ({ default: { query: mockQuery } }));

import {
  resolveExpiredProposals,
  RESOLVE_EXPIRED_PROPOSALS_SQL,
} from './governance-proposal-resolver';

describe('governance proposal resolver', () => {
  beforeEach(() => vi.clearAllMocks());

  it('returns the number of proposals resolved', async () => {
    mockQuery.mockResolvedValue({
      rows: [
        { proposal_id: '1', status: 'Passed' },
        { proposal_id: '2', status: 'Rejected' },
      ],
    });
    await expect(resolveExpiredProposals()).resolves.toBe(2);
    expect(mockQuery).toHaveBeenCalledWith(RESOLVE_EXPIRED_PROPOSALS_SQL);
  });

  it('returns 0 when no proposal has ended', async () => {
    mockQuery.mockResolvedValue({ rows: [] });
    await expect(resolveExpiredProposals()).resolves.toBe(0);
  });

  it('only targets active proposals past voting end and resolves by vote tallies', () => {
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain("status = 'Active'");
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain('voting_ends_at <= NOW()');
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain('votes_for > p.votes_against');
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain("THEN 'Passed'");
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain("ELSE 'Rejected'");
    expect(RESOLVE_EXPIRED_PROPOSALS_SQL).toContain('SKIP LOCKED');
  });
});
