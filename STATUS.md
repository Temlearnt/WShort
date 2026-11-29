# Implementation status

Last updated: 2026-11-28. Evidence labels: `[REAL]` implemented and covered by tests,
`[STUB]` compiles but does nothing, `[DOC]` design only, `[WINDOWS]` cannot run on this
machine (macOS), `[LIMIT]` known limitation.

## Verified in this repository

| Area | State | Evidence |
|---|---|---|
| Workspace: 11 crates + 2 apps + xtask | `[REAL]` | `cargo test --workspace`, `cargo clippy --all-targets` clean |
| Error taxonomy with stable `WSH-*` codes | `[REAL]` | 9 tests in `wshort-domain` (codes unique, shape, retryability) |
| Chord parsing/formatting (Ctrl/Alt/Shift/Win/AltGr, named keys, F-keys, numpad) | `[REAL]` | 14 tests in `wshort-shortcut` |
| Shortcut index: priority resolution, duplicate detection | `[REAL]` | 4 tests in `wshort-shortcut` |
| Config model (camelCase, `deny_unknown_fields`) + embedded defaults | `[REAL]` | default TOML round-trips to `Config::default()` |
| JSON Schema generated from Rust types | `[REAL]` | schema rejects unknown fields and wrong types |
| Semantic validation with human messages | `[REAL]` | 7 tests (ports, origins, chords, command ids, duplicates) |
| Migration chain v1→v2→v3, idempotent, golden fixtures | `[REAL]` | 6 unit + 4 integration tests; backup + rewrite verified |
| Atomic write (temp + fsync + rename) | `[REAL]` | no temp files left; crash-safety by construction |
| Config watcher (poll 500 ms, debounce 300 ms, content hash) | `[REAL]` | 3 tests (change, removal, no false positive) |
| Rotating log writer + path redaction | `[REAL]` | rotation/pruning test; home path becomes `~` in real log output |
| Composition root: ordered start, reverse shutdown, rollback | `[REAL]` | 4 tests including failure rollback |
| Safe mode (`--safe-mode`) | `[REAL]` | ignores user config, verified end-to-end with a broken config |
| `wshort doctor` (human + JSON, exit 0/1/2) | `[REAL]` | 4 tests; verified against missing/valid/broken config |

Total: **72 tests**, `cargo clippy --workspace --all-targets` with `unwrap_used`,
`expect_used`, `panic` denied in library code.

## Deliberately not implemented yet

| Area | State | Why |
|---|---|---|
| Tauri shell (tray, single instance, window) | `[DOC]` | WS-108 deferred to M4; adds a heavy build to a headless macOS environment and cannot be verified without a display |
| Word COM adapter | `[WINDOWS]` | needs Windows + desktop Word (M6); `doctor` reports `skip` |
| `WH_KEYBOARD_LL` hook + context gate | `[WINDOWS]` | needs Windows (M6) |
| Plugin runtime (`deno_core`) | `[DOC]` | M2 |
| JSON-RPC bridge, local API server | `[DOC]` | M3 |
| Office.js add-in | `[DOC]` | M7 |
| SQLite cache | `[DOC]` | M9; config is the only persistence needed today |
| Live config reload | `[LIMIT]` | watcher detects and logs changes; applying them is M5. The log line says so explicitly |

## Deviations from the blueprint (and why)

1. **Config wire format uses camelCase** (`schemaVersion`, `lateModifierWindowMs`) to match the
   API contract and `DATA_MODEL.md`; the early `ALGORITHMS.md` snippet used snake_case. Docs
   updated.
2. **Bindings are an array of tables** (`[[shortcuts.bindings]]`) instead of a flat
   `command = "chord"` map. Reason: a map cannot express `id`, `scope`, `params`, `allowRepeat`
   or sequences without a second parallel table. Docs updated.
3. **`chord` accepts a string or an array**, via an untagged `ChordSpec`. Reason: TOML should
   read like TOML; `chord = { chord = "..." }` is noise.
4. **Schema validation runs after migration**, not before. A v1 document cannot satisfy the v3
   schema, so validating first would reject every old config. `docs/ALGORITHMS.md` §1.6.2
   updated with the reasoning.
5. **Log rotation is by size with a UTC epoch-day in the filename**, not by wall-clock date
   formatting. Avoids a date/time dependency for no user-visible benefit.
6. **Config watcher polls** instead of using OS notifications — ADR-0013.
7. **`jsonschema` is built without default features** (no HTTP/file reference resolution).
   The generated schema is self-contained; disabling resolution removes a network stack from
   the trust boundary.

## Next

M2 (Deno core) runtime dasar selesai di `wshort-runtime`: isolate per plugin, loader, transpile, host bridge, timeout, dan heap limit. Masih perlu verifikasi Windows untuk benchmark, path jail, terminate, heap limit, dan snapshot. Lanjut M3 host ops atau WS-108.
