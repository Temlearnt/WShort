# WShort

Keyboard-first formatting and document automation for Microsoft Word.

> **Status: scaffold.** Nothing here is implemented yet. The specification lives in
> `docs/` and every unverified claim is labelled `[POC]` or `[LIMIT]` there.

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

## Build

```bash
cargo test --workspace   # domain + shortcut logic only; no Word required
cargo run -p wshort-app -- --version
```

Word integration requires Windows + desktop Word. It is not exercised on macOS.
