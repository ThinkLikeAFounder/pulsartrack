#!/bin/bash
# Local-only self-signed certificates for nginx TLS termination.
# Production must use operator-supplied certificates instead.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SSL_DIR="$ROOT/nginx/ssl"
mkdir -p "$SSL_DIR"

if [ -f "$SSL_DIR/fullchain.pem" ] && [ -f "$SSL_DIR/privkey.pem" ]; then
  echo "TLS certificates already present in $SSL_DIR"
  exit 0
fi

openssl req -x509 -nodes -newkey rsa:2048 -days 365 \
  -keyout "$SSL_DIR/privkey.pem" \
  -out "$SSL_DIR/fullchain.pem" \
  -subj "/CN=localhost"

chmod 600 "$SSL_DIR/privkey.pem"
echo "Wrote development certificates to $SSL_DIR"
