# TLS certificates

Place operator-supplied certificate files here before starting the nginx service:

- `fullchain.pem` — certificate chain
- `privkey.pem` — private key

These files are gitignored. Do not commit private keys.

For local development only:

```bash
./scripts/generate-dev-certs.sh
```

Production deployments must use certificates from Let's Encrypt/certbot or your own CA.
