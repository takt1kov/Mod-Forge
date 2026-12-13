//! Reading and saving project files through a base-game + mod overlay.
//!
//! Reads prefer the mod copy and fall back to the base game (read only).
//! Saves are only ever written into the mod folder, after a timestamped backup
//! of the previous contents. BOM and line endings of the original file are
//! preserved so editing does not churn unrelated bytes.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

pub const BACKUP_DIR: &str = ".modforge";
const BACKUP_RETENTION: usize = 15;

/// Copies an existing project file into a timestamped backup set and prunes
/// older sets so the newest `BACKUP_RETENTION` copies remain available.
pub fn backup_project_file(root: &Path, relative: &str) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    let source = root.join(&clean);
    if !source.is_file() {
        return Ok(None);
    }

    let backup_root = root.join(BACKUP_DIR).join("backups");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let backup_path = backup_root.join(stamp.to_string()).join(&clean);
    if let Some(parent) = backup_path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("Cannot create backup folder: {err}"))?;
    }
    fs::copy(&source, &backup_path).map_err(|err| format!("Cannot create backup: {err}"))?;
    prune_backups(&backup_root)?;
    Ok(Some(backup_path.display().to_string()))
}

fn prune_backups(backup_root: &Path) -> Result<(), String> {
    let entries = match fs::read_dir(backup_root) {
        Ok(entries) => entries,
        Err(err) => return Err(format!("Cannot list backups: {err}")),
    };
    let mut sets = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            entry.file_type().ok().filter(|kind| kind.is_dir()).map(|_| {
                let modified = entry.metadata().and_then(|metadata| metadata.modified()).ok();
                (entry.path(), modified)
            })
        })
        .collect::<Vec<_>>();
    sets.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
    let excess = sets.len().saturating_sub(BACKUP_RETENTION);
    for (path, _) in sets.into_iter().take(excess) {
        fs::remove_dir_all(path).map_err(|err| format!("Cannot remove old backup: {err}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileSource {
    Mod,
    Base,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub source: FileSource,
    pub content: String,
    pub had_bom: bool,
    pub eol: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    pub backup: Option<String>,
}

/// Rejects absolute paths and `..` components.
pub fn sanitize_relative(relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if path.is_absolute() {
        return Err("Path must be relative to the project".into());
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => return Err("Path traversal is not allowed".into()),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Empty file path".into());
    }
    Ok(clean)
}

pub fn read_project_file(
    root: &Path,
    base_game: Option<&Path>,
    relative: &str,
) -> Result<FileContent, String> {
    let fallbacks = base_game.into_iter().collect::<Vec<_>>();
    read_project_file_with_fallbacks(root, &fallbacks, relative)
}

/// Reads from the selected mod first, then from each fallback root in priority order.
/// Files found outside the selected mod are marked read-only; saves still target `root`.
pub fn read_project_file_with_fallbacks(
    root: &Path,
    fallback_roots: &[&Path],
    relative: &str,
) -> Result<FileContent, String> {
    let clean = sanitize_relative(relative)?;
    let normalized = clean
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");

    let mod_path = root.join(&clean);
    if mod_path.is_file() {
        return read_file(mod_path, normalized, FileSource::Mod);
    }
    for base in fallback_roots {
        let base_path = base.join(&clean);
        if base_path.is_file() {
            return read_file(base_path, normalized, FileSource::Base);
        }
    }
    Err(format!(
        "File not found in the mod or its dependency/base folders: {normalized}"
    ))
}

fn read_file(path: PathBuf, normalized: String, source: FileSource) -> Result<FileContent, String> {
    let bytes = fs::read(&path).map_err(|err| format!("Cannot read {}: {err}", path.display()))?;
    let had_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if had_bom { &bytes[3..] } else { &bytes[..] };
    let text = String::from_utf8_lossy(body);
    let eol = if text.contains("\r\n") { "crlf" } else { "lf" };
    let content = text.replace("\r\n", "\n");
    Ok(FileContent {
        path: normalized,
        source,
        content,
        had_bom,
        eol: eol.into(),
        read_only: source == FileSource::Base,
    })
}

pub fn save_project_file(
    root: &Path,
    relative: &str,
    content: &str,
    had_bom: bool,
    eol: &str,
) -> Result<SaveOutcome, String> {
    let clean = sanitize_relative(relative)?;
    let destination = root.join(&clean);

    let backup = backup_project_file(root, relative)?;

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create folder {}: {err}", parent.display()))?;
    }

    let text = if eol == "crlf" {
        content.replace('\n', "\r\n")
    } else {
        content.to_string()
    };
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if had_bom {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(text.as_bytes());
    fs::write(&destination, bytes)
        .map_err(|err| format!("Cannot write {}: {err}", destination.display()))?;

    Ok(SaveOutcome { backup })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let mut path = std::env::temp_dir();
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            path.push(format!("modforge-{label}-{}-{stamp}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_mod_before_base() {
        let dir = TempDir::new("overlay");
        let base = dir.path().join("base");
        let root = dir.path().join("mod");
        fs::create_dir_all(base.join("common")).unwrap();
        fs::create_dir_all(root.join("common")).unwrap();
        fs::write(base.join("common/a.txt"), "from base").unwrap();
        fs::write(root.join("common/a.txt"), "from mod").unwrap();

        let read = read_project_file(&root, Some(&base), "common/a.txt").unwrap();
        assert_eq!(read.content, "from mod");
        assert_eq!(read.source, FileSource::Mod);
        assert!(!read.read_only);
    }

    #[test]
    fn falls_back_to_base_read_only() {
        let dir = TempDir::new("fallback");
        let base = dir.path().join("base");
        let root = dir.path().join("mod");
        fs::create_dir_all(base.join("events")).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(base.join("events/x.txt"), "base event").unwrap();

        let read = read_project_file(&root, Some(&base), "events/x.txt").unwrap();
        assert_eq!(read.content, "base event");
        assert_eq!(read.source, FileSource::Base);
        assert!(read.read_only);
    }

    #[test]
    fn normalizes_crlf_and_keeps_bom_flag() {
        let dir = TempDir::new("bom");
        let root = dir.path().join("mod");
        fs::create_dir_all(&root).unwrap();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(b"a = 1\r\nb = 2\r\n");
        fs::write(root.join("test.txt"), bytes).unwrap();

        let read = read_project_file(&root, None, "test.txt").unwrap();
        assert!(read.had_bom);
        assert_eq!(read.eol, "crlf");
        assert_eq!(read.content, "a = 1\nb = 2\n");
    }

    #[test]
    fn saves_with_backup_bom_and_crlf() {
        let dir = TempDir::new("save");
        let root = dir.path().join("mod");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("test.txt"), b"old").unwrap();

        let outcome = save_project_file(&root, "test.txt", "new\nline\n", true, "crlf").unwrap();
        let backup = outcome.backup.expect("backup path");
        assert!(Path::new(&backup).is_file());
        assert_eq!(fs::read(&backup).unwrap(), b"old");

        let saved = fs::read(root.join("test.txt")).unwrap();
        assert_eq!(&saved[..3], &[0xEF, 0xBB, 0xBF]);
        assert_eq!(&saved[3..], b"new\r\nline\r\n");
    }

    #[test]
    fn creates_new_file_without_backup() {
        let dir = TempDir::new("newfile");
        let root = dir.path().join("mod");
        fs::create_dir_all(&root).unwrap();

        let outcome = save_project_file(&root, "common/new.txt", "x = 1", false, "lf").unwrap();
        assert!(outcome.backup.is_none());
        assert_eq!(fs::read(root.join("common/new.txt")).unwrap(), b"x = 1");
    }

    #[test]
    fn rejects_traversal() {
        let dir = TempDir::new("traversal");
        let root = dir.path().join("mod");
        fs::create_dir_all(&root).unwrap();
        assert!(read_project_file(&root, None, "../outside.txt").is_err());
        assert!(save_project_file(&root, "../outside.txt", "x", false, "lf").is_err());
        assert!(sanitize_relative("C:/absolute.txt").is_err());
    }
}
