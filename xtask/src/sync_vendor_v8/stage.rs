use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::args::Options;
use super::error::SyncError;
use super::inventory;
use super::lock;
use super::patch;
use super::registry;

#[derive(Debug)]
pub enum Outcome {
    Success,
    Drift(Vec<String>),
}

pub fn sync(options: &Options) -> Result<Outcome, SyncError> {
    sync_at(&repo_root()?, options)
}

pub fn check(options: &Options) -> Result<Outcome, SyncError> {
    check_at(&repo_root()?, options)
}

pub fn patch_only() -> Result<bool, SyncError> {
    let root = repo_root()?;
    patch_only_at(&root)
}

fn sync_at(root: &Path, options: &Options) -> Result<Outcome, SyncError> {
    let vendor = root.join("vendor").join("v8");
    let lock_version = lock::read_lock_version(&root.join("Cargo.lock"))?;
    let vendor_version = lock::read_manifest_version(&vendor.join("Cargo.toml"))?;
    check_version(&lock_version, &vendor_version, options.allow_version_change)?;

    let registry =
        registry::locate_registry_source(&lock_version, options.registry_src.as_deref())?;
    let tree = inventory::expected_tree(&registry, &vendor)?;
    validate_tree(&tree, &lock_version)?;

    let parent = vendor.parent().ok_or(SyncError::RepoRootMissing)?;
    let stage = parent.join(format!(".v8-stage-{}", std::process::id()));
    if stage.exists() {
        std::fs::remove_dir_all(&stage)
            .map_err(|error| SyncError::io("removing stale staging dir", &stage, error))?;
    }
    inventory::write_tree(&stage, &tree)?;
    swap_vendor(&vendor, &stage)?;
    Ok(Outcome::Success)
}

fn check_at(root: &Path, options: &Options) -> Result<Outcome, SyncError> {
    let vendor = root.join("vendor").join("v8");
    let lock_version = lock::read_lock_version(&root.join("Cargo.lock"))?;
    let vendor_version = lock::read_manifest_version(&vendor.join("Cargo.toml"))?;
    check_version(&lock_version, &vendor_version, options.allow_version_change)?;

    let registry =
        registry::locate_registry_source(&lock_version, options.registry_src.as_deref())?;
    let tree = inventory::expected_tree(&registry, &vendor)?;
    validate_tree(&tree, &lock_version)?;

    let actual = inventory::actual_owned_paths(&vendor)?;
    let mut drift = Vec::new();
    for (relative, expected) in &tree {
        let path = vendor.join(relative);
        match std::fs::read(&path) {
            Ok(bytes) if bytes == *expected => {}
            Ok(_) => drift.push(format!("changed  {relative}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                drift.push(format!("missing  {relative}"));
            }
            Err(error) => return Err(SyncError::io("reading", &path, error)),
        }
    }
    for relative in actual {
        if !tree.contains_key(&relative) {
            drift.push(format!("extra    {relative}"));
        }
    }

    if drift.is_empty() {
        Ok(Outcome::Success)
    } else {
        Ok(Outcome::Drift(drift))
    }
}

fn patch_only_at(root: &Path) -> Result<bool, SyncError> {
    let path = root.join("vendor").join("v8").join("build.rs");
    patch::patch_file(&path)
}

fn repo_root() -> Result<PathBuf, SyncError> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .map(Path::to_path_buf)
        .ok_or(SyncError::RepoRootMissing)
}

fn check_version(lock: &str, vendor: &str, allow_change: bool) -> Result<(), SyncError> {
    if lock == vendor || allow_change {
        return Ok(());
    }
    Err(SyncError::VersionMismatch {
        lock: lock.to_owned(),
        vendor: vendor.to_owned(),
    })
}

