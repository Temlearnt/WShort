use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::error::SyncError;
use super::patch;

pub const OWNED_FILES: &[&str] = &["Cargo.toml", "build.rs", "README.md", ".gn", "BUILD.gn"];

pub const OWNED_DIRS: &[&str] = &["src", "gen", "tests", "examples", "benches", "tools"];

pub const PRESERVED_FILES: &[&str] = &["LICENSE", "PATCHES.md"];

/// Build the complete expected vendor tree in memory.
///
/// Owned files come from the registry source. Preserved files come from the
/// current vendor directory. All text files are normalized to LF and `build.rs`
/// receives the WShort patch.
pub fn expected_tree(
    registry: &Path,
    vendor: &Path,
) -> Result<BTreeMap<String, Vec<u8>>, SyncError> {
    let mut tree = BTreeMap::new();

    for relative in OWNED_FILES {
        insert_registry_file(registry, relative, &mut tree)?;
    }
    for relative in OWNED_DIRS {
        let directory = registry.join(relative);
        if !directory.is_dir() {
            return Err(SyncError::RequiredFileMissing { path: directory });
        }
        walk_registry_dir(&directory, relative, &mut tree)?;
    }

    let license = vendor.join("LICENSE");
    if !license.is_file() {
        return Err(SyncError::LicenseMissing);
    }
    for relative in PRESERVED_FILES {
        let path = vendor.join(relative);
        if !path.is_file() {
            return Err(SyncError::RequiredFileMissing { path });
        }
        let bytes = std::fs::read(&path).map_err(|error| SyncError::io("reading", &path, error))?;
        tree.insert((*relative).to_owned(), bytes);
    }

    Ok(tree)
}

fn insert_registry_file(
    registry: &Path,
    relative: &str,
    tree: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), SyncError> {
    let path = registry.join(relative);
    if !path.is_file() {
        return Err(SyncError::RequiredFileMissing { path });
    }
    let bytes = std::fs::read(&path).map_err(|error| SyncError::io("reading", &path, error))?;
    let bytes = patch::normalize_bytes(&bytes);
    let bytes = if relative == "build.rs" {
        patch::apply_patch_bytes(&bytes, &path)?
    } else {
        bytes
    };
    tree.insert(relative.to_owned(), bytes);
    Ok(())
}

fn walk_registry_dir(
    directory: &Path,
    relative: &str,
    tree: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), SyncError> {
    let mut entries = std::fs::read_dir(directory)
        .map_err(|error| SyncError::io("reading", directory, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| SyncError::io("reading", directory, error))?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let child_relative = format!("{relative}/{name}");
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| SyncError::io("reading", &path, error))?;
        if kind.is_dir() {
            walk_registry_dir(&path, &child_relative, tree)?;
        } else if kind.is_file() || kind.is_symlink() {
            let bytes =
                std::fs::read(&path).map_err(|error| SyncError::io("reading", &path, error))?;
            tree.insert(child_relative, patch::normalize_bytes(&bytes));
        }
    }
    Ok(())
}

/// Return all files that belong to the owned vendor surface, including
/// unexpected top-level entries. Preserved files are intentionally excluded.
pub fn actual_owned_paths(vendor: &Path) -> Result<Vec<String>, SyncError> {
    let mut paths = Vec::new();

    for relative in OWNED_FILES {
        let path = vendor.join(relative);
        if path.is_file() || path.is_symlink() {
            paths.push((*relative).to_owned());
        }
    }
    for relative in OWNED_DIRS {
        let directory = vendor.join(relative);
        if directory.is_dir() {
            walk_actual_dir(&directory, relative, &mut paths)?;
        }
    }

    let entries =
        std::fs::read_dir(vendor).map_err(|error| SyncError::io("reading", vendor, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| SyncError::io("reading", vendor, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if OWNED_FILES.iter().any(|item| *item == name)
            || OWNED_DIRS.iter().any(|item| *item == name)
            || PRESERVED_FILES.iter().any(|item| *item == name)
        {
            continue;
        }
        let kind = entry
            .file_type()
            .map_err(|error| SyncError::io("reading", entry.path(), error))?;
        if kind.is_dir() || kind.is_file() || kind.is_symlink() {
            paths.push(name);
        }
    }

    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn walk_actual_dir(
    directory: &Path,
    relative: &str,
    paths: &mut Vec<String>,
) -> Result<(), SyncError> {
    let mut entries = std::fs::read_dir(directory)
        .map_err(|error| SyncError::io("reading", directory, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| SyncError::io("reading", directory, error))?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child_relative = format!("{relative}/{name}");
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| SyncError::io("reading", &path, error))?;
        if kind.is_dir() {
            walk_actual_dir(&path, &child_relative, paths)?;
        } else if kind.is_file() || kind.is_symlink() {
            paths.push(child_relative);
        }
    }
    Ok(())
}

/// Refuse paths that could escape the staging directory.
pub fn safe_relative_path(path: &str) -> bool {
    let mut components = Path::new(path).components();
    let Some(first) = components.next() else {
        return false;
    };
    if !matches!(first, std::path::Component::Normal(_)) {
        return false;
    }
    components.all(|component| matches!(component, std::path::Component::Normal(_)))
}

pub fn write_tree(root: &Path, tree: &BTreeMap<String, Vec<u8>>) -> Result<(), SyncError> {
    for (relative, bytes) in tree {
        if !safe_relative_path(relative) {
            return Err(SyncError::UnsafePath {
                path: relative.clone(),
            });
        }
        let path: PathBuf = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| SyncError::io("creating", parent, error))?;
        }
        std::fs::write(&path, bytes).map_err(|error| SyncError::io("writing", &path, error))?;
    }
    Ok(())
}
