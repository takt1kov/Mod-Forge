//! Shared writer that keeps the previous file under `.modforge/backups`.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use hoi4_model::project_file::{sanitize_relative, BACKUP_DIR};

pub fn write_with_backup(
    root: &Path,
    relative: &str,
    bytes: &[u8],
) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    let destination = root.join(&clean);

    let backup = if destination.is_file() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        let backup_path = root
            .join(BACKUP_DIR)
            .join("backups")
            .join(stamp.to_string())
            .join(&clean);
        if let Some(parent) = backup_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Cannot create backup folder: {err}"))?;
        }
        fs::copy(&destination, &backup_path)
            .map_err(|err| format!("Cannot backup {}: {err}", destination.display()))?;
        Some(backup_path.display().to_string())
    } else {
        None
    };

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create {}: {err}", parent.display()))?;
    }
    fs::write(&destination, bytes)
        .map_err(|err| format!("Cannot write {}: {err}", destination.display()))?;
    Ok(backup)
}
