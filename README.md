# WShort

Keyboard-first formatting and document automation for Microsoft Word.

> **Status: M1 (Rust host core) implemented, Word integration not started.** Config,
> validation, migration, logging, safe mode, lifecycle and `wshort doctor` are real and
> tested (72 tests). There is no hook, no COM adapter, no tray and no plugin runtime yet.
> See `STATUS.md` for the exact boundary, and `docs/` for the specification where every
> unverified claim is labelled `[POC]` or `[LIMIT]`.

## What this is

| Piece | Tech | Role |
|---|---|---|
| Core | Rust | Shortcut engine, command registry, Word COM adapter, plugin host |
| Runtime | `deno_core` | Plugin JS/TS execution |
| Desktop | Tauri 2 + React | Shortcut config, plugins, settings |
| Add-in | Office.js + React | Task pane, ribbon (limited feature set) |
| Web | React | Plugin registry, docs, presets |
| SDK | TypeScript | Plugin + add-in client |

## Read this first

1. `docs/00-INDEX.md` — verified findings that shaped the design
2. `docs/ARCHITECTURE.md` — layers, patterns, diagrams
3. `docs/ALGORITHMS.md` — shortcut engine, caption/numbering, bibliography
4. `docs/ROADMAP.md` — milestones and the PoCs that gate them

## Build and run

```bash
cargo test --workspace            # 72 tests, no Word required
cargo run -p wshort-app -- --version
cargo run -p wshort-app -- --doctor          # human-readable diagnosis
cargo run -p wshort-app -- --doctor --json   # machine-readable (exit 0/1/2)
cargo run -p wshort-app -- --safe-mode       # ignore user config
```

`wshort doctor` is the first thing to run when something is wrong: it reports config
parse/schema status, data and log directory writability, plugin count, and platform
capability (Word/COM and the low-level hook are Windows-only and report `skip` elsewhere).

Word integration requires Windows + desktop Word. It is not exercised on macOS, and the
code does not claim otherwise.
