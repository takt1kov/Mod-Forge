//! Shared writer that keeps the previous file under `.modforge/backups`.

use std::path::Path;

use hoi4_model::project_file::{backup_project_file, sanitize_relative};

pub fn write_with_backup(
    root: &Path,
    relative: &str,
    bytes: &[u8],
) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    let destination = root.join(&clean);

    let backup = backup_project_file(root, relative)?;

    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create {}: {err}", parent.display()))?;
    }
    std::fs::write(&destination, bytes)
        .map_err(|err| format!("Cannot write {}: {err}", destination.display()))?;
    Ok(backup)
}
