# Test certificates

Two self-signed certificates for `localhost` / `127.0.0.1`, used by `tests/remote.rs` to test
trusting a certificate on first use (cert A) and refusing a changed one (cert B). The keys are
test-only and protect nothing.

Each was made with:

```sh
openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout a.key -out a.crt -days 7300 -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" \
  -addext "basicConstraints=critical,CA:FALSE" \
  -addext "keyUsage=critical,digitalSignature,keyEncipherment" -addext "extendedKeyUsage=serverAuth"
```
