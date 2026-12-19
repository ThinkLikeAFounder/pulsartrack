-- Idempotency keys for POST /campaigns (#1434).
--
-- A client retrying after a dropped response sends the same Idempotency-Key.
-- The unique index scopes keys per advertiser; NULLs are distinct in Postgres,
-- so campaigns created without a key are unaffected.

ALTER TABLE campaigns
  ADD COLUMN IF NOT EXISTS idempotency_key VARCHAR(128);

CREATE UNIQUE INDEX IF NOT EXISTS campaigns_advertiser_idempotency_key_key
  ON campaigns (advertiser, idempotency_key);
