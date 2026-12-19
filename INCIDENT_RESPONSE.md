# Deployer Key Compromise Incident Runbook

Use this runbook when `STELLAR_DEPLOYER_SECRET` or the corresponding local
private key may have been exposed.

## Incident Command

1. Open a private incident channel and name an incident commander.
2. Notify the security contact (`security@drips.network`) and repository
   maintainers immediately. For a suspected live compromise, also notify the
   GitHub organization owners and the contract operations owner.
3. Record the discovery time, exposed secret location, affected repository,
   workflow run IDs, and any observed Stellar transactions.
4. Restrict access to the incident channel and preserve logs; do not post secret
   values or private keys in chat.

## Immediate Containment

1. Disable the deploy-testnet workflow or remove/replace
   `STELLAR_DEPLOYER_SECRET` in GitHub repository settings. A disabled workflow
   is preferable to leaving the leaked key usable.
2. Revoke the leaked key from every other system where it was stored.
3. Check testnet transactions from the compromised address for unauthorized
   deployments, initialization, admin changes, or contract calls.
4. Do not delete evidence. Capture transaction hashes and workflow logs before
   rotating or removing access.

## Create the Replacement Identity

On an approved secure workstation:

```bash
stellar keys generate --network testnet pulsartrack-deployer-new
stellar keys address pulsartrack-deployer-new
```

Fund the address if required. Export the secret only into a protected temporary
file or the GitHub Actions secret update UI. Never print it to CI logs.

## Move Contract Admin Authority

The old deployer key may still be the admin for deployed contracts. For every
entry in `deployments/deployed-testnet.json` that has a non-null contract ID:

1. Determine whether the contract exposes `propose_admin` and `accept_admin`.
   Contracts that do not expose these functions are not admin-bearing through
   this mechanism; record that result and escalate for a contract-specific
   recovery plan.
2. From the compromised old identity, propose the replacement address:

   ```bash
   stellar contract invoke \
     --id <CONTRACT_ID> \
     --source pulsartrack-deployer \
     --network testnet \
     -- propose_admin \
     --current_admin <OLD_DEPLOYER_ADDRESS> \
     --new_admin <NEW_DEPLOYER_ADDRESS>
   ```

3. From the replacement identity, accept the admin role:

   ```bash
   stellar contract invoke \
     --id <CONTRACT_ID> \
     --source pulsartrack-deployer-new \
     --network testnet \
     -- accept_admin \
     --new_admin <NEW_DEPLOYER_ADDRESS>
   ```

4. Verify the contract's admin getter or invoke a harmless admin-only read. Record
   the contract name, contract ID, transaction hashes, old/new addresses, and
   result.

Do not continue to the next contract until the previous transfer is verified.
If a proposal fails or the old key has already been revoked by an attacker,
stop and escalate to the contract operations owner; do not attempt to guess
alternate admin addresses.

## Rotate the GitHub Actions Secret

1. In GitHub repository settings, update `STELLAR_DEPLOYER_SECRET` with the
   replacement identity's secret.
2. Re-enable the deploy-testnet workflow only after all admin transfers are
   verified.
3. Run the workflow and confirm that it imports `pulsartrack-deployer`, deploys,
   initializes, and commits deployment records with the replacement identity.
4. Verify the workflow logs do not contain the secret.

## Recovery and Notification

1. Remove the old identity from approved local key stores and temporary files.
2. Check all deployed contract IDs and deployment records for unexpected
   changes.
3. Notify users and operators of any service impact. The incident commander
   determines whether to publish a public status update.
4. Send a final incident summary to `security@drips.network` and repository
   maintainers, including timeline, affected contracts, transaction hashes,
   containment actions, and follow-up tasks.
5. Schedule a post-incident review and rotate any other credentials exposed
   through the same machine or CI environment.
