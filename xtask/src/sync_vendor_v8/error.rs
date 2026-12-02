use std::path::PathBuf;

/// Errors from the vendor synchronization task. Every variant carries enough
/// context to let a maintainer act without reading the source.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("{action} {path}: {source}")]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("could not find the repository root from CARGO_MANIFEST_DIR")]
    RepoRootMissing,

    #[error("could not read Cargo.lock at {path}")]
    LockMissing { path: PathBuf },

    #[error("Cargo.lock does not contain a [[package]] entry named \"v8\"")]
    LockVersionMissing,

    #[error("vendor manifest is missing at {path}")]
    VendorManifestMissing { path: PathBuf },

    #[error("could not find a version in {path}")]
    ManifestVersionMissing { path: PathBuf },

    #[error(
        "v8 version mismatch: Cargo.lock has {lock}, vendor/v8/Cargo.toml has {vendor}. \
         Run with --allow-version-change to sync the new version."
    )]
    VersionMismatch { lock: String, vendor: String },

    #[error("CARGO_HOME, HOME, and USERPROFILE are all unset")]
    CargoHomeMissing,

    #[error("cargo registry source directory does not exist at {path}")]
    RegistryRootMissing { path: PathBuf },

    #[error("v8-{version} was not found under {root}; run `cargo fetch` first")]
    RegistryNotFound { version: String, root: PathBuf },

    #[error("--registry-src {path} does not contain a Cargo.toml")]
    RegistryOverrideInvalid { path: PathBuf },

    #[error("required file is missing: {path}")]
    RequiredFileMissing { path: PathBuf },

    #[error("vendor/v8/LICENSE is missing; restore the MIT license before committing")]
    LicenseMissing,

    #[error("the expected build.rs snippet was not found; update the patch in xtask")]
    PatchNotFound,

    #[error("the expected build.rs snippet appears more than once; patch is ambiguous")]
    PatchAmbiguous,

    #[error("build.rs is not valid UTF-8: {path}")]
    NonUtf8 { path: PathBuf },

    #[error("unsafe relative path in vendor synchronization: {path}")]
    UnsafePath { path: String },

    #[error("vendor backup already exists at {path}; remove it manually")]
    BackupExists { path: PathBuf },

    #[error("could not move {from} to {to}: {source}")]
    MoveFailed {
        from: PathBuf,
        to: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("unsupported argument: {0}")]
    Usage(String),
}

impl SyncError {
    pub fn io(action: &'static str, path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