fn validate_tree(tree: &BTreeMap<String, Vec<u8>>, lock_version: &str) -> Result<(), SyncError> {
    let manifest = tree
        .get("Cargo.toml")
        .ok_or_else(|| SyncError::RequiredFileMissing {
            path: PathBuf::from("Cargo.toml"),
        })?;
    let manifest = std::str::from_utf8(manifest).map_err(|_| SyncError::NonUtf8 {
        path: PathBuf::from("Cargo.toml"),
    })?;
    let version = lock::parse_manifest_version(manifest).ok_or_else(|| {
        SyncError::ManifestVersionMissing {
            path: PathBuf::from("Cargo.toml"),
        }
    })?;
    if version != lock_version {
        return Err(SyncError::VersionMismatch {
            lock: lock_version.to_owned(),
            vendor: version,
        });
    }

    let build = tree
        .get("build.rs")
        .ok_or_else(|| SyncError::RequiredFileMissing {
            path: PathBuf::from("build.rs"),
        })?;
    if !patch::is_patched(build) {
        return Err(SyncError::PatchNotFound);
    }
    if !tree.contains_key("LICENSE") {
        return Err(SyncError::LicenseMissing);
    }
    Ok(())
}

fn swap_vendor(vendor: &Path, stage: &Path) -> Result<(), SyncError> {
    let parent = vendor.parent().ok_or(SyncError::RepoRootMissing)?;
    let backup = parent.join(format!("v8.xtask-bak-{}", std::process::id()));
    if backup.exists() {
        return Err(SyncError::BackupExists { path: backup });
    }

    std::fs::rename(vendor, &backup).map_err(|source| SyncError::MoveFailed {
        from: vendor.to_path_buf(),
        to: backup.clone(),
        source,
    })?;

    match std::fs::rename(stage, vendor) {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&backup);
            Ok(())
        }
        Err(source) => {
            let restore = std::fs::rename(&backup, vendor);
            if restore.is_err() {
                return Err(SyncError::MoveFailed {
                    from: backup,
                    to: vendor.to_path_buf(),
                    source,
                });
            }
            Err(SyncError::MoveFailed {
                from: stage.to_path_buf(),
                to: vendor.to_path_buf(),
                source,
            })
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::sync_vendor_v8::args::{Mode, Options};
    use crate::sync_vendor_v8::patch::{NEW_SNIPPET, OLD_SNIPPET};

    struct Fixture {
        temp: tempfile::TempDir,
        root: PathBuf,
        registry: PathBuf,
        options: Options,
    }

    fn fixture() -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let registry = root.join("registry").join("v8-150.4.0");
        let vendor = root.join("vendor").join("v8");

        for directory in ["src", "gen", "tests", "examples", "benches", "tools"] {
            std::fs::create_dir_all(registry.join(directory)).unwrap();
        }
        for (path, contents) in [
            (
                "Cargo.toml",
                "[package]\nname = \"v8\"\nversion = \"150.4.0\"\n",
            ),
            ("build.rs", &format!("before\n{OLD_SNIPPET}after\n") as &str),
            ("README.md", "upstream readme\n"),
            (".gn", "gn\n"),
            ("BUILD.gn", "build\n"),
            ("src/lib.rs", "pub fn api() {}\n"),
            ("gen/bindings.rs", "pub fn bindings() {}\n"),
            ("tests/test.rs", "#[test]\nfn it_works() {}\n"),
            ("examples/example.rs", "fn main() {}\n"),
            ("benches/bench.rs", "fn main() {}\n"),
            ("tools/tool.py", "print('tool')\n"),
        ] {
            let path = registry.join(path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, contents).unwrap();
        }

        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::write(
            vendor.join("Cargo.toml"),
            "[package]\nname = \"v8\"\nversion = \"150.4.0\"\n",
        )
        .unwrap();
        std::fs::write(
            vendor.join("build.rs"),
            format!("before\n{OLD_SNIPPET}after\n"),
        )
        .unwrap();
        std::fs::write(vendor.join("LICENSE"), "MIT\n").unwrap();
        std::fs::write(vendor.join("PATCHES.md"), "patches\n").unwrap();
        std::fs::write(
            root.join("Cargo.lock"),
            "[[package]]\nname = \"v8\"\nversion = \"150.4.0\"\n",
        )
        .unwrap();

        Fixture {
            temp,
            root,
            registry: registry.clone(),
            options: Options {
                mode: Mode::Sync,
                registry_src: Some(registry),
                allow_version_change: false,
            },
        }
    }

    impl Fixture {
        fn vendor(&self) -> PathBuf {
            self.root.join("vendor").join("v8")
        }
    }

    #[test]
    fn sync_copies_allowlist_and_preserves_files() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        std::fs::write(
            fixture.vendor().join("build.rs"),
            format!("before\n{OLD_SNIPPET}after\n"),
        )
        .unwrap();
        std::fs::create_dir_all(fixture.vendor().join("src")).unwrap();
        std::fs::write(fixture.vendor().join("src/stale.rs"), "stale\n").unwrap();

        sync_at(&fixture.root, &fixture.options).unwrap();

        let vendor = fixture.vendor();
        let build = std::fs::read_to_string(vendor.join("build.rs")).unwrap();
        assert!(build.contains(NEW_SNIPPET));
        assert_eq!(
            std::fs::read_to_string(vendor.join("src/lib.rs")).unwrap(),
            "pub fn api() {}\n"
        );
        assert!(!vendor.join("src/stale.rs").exists());
        assert_eq!(
            std::fs::read_to_string(vendor.join("LICENSE")).unwrap(),
            "MIT\n"
        );
        assert_eq!(
            std::fs::read_to_string(vendor.join("PATCHES.md")).unwrap(),
            "patches\n"
        );
    }

    #[test]
    fn check_is_clean_after_sync() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        sync_at(&fixture.root, &fixture.options).unwrap();
        assert!(matches!(
            check_at(&fixture.root, &fixture.options).unwrap(),
            Outcome::Success
        ));
    }

    #[test]
    fn check_detects_changed_file_without_writing() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        sync_at(&fixture.root, &fixture.options).unwrap();
        let path = fixture.vendor().join("src/lib.rs");
        std::fs::write(&path, "changed\n").unwrap();

        let outcome = check_at(&fixture.root, &fixture.options).unwrap();
        match outcome {
            Outcome::Drift(details) => {
                assert!(details
                    .iter()
                    .any(|detail| detail.contains("changed") && detail.contains("src/lib.rs")));
            }
            Outcome::Success => panic!("expected drift"),
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "changed\n");
    }

    #[test]
    fn check_detects_extra_file() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        sync_at(&fixture.root, &fixture.options).unwrap();
        std::fs::write(fixture.vendor().join("Cargo.toml.orig"), "extra\n").unwrap();
        let outcome = check_at(&fixture.root, &fixture.options).unwrap();
        match outcome {
            Outcome::Drift(details) => {
                assert!(details
                    .iter()
                    .any(|detail| detail.contains("extra") && detail.contains("Cargo.toml.orig")));
            }
            Outcome::Success => panic!("expected drift"),
        }
    }

    #[test]
    fn version_mismatch_requires_flag() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        std::fs::write(
            fixture.vendor().join("Cargo.toml"),
            "[package]\nname = \"v8\"\nversion = \"149.0.0\"\n",
        )
        .unwrap();
        let error = sync_at(&fixture.root, &fixture.options).unwrap_err();
        assert!(matches!(error, SyncError::VersionMismatch { .. }));
    }

    #[test]
    fn allow_version_change_uses_lock_version() {
        let fixture = fixture();
        let _keep = &fixture.temp;
        std::fs::write(
            fixture.vendor().join("Cargo.toml"),
            "[package]\nname = \"v8\"\nversion = \"149.0.0\"\n",
        )
        .unwrap();
        let options = Options {
            mode: Mode::Sync,
            registry_src: Some(fixture.registry.clone()),
            allow_version_change: true,
        };
        sync_at(&fixture.root, &options).unwrap();
        assert!(fixture.vendor().join("Cargo.toml").is_file());
    }
}
