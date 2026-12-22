import { Router, Request, Response } from "express";
import pool from "../config/database";
import { callReadOnly } from "../services/soroban-client";
import { CONTRACT_IDS } from "../config/stellar";
import { validate } from "../middleware/validate";
import { errorMessage } from "../lib/errors";
import { logger } from "../lib/logger";
import { bigintToString } from "../lib/bigint";

const router = Router();

router.get(
  "/proposals",
  validate({
    query: {
      limit: { type: "number", integer: true, min: 1, max: 100 },
      status: { type: "string", maxLength: 20 },
    },
  }),
  async (req: Request, res: Response) => {
    try {
      const rawLimit = parseInt(req.query.limit as string);
      const limit = Math.min(Math.max(isNaN(rawLimit) ? 20 : rawLimit, 1), 100);
      const status = req.query.status as string;

      let query = `
      SELECT proposal_id, proposer, title, description, status,
             votes_for, votes_against, votes_abstain,
             created_at, voting_ends_at, executed_at
      FROM governance_proposals
    `;
      const params: unknown[] = [];

      if (status) {
        params.push(status);
        query += ` WHERE status = $${params.length}`;
      }

      query += ` ORDER BY created_at DESC LIMIT $${params.length + 1}`;
      params.push(limit);

      const { rows } = await pool.query(query, params);

      const proposals = rows.map((r) => ({
        proposalId: r.proposal_id,
        proposer: r.proposer,
        title: r.title,
        description: r.description,
        status: r.status,
        // BIGINT columns are serialised as decimal strings to avoid precision
        // loss above Number.MAX_SAFE_INTEGER.
        votesFor: bigintToString(r.votes_for),
        votesAgainst: bigintToString(r.votes_against),
        votesAbstain: bigintToString(r.votes_abstain),
        createdAt: r.created_at,
        votingEndsAt: r.voting_ends_at,
        executedAt: r.executed_at,
      }));

      let proposalCount: number | null = null;
      if (CONTRACT_IDS.GOVERNANCE_DAO) {
        try {
          proposalCount = await callReadOnly<number>(
            CONTRACT_IDS.GOVERNANCE_DAO,
            "get_proposal_count",
          );
        } catch {
          // DAO contract unavailable
        }
      }

      res.json({
        proposals,
        totalOnChain: proposalCount,
      });
    } catch (err) {
      logger.error({ err }, "Failed to fetch governance proposals");
      const details =
        process.env.NODE_ENV === "development" ? errorMessage(err) : undefined;
      res
        .status(500)
        .json({
          error: "Failed to fetch governance proposals",
          ...(details && { details }),
        });
    }
  },
);

export default router;
