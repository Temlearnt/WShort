# ADR-0009: Local API loopback + token untuk add-in

**Status:** Accepted

## Context
Add-in berjalan di WebView2/browser sandbox; satu-satunya jalur ke core adalah HTTP(S)/WS.

## Decision
HTTP JSON-RPC di `127.0.0.1` dengan Bearer token per sesi, `Host` check, `Origin` allowlist,
TLS untuk add-in, pairing via kode 6 digit.

## Alternatives
1. **Named pipe** — aman, tapi tidak bisa diakses add-in.
2. **Custom protocol handler** (`wshort://`) — tidak didukung konsisten di WebView2 add-in.
3. **Cloud relay** — menambah privasi & biaya; ditolak untuk data dokumen.
4. **Tanpa koneksi** — add-in berdiri sendiri; kehilangan config/plugin/preset bersama.

## Consequences
- (+) Satu transport untuk add-in & tooling; mudah di-debug.
- (−) Permukaan serangan lokal baru → mitigasi di `SECURITY.md` §5 (token, Origin, Host,
  rate limit).
- (−) Butuh sertifikat lokal tepercaya (mkcert) — friction saat instalasi.
