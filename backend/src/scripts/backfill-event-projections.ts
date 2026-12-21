import "dotenv/config";
import pool from "../config/database";
import prisma from "../db/prisma";
import { logger } from "../lib/logger";
import { backfillEventProjections } from "../services/event-projection-backfill";

function getBatchSize() {
  const value = Number(process.env.EVENT_PROJECTION_BACKFILL_BATCH_SIZE ?? 500);
  if (!Number.isInteger(value) || value < 1) {
    throw new Error("EVENT_PROJECTION_BACKFILL_BATCH_SIZE must be a positive integer");
  }
  return value;
}

async function main() {
  try {
    const processed = await backfillEventProjections(getBatchSize());
    logger.info({ processed }, "Historical event projection backfill completed");
  } catch (error) {
    logger.error({ error }, "Historical event projection backfill failed");
    process.exitCode = 1;
  } finally {
    try {
      await prisma.$disconnect();
    } finally {
      await pool.end();
    }
  }
}

void main();