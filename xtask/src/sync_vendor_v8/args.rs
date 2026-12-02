use std::path::PathBuf;

use super::error::SyncError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Sync,
    Check,
    PatchOnly,
}

#[derive(Debug)]
pub struct Options {
    pub mode: Mode,
    pub registry_src: Option<PathBuf>,
    pub allow_version_change: bool,
}

#[derive(Debug)]
pub enum Action {
    Help,
    Run(Options),
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Action, SyncError> {
    let mut mode = Mode::Sync;
    let mut registry_src = None;
    let mut allow_version_change = false;
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--check" => {
                if mode != Mode::Sync {
                    return Err(SyncError::Usage(
                        "--check and --patch-only are mutually exclusive".into(),
                    ));
                }
                mode = Mode::Check;
            }
            "--patch-only" => {
                if mode != Mode::Sync {
                    return Err(SyncError::Usage(
                        "--check and --patch-only are mutually exclusive".into(),
                    ));
                }
                mode = Mode::PatchOnly;
            }
            "--allow-version-change" => allow_version_change = true,
            "--registry-src" => {
                let Some(value) = iter.next() else {
                    return Err(SyncError::Usage("--registry-src requires a path".into()));
                };
                registry_src = Some(PathBuf::from(value));
            }
            other => return Err(SyncError::Usage(other.to_string())),
        }
    }

    Ok(Action::Run(Options {
        mode,
        registry_src,
        allow_version_change,
    }))
}

pub const HELP: &str = "\
Usage: cargo xtask sync-vendor-v8 [OPTIONS]

Synchronize vendor/v8 from the cargo registry and apply the WShort build.rs patch.

Options:
  --check                  Compare only; do not write. Exit 2 on drift.
  --patch-only             Only re-apply the build.rs patch.
  --allow-version-change   Allow Cargo.lock and vendor/v8 to differ.
  --registry-src <PATH>    Use this v8 crate source instead of the cargo registry.
  -h, --help               Show this help.

Typical use:
  cargo xtask sync-vendor-v8
  cargo xtask sync-vendor-v8 --check
  cargo xtask sync-vendor-v8 --patch-only
";
