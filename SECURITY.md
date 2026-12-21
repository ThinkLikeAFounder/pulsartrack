# Security Policy

## Supported Versions

PulsarTrack is currently in active pre-1.0 development (`v0.1.0`). We support and provide security updates for the current active development target (`main` branch / latest `0.x` release):

| Component | Supported Versions |
|-----------|--------------------|
| Smart Contracts (Soroban) | `0.x` (latest on `main`) |
| Frontend Web Application | `0.x` (latest on `main`) |
| Backend Services / APIs | `0.x` (latest on `main`) |

Older versions or stale development branches are not supported with backported security updates. This policy will be revisited and updated once formal versioned releases reach `v1.0.0`.


## Reporting a Vulnerability

**Please do NOT report security vulnerabilities through public GitHub issues.**

If you believe you have found a security vulnerability in PulsarTrack, please report it to us privately to ensure it can be addressed before being publicly disclosed. 

Please send an email to: **security@drips.network** (or open a confidential security advisory on GitHub).

In your report, please include:
- A description of the vulnerability and its potential impact.
- Steps to reproduce the issue (proof-of-concept scripts or detailed instructions).
- The specific files or endpoints affected.
- Any potential mitigation or workaround if you have one.

## Response Timeline

We take all security reports seriously and commit to the following timelines:
- **Acknowledgment:** Within 48 hours of your report.
- **Triage & Initial Assessment:** Within 7 days of acknowledgment.
- **Resolution & Patch:** We aim to release a patch or mitigation for critical vulnerabilities within 14 days, though complex issues affecting smart contracts may take longer due to required testing and auditing.

## Secret Rotation

Treat the following values as secrets. Generate replacements with an approved
password manager or cryptographic tool, store them in the deployment secret
manager, and never paste them into issue comments, chat, or source control.

### `JWT_SECRET`

The current backend accepts one signing secret. Rotating it invalidates every
existing JWT immediately, so users will be asked to authenticate again. There
is no dual-secret grace period in the current implementation.

1. Announce a short maintenance window and warn users that active sessions will
   end.
2. Generate a new high-entropy secret (at least 32 random bytes).
3. Update `JWT_SECRET` in the deployment secret manager.
4. Restart the backend with a rolling deploy. Verify login, token issuance, and
   protected API requests.
5. Confirm that old tokens are rejected and monitor authentication failures.

Do not add a second secret to the deployment configuration without first
adding backend support for validating old and new secrets during a grace
period.

### Database password (`DB_PASSWORD` / `POSTGRES_PASSWORD`)

The backend calls this value `DB_PASSWORD`; the compose files expose it as
`POSTGRES_PASSWORD`. Rotate it without interrupting database availability:

1. Generate a replacement password and keep the old password available for the
   transition.
2. Connect to the database through the existing password and change the role:

   ```bash
   docker compose exec db psql -U pulsartrack -d pulsartrack
   # At the psql prompt:
   \password pulsartrack
   ```

   Enter the replacement password twice. The database remains available while
   this changes the role credential.
3. Update `DB_PASSWORD` (or `POSTGRES_PASSWORD` in compose deployments) in the
   deployment secret manager and restart only backend instances. Existing
   backend connections can fail during the restart; the backend should reconnect
   with the new credential.
4. Verify migrations, reads, and writes, then remove the old password from any
   local shell history or temporary secret store.

If the database is managed outside Docker, use the provider's password rotation
workflow and keep the old credential valid until all backend instances have
restarted.

### `REDIS_PASSWORD`

Redis supports a short dual-password grace period. Use the old password for the
first command, then update the deployment secret and restart backend instances:

```bash
docker compose exec \
  -e OLD_REDIS_PASSWORD="$OLD_REDIS_PASSWORD" \
  -e NEW_REDIS_PASSWORD="$NEW_REDIS_PASSWORD" \
  redis sh -c \
  'REDISCLI_AUTH="$OLD_REDIS_PASSWORD" redis-cli ACL SETUSER default resetpass \
   ">$OLD_REDIS_PASSWORD" ">$NEW_REDIS_PASSWORD"'
```

1. Set both old and new passwords in Redis as shown above.
2. Update `REDIS_PASSWORD` in the deployment secret manager.
3. Restart backend instances so they connect with the new password. Existing
   Redis connections can continue using the old password during this step.
4. Verify cache reads/writes and rate limiting.
5. Remove the old password:

   ```bash
   docker compose exec \
     -e NEW_REDIS_PASSWORD="$NEW_REDIS_PASSWORD" \
     redis sh -c \
     'REDISCLI_AUTH="$NEW_REDIS_PASSWORD" redis-cli ACL SETUSER default resetpass \
      ">$NEW_REDIS_PASSWORD"'
   ```

