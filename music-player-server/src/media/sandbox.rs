use crate::domain::track_id::normalize_rel_path;
use crate::error::AppError;
use std::path::{Path, PathBuf};

/// Resolves a normalized relative POSIX path under `canonical_root` and rejects:
/// - path traversal (`..`), absolute paths, backslashes, NUL bytes
/// - symlinks escaping `canonical_root`
/// - nested subdirectories when `allow_recursive == false`
pub fn resolve_under(
    canonical_root: &Path,
    rel_path: &str,
    allow_recursive: bool,
) -> Result<PathBuf, AppError> {
    let normalized = normalize_rel_path(rel_path)
        .ok_or_else(|| AppError::NotFound("invalid relative path".into()))?;

    if !allow_recursive && normalized.contains('/') {
        return Err(AppError::NotFound("nested path not allowed".into()));
    }

    let mut candidate = canonical_root.to_path_buf();
    for seg in normalized.split('/') {
        candidate.push(seg);
    }

    let resolved = std::fs::canonicalize(&candidate)
        .map_err(|_| AppError::NotFound("media file not found".into()))?;

    if !resolved.is_file() {
        return Err(AppError::NotFound("media path is not a file".into()));
    }

    if allow_recursive {
        if !resolved.starts_with(canonical_root) {
            return Err(AppError::NotFound("symlink escape rejected".into()));
        }
    } else if resolved.parent() != Some(canonical_root) {
        return Err(AppError::NotFound(
            "symlink or directory escape rejected".into(),
        ));
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn enforces_non_recursive_and_rejects_traversal() {
        let dir = tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let song = root.join("hello.mp3");
        std::fs::write(&song, b"data").unwrap();

        let sub = root.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let nested = sub.join("nested.mp3");
        std::fs::write(&nested, b"data").unwrap();

        assert_eq!(resolve_under(&root, "hello.mp3", false).unwrap(), song);
        assert!(resolve_under(&root, "sub/nested.mp3", false).is_err());
        assert_eq!(
            resolve_under(&root, "sub/nested.mp3", true).unwrap(),
            nested
        );
        assert!(resolve_under(&root, "../outside.mp3", true).is_err());
        assert!(resolve_under(&root, r"sub\nested.mp3", true).is_err());
    }
}
