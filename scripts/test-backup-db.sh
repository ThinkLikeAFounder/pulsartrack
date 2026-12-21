#!/bin/bash
# Verifies scripts/backup-db.sh fails non-zero on pg_dump failure (pipefail)
# and leaves existing backups untouched.
set -euo pipefail

TMP_DIR=$(mktemp -d)
trap 'rm -rf "$TMP_DIR"' EXIT

mkdir -p "$TMP_DIR/bin" "$TMP_DIR/backups"
cat > "$TMP_DIR/bin/pg_dump" <<'EOF'
#!/bin/sh
echo "pg_dump: authentication failed" >&2
exit 1
EOF
chmod +x "$TMP_DIR/bin/pg_dump"

# Seed an older backup to verify retention cleanup does not run on failure
touch "$TMP_DIR/backups/pulsartrack_backup_20200101_000000.sql.gz"

if PATH="$TMP_DIR/bin:$PATH" BACKUP_DIR="$TMP_DIR/backups" POSTGRES_PASSWORD="wrong" \
  "$(dirname "$0")/backup-db.sh" >/dev/null 2>&1; then
  echo "FAIL: backup-db.sh exited 0 when pg_dump failed" >&2
  exit 1
fi

COUNT=$(find "$TMP_DIR/backups" -name "pulsartrack_backup_*.sql.gz" | wc -l | tr -d ' ')
if [ "$COUNT" -ne 1 ]; then
  echo "FAIL: expected 1 existing backup retained, found $COUNT" >&2
  exit 1
fi

echo "PASS: backup-db.sh exited non-zero on pg_dump failure and preserved existing backups"