The compose command will use the new password when the Redis container is
recreated. Do not remove the old password until every backend instance has
restarted successfully.

### Deployer key (`STELLAR_DEPLOYER_SECRET`)

This key is used by GitHub Actions to deploy and initialize testnet contracts.
It is not a user login credential, but it may retain contract-admin authority.
Routine rotation therefore requires both GitHub secret replacement and an
admin transfer.

1. Generate and fund a new testnet identity on an approved secure workstation.
2. For every deployed admin-bearing contract, propose the new address from the
   old identity and accept it from the new identity. Record each contract ID,
   old admin, new admin, transaction hash, and result.
3. Update the repository's `STELLAR_DEPLOYER_SECRET` GitHub Actions secret.
   Keep the old secret available only until the admin transfer and a test deploy
   succeed.
4. Run the testnet deployment workflow and verify a dry-run or non-destructive
   operation with the new identity.
5. Remove the old identity from secure local storage and revoke its access from
   any other systems.

If the key is suspected of compromise, follow
[the deployer-key incident runbook](INCIDENT_RESPONSE.md) instead.

## Scope

### In Scope
The following components are fully in scope for security reports:
- **Soroban Smart Contracts:** Any contract deployed under the PulsarTrack project (e.g., publisher-reputation, subscription-manager, campaign-orchestrator).
- **Backend API:** All backend services and endpoints maintained by PulsarTrack.
- **Frontend App:** Client-side validation, wallet interactions, and general web vulnerabilities (XSS, CSRF, etc.) within the main web application.

### Out of Scope
The following are explicitly **out of scope**:
- Theoretical vulnerabilities without a reproducible proof-of-concept.
- Vulnerabilities relying on social engineering, phishing, or physical access.
- Bugs in third-party dependencies (unless the vulnerability is introduced by our specific misuse of the library).
- Issues related to the Stellar network itself or the Soroban execution environment (please report these directly to the Stellar Development Foundation).
- Denial of Service (DoS) attacks requiring massive external resources.

## Accepted Dependency Advisories

Last audited: `2026-12-21`. Recheck with `npm audit` in `backend/` and
`npm audit --audit-level=high` in `frontend/`, and update the audit date above
whenever `npm audit fix` is run in both workspaces.

### Pending Remediation (Not Accepted)

The following advisories have fixes available via `npm audit fix` and must be
resolved in `backend/` and `frontend/` rather than accepted:

| Package | Severity | Workspace | Remediation |
|---|---|---|---|
| `vite` (`8.3.0 - 8.3.6`) | Critical | `backend/`, `frontend/` | Run `npm audit fix` |
| `ws` (`8.0.0 - 8.22.2`) | High | `backend/` | Run `npm audit fix` |

### Accepted Exceptions

The advisory below remains because no non-breaking fix exists. It is accepted
until the listed follow-up lands.

| Package | Severity | Path | Why accepted | Follow-up |
|---|---|---|---|---|
| `crypto-bigint` <0.7.6 ([RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387)) | High | `soroban-sdk` 22 -> `soroban-env-host` -> `k256` 0.13 -> `elliptic-curve` 0.13 | Every published Soroban SDK line still pins `elliptic-curve ^0.13`, and no `elliptic-curve` 0.13 release uses `crypto-bigint >=0.7.6`. `soroban-env-host` is declared only for `cfg(not(target_family = "wasm"))`, so the affected arithmetic is not present in the deployed contracts. Scoped exception lives in `.cargo/audit.toml`. | Remove `.cargo/audit.toml` once the Soroban dependency chain resolves `crypto-bigint >=0.7.6`, then rerun `cargo audit`. |

## Bug Bounty

We highly value the work of the security community. At this time, all validated and accepted reports of critical or high severity vulnerabilities in our core smart contracts may be eligible for a bug bounty. 

Bounty amounts are determined on a case-by-case basis depending on the severity and impact of the vulnerability. Tiers generally range from:
- **Critical:** Complete loss of funds or core protocol failure.
- **High:** Contract logic bypass or unauthorized data manipulation.
- **Medium/Low:** Limited impact UI bugs or defense-in-depth issues.

## Safe Harbor

We support safe harbor for security researchers who:
- Report the vulnerability to us privately and give us reasonable time to fix it before public disclosure.
- Make a good faith effort to avoid privacy violations, destruction of data, and interruption or degradation of our service.
- Do not exploit the vulnerability beyond what is necessary to demonstrate the issue.
- Comply with all applicable laws.

If you conduct your research and reporting in accordance with these guidelines, we will consider your actions authorized and will not initiate or support any legal action against you related to your research.
