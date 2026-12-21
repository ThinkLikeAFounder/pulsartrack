#!/bin/bash
# Database backup script with local staging and off-host replication.
# Retention policy:
#   - Local staging (/backups): 30 days (RETENTION_DAYS), cleaned up after each run.
#   - Off-host storage (S3-compatible bucket or remote host): 90 days minimum,
#     enforced via bucket lifecycle rules or remote host cron/retention policy.

set -eo pipefail

BACKUP_DIR="${BACKUP_DIR:-/backups}"
DB_HOST="${DB_HOST:-db}"
DB_USER="${POSTGRES_USER:-pulsartrack}"
DB_NAME="${POSTGRES_DB:-pulsartrack}"
TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
BACKUP_FILE="$BACKUP_DIR/pulsartrack_backup_${TIMESTAMP}.sql.gz"
RETENTION_DAYS="${RETENTION_DAYS:-30}"
MIN_BACKUP_BYTES=21

# Create backup directory if it doesn't exist
mkdir -p "$BACKUP_DIR"

echo "[$(date +'%Y-%m-%d %H:%M:%S')] Starting database backup..."

# Create compressed backup (pipefail ensures pg_dump errors are not masked by gzip)
if ! PGPASSWORD="${POSTGRES_PASSWORD:-}" pg_dump -h "$DB_HOST" -U "$DB_USER" -d "$DB_NAME" --no-owner --no-privileges | gzip > "$BACKUP_FILE"; then
  rm -f "$BACKUP_FILE"
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] ERROR: Database backup failed!" >&2
  exit 1
fi

BACKUP_BYTES=$(wc -c < "$BACKUP_FILE")
if [ ! -s "$BACKUP_FILE" ] || [ "$BACKUP_BYTES" -lt "$MIN_BACKUP_BYTES" ] || ! gzip -t "$BACKUP_FILE" 2>/dev/null; then
  rm -f "$BACKUP_FILE"
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] ERROR: Backup file failed integrity/size check ($BACKUP_BYTES bytes)!" >&2
  exit 1
fi

SIZE=$(du -h "$BACKUP_FILE" | cut -f1)
echo "[$(date +'%Y-%m-%d %H:%M:%S')] Database backup completed successfully: $BACKUP_FILE ($SIZE)"

  # Off-host replication (retention: 90 days via bucket lifecycle policy; 30 days local)
  if [ -n "${BACKUP_S3_BUCKET:-}" ]; then
    if ! command -v aws >/dev/null 2>&1; then
      echo "[$(date +'%Y-%m-%d %H:%M:%S')] ERROR: aws CLI not found; cannot upload to s3://${BACKUP_S3_BUCKET%/}/" >&2
      exit 1
    fi
    S3_ARGS=()
    if [ -n "${BACKUP_S3_ENDPOINT:-}" ]; then
      S3_ARGS+=(--endpoint-url "$BACKUP_S3_ENDPOINT")
    fi
    aws s3 cp "$BACKUP_FILE" "s3://${BACKUP_S3_BUCKET%/}/$(basename "$BACKUP_FILE")" "${S3_ARGS[@]}"
    echo "[$(date +'%Y-%m-%d %H:%M:%S')] Off-host backup uploaded to s3://${BACKUP_S3_BUCKET%/}/"
  elif [ -n "${BACKUP_REMOTE_DEST:-}" ]; then
    if ! command -v rsync >/dev/null 2>&1; then
      echo "[$(date +'%Y-%m-%d %H:%M:%S')] ERROR: rsync not found; cannot sync to $BACKUP_REMOTE_DEST" >&2
      exit 1
    fi
    rsync -az "$BACKUP_FILE" "$BACKUP_REMOTE_DEST"
    echo "[$(date +'%Y-%m-%d %H:%M:%S')] Off-host backup synced to $BACKUP_REMOTE_DEST"
  else
    echo "[$(date +'%Y-%m-%d %H:%M:%S')] WARNING: No off-host backup destination configured (set BACKUP_S3_BUCKET or BACKUP_REMOTE_DEST)"
  fi

  # Clean up old backups
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] Cleaning up backups older than $RETENTION_DAYS days..."
  find "$BACKUP_DIR" -name "pulsartrack_backup_*.sql.gz" -mtime "+$RETENTION_DAYS" -delete

  REMAINING=$(find "$BACKUP_DIR" -name "pulsartrack_backup_*.sql.gz" | wc -l)
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] Backup cleanup complete. $REMAINING backups retained."
