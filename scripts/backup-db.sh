#!/bin/bash

set -e

BACKUP_DIR="/backups"
DB_HOST="db"
DB_USER="pulsartrack"
DB_NAME="pulsartrack"
TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
BACKUP_FILE="$BACKUP_DIR/pulsartrack_backup_${TIMESTAMP}.sql.gz"
RETENTION_DAYS=30

# Create backup directory if it doesn't exist
mkdir -p "$BACKUP_DIR"

echo "[$(date +'%Y-%m-%d %H:%M:%S')] Starting database backup..."

# Create compressed backup
PGPASSWORD="$POSTGRES_PASSWORD" pg_dump -h "$DB_HOST" -U "$DB_USER" -d "$DB_NAME" --no-owner --no-privileges | gzip > "$BACKUP_FILE"

if [ $? -eq 0 ]; then
  SIZE=$(du -h "$BACKUP_FILE" | cut -f1)
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] Database backup completed successfully: $BACKUP_FILE ($SIZE)"

  # Clean up old backups
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] Cleaning up backups older than $RETENTION_DAYS days..."
  find "$BACKUP_DIR" -name "pulsartrack_backup_*.sql.gz" -mtime "+$RETENTION_DAYS" -delete

  REMAINING=$(find "$BACKUP_DIR" -name "pulsartrack_backup_*.sql.gz" | wc -l)
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] Backup cleanup complete. $REMAINING backups retained."
else
  echo "[$(date +'%Y-%m-%d %H:%M:%S')] ERROR: Database backup failed!"
  exit 1
fi
