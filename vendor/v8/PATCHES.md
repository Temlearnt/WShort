# Patches applied to vendor/v8

Source: https://github.com/denoland/rusty_v8
Crate: v8 150.4.0 (MIT). Original files copied verbatim except `build.rs`.

## build.rs — `maybe_symlink_root_dir`

Original code panics when the `gn_root` symlink cannot be created. On Windows a
directory symlink needs admin rights or Developer Mode, so any checkout whose
target directory lives on a different drive than `%CARGO_HOME%` fails to build
even though the prebuilt V8 archive is used (see denoland/rusty_v8#1563).

Patched behavior:

- Windows, `V8_FROM_SOURCE` unset, symlink creation fails:
  log a warning and keep the real crate path. Prebuilt builds only read
  `gen/src_binding_*.rs` from the crate root, so the symlink is not needed.
- Windows, `V8_FROM_SOURCE` set, symlink creation fails:
  panic with a clear message. GN produces invalid paths across drives, so
  building V8 from source still requires the project and target directory on
  the same drive (or admin rights / Developer Mode).

## Preconditions

- `vendor/v8` and the cargo target directory must be on the same Windows drive.
  The default target directory (`<repo>/target`) satisfies this, so the repo
  builds from `D:`, `E:`, `F:`, and so on without admin rights.
- `V8_FROM_SOURCE=1` is not supported by this trimmed vendor copy (it omits
  `v8/` and `third_party/`).
- `vendor/v8/Cargo.toml` keeps version `150.4.0` on purpose: the prebuilt
  archive URL is derived from `CARGO_PKG_VERSION`. Never bump it here; re-run
  `scripts/sync-vendor-v8.ps1` after upgrading `deno_core`.

## Re-sync

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/sync-vendor-v8.ps1
```

`pwsh` (PowerShell 7) is not required; the script targets Windows PowerShell 5.1.

The script copies the crate from the cargo registry, re-applies the patch, and
fails if the expected source snippet changed or the version does not match
`Cargo.lock`.
