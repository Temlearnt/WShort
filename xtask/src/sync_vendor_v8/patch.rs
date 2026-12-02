use std::path::Path;

use super::error::SyncError;

pub(crate) const OLD_SNIPPET: &str = r#"              if retries > 4 {
                panic!("Failed to create symlink");
              }
"#;

pub(crate) const NEW_SNIPPET: &str = r#"              if retries > 4 {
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
"#;

/// Normalize CRLF and lone CR to LF. Vendor files must be byte-stable across
/// Windows and Unix checkouts.
pub fn normalize_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                if bytes.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
                output.push(b'\n');
            }
            byte => output.push(byte),
        }
        index += 1;
    }
    output
}

pub fn apply_patch_bytes(bytes: &[u8], path: &Path) -> Result<Vec<u8>, SyncError> {
    let normalized = normalize_bytes(bytes);
    let text = std::str::from_utf8(&normalized).map_err(|_| SyncError::NonUtf8 {
        path: path.to_path_buf(),
    })?;

    let old_count = text.matches(OLD_SNIPPET).count();
    if old_count == 1 {
        return Ok(text.replacen(OLD_SNIPPET, NEW_SNIPPET, 1).into_bytes());
    }
    if old_count > 1 {
        return Err(SyncError::PatchAmbiguous);
    }
    if text.contains(NEW_SNIPPET) {
        return Ok(normalized);
    }
    Err(SyncError::PatchNotFound)
}

pub fn is_patched(bytes: &[u8]) -> bool {
    let normalized = normalize_bytes(bytes);
    let Ok(text) = std::str::from_utf8(&normalized) else {
        return false;
    };
    text.contains(NEW_SNIPPET) && !text.contains(OLD_SNIPPET)
}

pub fn patch_file(path: &Path) -> Result<bool, SyncError> {
    let bytes = std::fs::read(path).map_err(|error| SyncError::io("reading", path, error))?;
    let patched = apply_patch_bytes(&bytes, path)?;
    if patched == bytes {
        return Ok(false);
    }
    std::fs::write(path, patched).map_err(|error| SyncError::io("writing", path, error))?;
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn patch_applies_exactly_once() {
        let input = format!("before\n{OLD_SNIPPET}after\n");
        let output = apply_patch_bytes(input.as_bytes(), Path::new("build.rs")).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains(NEW_SNIPPET));
        assert!(!text.contains(OLD_SNIPPET));
    }

    #[test]
    fn patch_is_idempotent() {
        let input = format!("before\n{OLD_SNIPPET}after\n");
        let once = apply_patch_bytes(input.as_bytes(), Path::new("build.rs")).unwrap();
        let twice = apply_patch_bytes(&once, Path::new("build.rs")).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn patch_rejects_unexpected_input() {
        let error = apply_patch_bytes(b"fn main() {}\n", Path::new("build.rs")).unwrap_err();
        assert!(matches!(error, SyncError::PatchNotFound));
    }

    #[test]
    fn patch_rejects_ambiguous_input() {
        let input = format!("{OLD_SNIPPET}{OLD_SNIPPET}");
        let error = apply_patch_bytes(input.as_bytes(), Path::new("build.rs")).unwrap_err();
        assert!(matches!(error, SyncError::PatchAmbiguous));
    }

    #[test]
    fn normalizes_crlf_and_lone_cr() {
        assert_eq!(normalize_bytes(b"a\r\nb\rc\n"), b"a\nb\nc\n");
    }

    #[test]
    fn patch_accepts_crlf_input() {
        let input = format!("before\r\n{}after\r\n", OLD_SNIPPET.replace('\n', "\r\n"));
        let output = apply_patch_bytes(input.as_bytes(), Path::new("build.rs")).unwrap();
        assert!(is_patched(&output));
    }
}
