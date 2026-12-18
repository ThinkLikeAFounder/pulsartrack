import { Router, Request, Response, NextFunction } from "express";
import { Keypair } from "@stellar/stellar-sdk";
import crypto from "crypto";
import { RateLimiterRedis } from "rate-limiter-flexible";
import type Redis from "ioredis";
import redisClient from "../config/redis";
import { createJwt, decodeJwt, TOKEN_EXPIRY, REFRESH_TOKEN_EXPIRY } from "../lib/jwt";
import { errorMessage } from "../lib/errors";
import { logger } from "../lib/logger";
const NONCE_TTL_SECONDS = 300; // 5 minutes
const NONCE_KEY_PREFIX = "nonce:";
const REFRESH_KEY_PREFIX = "refresh:";

async function getChallenge(req: Request, res: Response): Promise<void> {
  const address = req.query.address as string;
  if (!address) {
    res.status(400).json({ error: "Missing address parameter" });
    return;
  }

  try {
    Keypair.fromPublicKey(address);
  } catch {
    res.status(400).json({ error: "Invalid Stellar address" });
    return;
  }

  const nonce = crypto.randomBytes(32).toString("hex");
  await redisClient.set(
    `${NONCE_KEY_PREFIX}${address}`,
    nonce,
    "EX",
    NONCE_TTL_SECONDS,
  );
  res.json({ nonce });
}

export async function verifySignature(
  req: Request,
  res: Response,
): Promise<void> {
  const { address, signature } = req.body;
  if (!address || !signature) {
    res.status(400).json({ error: "Missing address or signature" });
    return;
  }

  const key = `${NONCE_KEY_PREFIX}${address}`;
  const nonce = await redisClient.get(key);
  if (!nonce) {
    res.status(401).json({ error: "No valid challenge found" });
    return;
  }

  try {
    const keypair = Keypair.fromPublicKey(address);
    const valid = keypair.verify(
      Buffer.from(nonce, "hex"),
      Buffer.from(signature, "base64"),
    );
    if (!valid) {
      res.status(401).json({ error: "Invalid signature" });
      return;
    }
  } catch {
    res.status(401).json({ error: "Signature verification failed" });
    return;
  }

  await redisClient.del(key);
  const token = createJwt({ sub: address });
  const refreshToken = createJwt(
    { sub: address, token_use: "refresh" },
    REFRESH_TOKEN_EXPIRY,
  );
  const refreshHash = crypto
    .createHash("sha256")
    .update(refreshToken)
    .digest("hex");
  await redisClient.set(
    `${REFRESH_KEY_PREFIX}${refreshHash}`,
    address,
    "EX",
    REFRESH_TOKEN_EXPIRY,
  );
  res.json({
    token,
    refreshToken,
    expiresIn: TOKEN_EXPIRY,
    refreshExpiresIn: REFRESH_TOKEN_EXPIRY,
  });
}

async function refreshAuth(req: Request, res: Response): Promise<void> {
  const { refreshToken } = req.body;
  if (!refreshToken || typeof refreshToken !== "string") {
    res.status(400).json({ error: "Missing refresh token" });
    return;
  }

  let payload;
  try {
    payload = decodeJwt(refreshToken);
  } catch (err) {
    res.status(401).json({ error: errorMessage(err) });
    return;
  }

  if (payload.token_use !== "refresh" || !payload.sub) {
    res.status(401).json({ error: "Invalid refresh token" });
    return;
  }

  const refreshHash = crypto
    .createHash("sha256")
    .update(refreshToken)
    .digest("hex");
  const storedAddress = await redisClient.get(`${REFRESH_KEY_PREFIX}${refreshHash}`);
  if (!storedAddress || storedAddress !== payload.sub) {
    res.status(401).json({ error: "Invalid refresh token" });
    return;
  }

  const token = createJwt({ sub: payload.sub });
  res.json({ token, expiresIn: TOKEN_EXPIRY });
}

