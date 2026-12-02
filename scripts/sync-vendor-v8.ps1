# Rebuilds vendor/v8 from the cargo registry and re-applies the WShort patch.
# Run after upgrading deno_core (which pins v8).
# Requires: Rust toolchain, network only if the crate is not in the local registry cache.

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $repo 'vendor\v8'
$lock = Join-Path $repo 'Cargo.lock'

if (-not (Test-Path $lock)) { throw "Cargo.lock not found at $lock" }

# Version pinned by Cargo.lock (deno_core depends on an exact v8 version).
$lockText = Get-Content $lock -Raw
$m = [regex]::Match($lockText, 'name = "v8"\r?\nversion = "([^"]+)"')
if (-not $m.Success) { throw 'v8 not found in Cargo.lock' }
$version = $m.Groups[1].Value

if (-not (Test-Path $vendor)) { New-Item -ItemType Directory -Force $vendor | Out-Null }
$vendorToml = Join-Path $vendor 'Cargo.toml'
if (-not (Test-Path $vendorToml)) { throw "Vendor crate missing: $vendorToml" }
$vendorText = Get-Content $vendorToml -Raw
$vm = [regex]::Match($vendorText, '(?m)^version = "([^"]+)"')
if (-not $vm.Success) { throw 'Could not read version from vendor Cargo.toml' }
if ($vm.Groups[1].Value -ne $version) {
  throw "Version mismatch: vendor=$($vm.Groups[1].Value) lock=$version. Re-run after updating deno_core."
}

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$registryRoot = Join-Path $cargoHome 'registry\src'
$crateDir = Get-ChildItem $registryRoot -Directory |
  ForEach-Object { Join-Path $_.FullName "v8-$version" } |
  Where-Object { Test-Path $_ } |
  Select-Object -First 1
if (-not $crateDir) {
  throw "v8-$version not found under $registryRoot. Run 'cargo fetch' first."
}

Write-Host "Syncing v8 $version from $crateDir"

Copy-Item (Join-Path $crateDir 'Cargo.toml') $vendor -Force
Copy-Item (Join-Path $crateDir 'build.rs') $vendor -Force
Copy-Item (Join-Path $crateDir 'README.md') $vendor -Force
Copy-Item (Join-Path $crateDir '.gn') $vendor -Force
Copy-Item (Join-Path $crateDir 'BUILD.gn') $vendor -Force
foreach ($d in 'src','gen','tests','examples','benches','tools') {
  Remove-Item (Join-Path $vendor $d) -Recurse -Force -ErrorAction SilentlyContinue
  Copy-Item (Join-Path $crateDir $d) $vendor -Recurse -Force
}

$buildRs = Join-Path $vendor 'build.rs'
$text = Get-Content $buildRs -Raw
$old = @'
              retries += 1;
              std::thread::sleep(std::time::Duration::from_millis(
                50 * retries,
              ));
              if retries > 4 {
                panic!("Failed to create symlink");
              }
'@
$new = @'
              retries += 1;
              std::thread::sleep(std::time::Duration::from_millis(
                50 * retries,
              ));
              if retries > 4 {
                // WShort patch: cross-drive symlinks need admin or Developer
                // Mode on Windows. Prebuilt builds only read files from the
                // crate root, so the real path is fine.
                if env_bool("V8_FROM_SOURCE") {
                  panic!(
                    "Failed to create symlink {symlink:?} -> {target:?}: \
                     building V8 from source across drives is unsupported. \
                     Put the project and target directory on the same drive, \
                     or run elevated / enable Developer Mode."
                  );
                }
                eprintln!(
                  "warning: could not create symlink {symlink:?} -> {target:?}; \
                   continuing with the real path (prebuilt build)"
                );
                return;
              }
'@
if (-not $text.Contains($old)) {
  throw 'Expected build.rs snippet not found; upstream changed. Update the patch in scripts/sync-vendor-v8.ps1.'
}
Set-Content -Path $buildRs -Value ($text.Replace($old, $new)) -NoNewline

if (-not (Test-Path (Join-Path $vendor 'LICENSE'))) {
  throw 'vendor/v8/LICENSE is missing; restore the MIT license before committing.'
}

Write-Host 'vendor/v8 synced and patched.'
