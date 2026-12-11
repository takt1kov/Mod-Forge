//! Listing of editable text files inside a mod folder.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

const MAX_FILES: usize = 5000;
const TEXT_EXTENSIONS: &[&str] = &["txt", "yml", "yaml", "csv", "gfx", "gui", "mod"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
}

pub fn list_files(root: &Path) -> Result<Vec<FileEntry>, String> {
    if !root.is_dir() {
        return Err(format!("Project folder not found: {}", root.display()));
    }
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<FileEntry>) -> Result<(), String> {
    if files.len() >= MAX_FILES {
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|err| format!("Cannot read {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("Cannot read entry: {err}"))?;
        let file_type = entry
            .file_type()
            .map_err(|err| format!("Cannot inspect {}: {err}", entry.path().display()))?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            walk(root, &path, files)?;
        } else if is_text_file(&path) {
            let relative = path
                .strip_prefix(root)
                .map(relative_path)
                .unwrap_or_else(|_| name.to_string());
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.push(FileEntry {
                path: relative,
                size,
            });
        }
        if files.len() >= MAX_FILES {
            return Ok(());
        }
    }
    Ok(())
}

fn relative_path(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn is_text_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| TEXT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_editable_relative(path: &str) -> bool {
    is_text_file(&PathBuf::from(path))
}
