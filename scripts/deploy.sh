#!/usr/bin/env bash
set -euo pipefail

# PulsarTrack - Stellar Deployment Script
# Deploys Soroban contracts with idempotency and flags

NETWORK="${STELLAR_NETWORK:-testnet}"
IDENTITY="${STELLAR_IDENTITY:-pulsartrack-deployer}"
OUTPUT_DIR="$(dirname "$0")/../deployments"
WASM_DIR="$(dirname "$0")/../target/wasm32-unknown-unknown/release"

FORCE=false
DRY_RUN=false
# Checkpoint/resume bookkeeping (#1411): per-contract outcome tracking so a
# partial run reports exactly what succeeded, what was skipped, and what
# failed, instead of just dying on the first error.
DEPLOYED_CONTRACTS=()
SKIPPED_CONTRACTS=()
FAILED_CONTRACTS=()

# Simple argument parsing
while [[ $# -gt 0 ]]; do
  case $1 in
    --force)
      FORCE=true
      shift
      ;;
    --dry-run)
      DRY_RUN=true
      shift
      ;;
    --network)
      NETWORK="$2"
      shift 2
      ;;
    --identity)
      IDENTITY="$2"
      shift 2
      ;;
    *)
      shift
      ;;
  esac
done

echo "=============================================="
echo "  PulsarTrack - Soroban Contract Deployment"
echo "  Network: $NETWORK"
echo "  Identity: $IDENTITY"
echo "  Force: $FORCE"
echo "  Dry Run: $DRY_RUN"
echo "=============================================="

# Ensure deployer identity exists (skip in dry run if possible)
if [ "$DRY_RUN" = false ]; then
  if ! stellar keys show "$IDENTITY" &>/dev/null; then
    echo "[Setup] Generating deployer keypair: $IDENTITY"
    stellar keys generate --network "$NETWORK" "$IDENTITY"
  fi
  DEPLOYER_ADDRESS=$(stellar keys address "$IDENTITY")
  echo "[Info] Deployer address: $DEPLOYER_ADDRESS"
  
  if [ "$NETWORK" = "testnet" ]; then
    echo "[Funding] Requesting testnet XLM from Friendbot..."
    FUND_RESULT=$(curl -s -w "%{http_code}" "https://friendbot.stellar.org?addr=$DEPLOYER_ADDRESS")
    if [ "${FUND_RESULT: -3}" != "200" ]; then
      echo "[Warning] Friendbot request may have failed"
    fi

    echo "[Waiting] Confirming account is funded..."
    for i in $(seq 1 30); do
      if stellar keys show "$IDENTITY" --network "$NETWORK" 2>/dev/null | grep -q "sequence"; then
        echo "[OK] Account funded"
        break
      fi
      [ "$i" -eq 30 ] && echo "[Error] Account not funded after 60s" && exit 1
      sleep 2
    done
  fi
else
  DEPLOYER_ADDRESS="DRY_RUN_ADDRESS"
  echo "[Info] Dry run mode - skipping identity check/funding"
fi

# Stabilized deployment file (avoid writing records during dry-run)
mkdir -p "$OUTPUT_DIR"
if [ "$DRY_RUN" = true ]; then
  DEPLOY_FILE="$(mktemp -t "pulsartrack-deployed-$NETWORK.XXXXXX.json")"
  echo '{"network": "'"$NETWORK"'", "deployer": "'"$DEPLOYER_ADDRESS"'", "contracts": {}}' > "$DEPLOY_FILE"
  echo "[Info] Dry run mode - not writing deployment record to $OUTPUT_DIR"
else
  DEPLOY_FILE="$OUTPUT_DIR/deployed-$NETWORK.json"
  if [ ! -f "$DEPLOY_FILE" ]; then
    echo '{"network": "'"$NETWORK"'", "deployer": "'"$DEPLOYER_ADDRESS"'", "contracts": {}}' > "$DEPLOY_FILE"
  fi

  # Ensure we never persist the dry-run placeholder as a deployer address
  python3 -c '
import json
import sys

deploy_file, deployer = sys.argv[1], sys.argv[2]
with open(deploy_file, encoding="utf-8") as f:
    data = json.load(f)

if data.get("deployer") == "DRY_RUN_ADDRESS":
    raise SystemExit("Deployment file has DRY_RUN_ADDRESS as deployer; aborting. Update the record or re-deploy without --dry-run.")

