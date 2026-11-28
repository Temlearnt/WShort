# ADR-0003: `deno_core` sebagai runtime JS

**Status:** Accepted

## Context
Plugin harus JavaScript/TypeScript, dapat di-sandbox sebagian, dengan startup cepat dan
kemampuan async.

## Decision
`deno_core` (V8) + `deno_ast` untuk transpile + snapshot prelude SDK. Satu isolate, satu thread.

## Alternatives
| Opsi | + | − |
|---|---|---|
| Node sidecar | npm, matang | Proses terpisah, ~50 MB+, IPC, sandbox lemah |
| QuickJS | Kecil, isolasi murah | Tanpa JIT, ekosistem TS terbatas |
| Boa | Rust murni | Belum produksi |
| V8 langsung (`rusty_v8`) | Kontrol penuh | Menulis ulang runtime (module loader, ops) |

## Consequences
- (+) TS native, `op2(async)` bersih, snapshot mempercepat init.
- (−) Binary besar (~25–40 MB), build V8 berat (CI butuh cache).
- (−) Tidak ada unload modul → reload = restart isolate.
- (−) Satu isolate bukan sandbox keamanan (lihat ADR-0007).