export function requireAuth(
  req: Request,
  res: Response,
  next: NextFunction,
): void {
  const authHeader = req.headers.authorization;
  if (!authHeader?.startsWith("Bearer ")) {
    res.status(401).json({ error: "Missing or invalid Authorization header" });
    return;
  }

  try {
    const payload = decodeJwt(authHeader.slice(7));
    if (payload.token_use === "refresh") {
      res.status(401).json({ error: "Invalid token" });
      return;
    }
    req.stellarAddress = payload.sub;
    next();
  } catch (err) {
    res.status(401).json({ error: errorMessage(err) });
  }
}

/**
 * Helper function to extract authenticated Stellar address from request.
 * Returns the address if present, otherwise sends 401 response and returns null.
 * Use this in route handlers to narrow the type from `string | undefined` to `string`.
 * 
 * @param req - Express request object
 * @param res - Express response object
 * @returns The authenticated Stellar address, or null if not present (response already sent)
 */
export function getAuthedAddress(
  req: Request,
  res: Response,
): string | null {
  if (!req.stellarAddress) {
    res.status(401).json({ error: "Authentication required" });
    return null;
  }
  return req.stellarAddress;
}

export const authRouter = Router();
authRouter.get("/challenge", getChallenge);
authRouter.post("/verify", verifySignature);
authRouter.post("/refresh", refreshAuth);

/**
 * Redis-backed rate limiters
 */
export let ipLimiter: RateLimiterRedis;
export let accountLimiter: RateLimiterRedis;
export let writeLimiter: RateLimiterRedis;

export function configureRateLimiters(redisClient: Redis): void {
  // Per-IP: 100 requests per minute
  ipLimiter = new RateLimiterRedis({
    storeClient: redisClient,
    keyPrefix: "rl_ip",
    points: 100,
    duration: 60,
  });

  // Per-account: 50 requests per minute
  accountLimiter = new RateLimiterRedis({
    storeClient: redisClient,
    keyPrefix: "rl_acct",
    points: 50,
    duration: 60,
  });

  // Write endpoints: 10 per hour per account
  writeLimiter = new RateLimiterRedis({
    storeClient: redisClient,
    keyPrefix: "rl_write",
    points: 10,
    duration: 3600,
  });
}

export function rateLimit() {
  return async (
    req: Request,
    res: Response,
    next: NextFunction,
  ): Promise<void> => {
    const ip = req.ip || "unknown";

    try {
      if (ipLimiter) {
        await ipLimiter.consume(ip);
      }
    } catch {
      res.status(429).json({ error: "Too many requests" });
      return;
    }

    next();
  };
}

export function rateLimitAccount() {
  return async (
    req: Request,
    res: Response,
    next: NextFunction,
  ): Promise<void> => {
    const address = req.stellarAddress;
    if (!address) {
      next();
      return;
    }

    try {
      if (accountLimiter) {
        await accountLimiter.consume(address);
      }
      next();
    } catch {
      res.status(429).json({ error: "Account rate limit exceeded" });
      return;
    }
  };
}

export function rateLimitWrite() {
  return async (
    req: Request,
    res: Response,
    next: NextFunction,
  ): Promise<void> => {
    const address = req.stellarAddress;
    if (!address) {
      next();
      return;
    }

    try {
      if (writeLimiter) {
        await writeLimiter.consume(address);
      }
      next();
    } catch {
      res
        .status(429)
        .json({ error: "Write rate limit exceeded (10 per hour)" });
      return;
    }

    next();
  };
}

/**
 * Middleware: Error handler
 */
export function errorHandler(
  err: Error,
  _req: Request,
  res: Response,
  _next: NextFunction,
): void {
  logger.error({ err }, "Internal server error");
  const response: Record<string, string> = { error: "Internal server error" };
  if (process.env.NODE_ENV === "development") {
    response.message = errorMessage(err);
  }
  res.status(500).json(response);
}