if not data.get("deployer"):
    data["deployer"] = deployer
    with open(deploy_file, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
        f.write("\n")
' "$DEPLOY_FILE" "$DEPLOYER_ADDRESS"
fi

# Build all contracts (unless already built or dry run)
if [ "$DRY_RUN" = false ]; then
  echo ""
  echo "[Build] Building all Soroban contracts..."
  cargo build --release --target wasm32-unknown-unknown 2>&1 | tail -5
fi

# Checkpoint helpers. The deployment record doubles as the deploy checkpoint:
# each successful contract deploy immediately persists its contract id plus
# the SHA-256 of the wasm it was deployed from (wasm_checksums/<name>). A later
# run can therefore tell "already deployed and unchanged" (skip) apart from
# "recorded from an older build" (redeploy), and can resume after a partial
# failure without re-doing already-successful work.
read_wasm_checksum() {
  python3 - "$DEPLOY_FILE" "$1" <<'PY' 2>/dev/null || echo ""
import json
import sys

deploy_file, name = sys.argv[1], sys.argv[2]
try:
    with open(deploy_file, encoding="utf-8") as f:
        data = json.load(f)
    print(data.get("wasm_checksums", {}).get(name, ""))
except Exception:
    print("")
PY
}

wasm_sha256() {
  python3 - "$1" <<'PY'
import hashlib
import sys

with open(sys.argv[1], "rb") as f:
    print(hashlib.sha256(f.read()).hexdigest())
PY
}

write_checkpoint() {
  local NAME="$1"
  local CONTRACT_ID="$2"
  local WASM_HASH="$3"

  # Update deploy file and ensure it persists
  python3 - "$NAME" "$CONTRACT_ID" "$WASM_HASH" "$DEPLOY_FILE" <<'PY'
import datetime
import json
import sys

name, contract_id, wasm_hash, deploy_file = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
with open(deploy_file, encoding="utf-8") as f:
    data = json.load(f)
data.setdefault("contracts", {})[name] = contract_id
data.setdefault("wasm_checksums", {})[name] = wasm_hash
data["last_updated"] = datetime.datetime.utcnow().isoformat()
with open(deploy_file, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
PY
}

# Deploy a single contract. Failures are recorded instead of aborting the run,
# so the remaining contracts still deploy and the summary names every failure.
deploy_one() {
  local NAME="$1"
  local WASM_NAME="$2"
  local WASM_PATH="$WASM_DIR/${WASM_NAME}.wasm"
  local WASM_HASH=""
  if [ -f "$WASM_PATH" ]; then
    WASM_HASH=$(wasm_sha256 "$WASM_PATH")
  fi

  # Check if already deployed
  local EXISTING_ID
  EXISTING_ID=$(
    python3 - "$DEPLOY_FILE" "$NAME" <<'PY' 2>/dev/null || echo ""
import json
import sys

deploy_file, name = sys.argv[1], sys.argv[2]
with open(deploy_file, encoding="utf-8") as f:
    data = json.load(f)
print(data["contracts"].get(name, ""))
PY
  )

  # Checkpoint/resume: only skip when the record holds the id AND the wasm
  # checksum that produced it, and the current wasm is unchanged.
  if [ -n "$EXISTING_ID" ] && [ "$FORCE" = false ]; then
    local RECORDED_HASH
    RECORDED_HASH=$(read_wasm_checksum "$NAME")
    if [ -n "$WASM_HASH" ] && [ "$RECORDED_HASH" = "$WASM_HASH" ]; then
      echo "[Skip] $NAME already deployed and unchanged: $EXISTING_ID"
      SKIPPED_CONTRACTS+=("$NAME")
      return 0
    fi
    echo "[Resume] $NAME has no/older wasm checksum on record; redeploying"
  fi

  if [ "$DRY_RUN" = true ]; then
    echo "[Dry Run] Would deploy $NAME ($WASM_PATH)"
    return 0
  fi

  if [ ! -f "$WASM_PATH" ]; then
    echo "[Error] $NAME - WASM not found: $WASM_PATH"
    return 1
  fi

  echo "[Deploy] $NAME..."
  local CONTRACT_ID
  CONTRACT_ID=$(stellar contract deploy \
    --wasm "$WASM_PATH" \
    --source "$IDENTITY" \
    --network "$NETWORK" \
    2>/dev/null) || {
    echo "[Error] Failed to deploy $NAME"
    return 1
  }

  echo "  -> $CONTRACT_ID"

  write_checkpoint "$NAME" "$CONTRACT_ID" "$WASM_HASH"
  DEPLOYED_CONTRACTS+=("$NAME")
}

deploy_contract() {
  deploy_one "$@" || FAILED_CONTRACTS+=("$1")
}

# Core contracts
deploy_contract "ad_registry"           "pulsar_ad_registry"
deploy_contract "campaign_orchestrator" "pulsar_campaign_orchestrator"
deploy_contract "escrow_vault"          "pulsar_escrow_vault"
deploy_contract "fraud_prevention"      "pulsar_fraud_prevention"
deploy_contract "payment_processor"     "pulsar_payment_processor"

# Governance
deploy_contract "governance_token"      "pulsar_governance_token"
deploy_contract "governance_dao"        "pulsar_governance_dao"
deploy_contract "governance_core"       "pulsar_governance_core"
deploy_contract "timelock_executor"     "pulsar_timelock_executor"

# Publisher
deploy_contract "publisher_verification" "pulsar_publisher_verification"
deploy_contract "publisher_network"      "pulsar_publisher_network"
deploy_contract "publisher_reputation"   "pulsar_publisher_reputation"

# Analytics
deploy_contract "analytics_aggregator"  "pulsar_analytics_aggregator"
deploy_contract "campaign_analytics"    "pulsar_campaign_analytics"
deploy_contract "campaign_lifecycle"    "pulsar_campaign_lifecycle"

# Privacy & Targeting
deploy_contract "privacy_layer"         "pulsar_privacy_layer"
deploy_contract "targeting_engine"      "pulsar_targeting_engine"
deploy_contract "audience_segments"     "pulsar_audience_segments"
deploy_contract "identity_registry"     "pulsar_identity_registry"
deploy_contract "kyc_registry"          "pulsar_kyc_registry"

# Marketplace
deploy_contract "auction_engine"        "pulsar_auction_engine"
deploy_contract "creative_marketplace"  "pulsar_creative_marketplace"

# Financial
deploy_contract "subscription_manager"  "pulsar_subscription_manager"
deploy_contract "subscription_benefits" "pulsar_subscription_benefits"
deploy_contract "liquidity_pool"        "pulsar_liquidity_pool"
deploy_contract "milestone_tracker"     "pulsar_milestone_tracker"
deploy_contract "multisig_treasury"     "pulsar_multisig_treasury"
deploy_contract "oracle_integration"    "pulsar_oracle_integration"
deploy_contract "payout_automation"     "pulsar_payout_automation"
deploy_contract "performance_oracle"    "pulsar_performance_oracle"
deploy_contract "recurring_payment"     "pulsar_recurring_payment"
deploy_contract "refund_processor"      "pulsar_refund_processor"
deploy_contract "revenue_settlement"    "pulsar_revenue_settlement"
deploy_contract "rewards_distributor"   "pulsar_rewards_distributor"

# Bridge & Utility
deploy_contract "token_bridge"          "pulsar_token_bridge"
deploy_contract "wrapped_token"         "pulsar_wrapped_token"
deploy_contract "dispute_resolution"    "pulsar_dispute_resolution"
deploy_contract "budget_optimizer"      "pulsar_budget_optimizer"
deploy_contract "anomaly_detector"      "pulsar_anomaly_detector"

# Access Control & Treasury
deploy_contract "access_control"        "pulsar_access_control"
deploy_contract "treasury_manager"      "pulsar_treasury_manager"
deploy_contract "vesting_schedule"      "pulsar_vesting_schedule"
deploy_contract "whitelist_registry"    "pulsar_whitelist_registry"

# Failure summary (#1411): name exactly which contracts succeeded, which were
# skipped as already deployed, and which failed, then fail the run so the
# workflow surfaces it. The persisted checkpoint lets a re-run resume.
if [ "${#FAILED_CONTRACTS[@]}" -gt 0 ]; then
  echo ""
  echo "=============================================="
  echo "  Deployment INCOMPLETE"
  echo "  Deployed this run (${#DEPLOYED_CONTRACTS[@]}): ${DEPLOYED_CONTRACTS[*]:-none}"
  echo "  Skipped, already deployed (${#SKIPPED_CONTRACTS[@]}): ${SKIPPED_CONTRACTS[*]:-none}"
  echo "  FAILED (${#FAILED_CONTRACTS[@]}): ${FAILED_CONTRACTS[*]}"
  echo "  Partial checkpoint saved to: $DEPLOY_FILE"
  echo "  Re-run the workflow to resume from the checkpoint."
  echo "=============================================="
  exit 1
fi

echo ""
echo "=============================================="
echo "  Deployment complete!"
echo "  Deployed this run (${#DEPLOYED_CONTRACTS[@]}): ${DEPLOYED_CONTRACTS[*]:-none}"
echo "  Skipped, already deployed (${#SKIPPED_CONTRACTS[@]}): ${SKIPPED_CONTRACTS[*]:-none}"
if [ "$DRY_RUN" = true ]; then
  echo "  Dry run complete (no deployment record written)"
else
  echo "  Results saved to: $DEPLOY_FILE"
fi
echo "=============================================="
