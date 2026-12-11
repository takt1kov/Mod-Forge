//! Graphics asset library: portable assets folder, file browsing, thumbnails
//! and conversions into HOI4 formats (flags, focus icons, event pictures, portraits).

pub mod assets;
pub mod export;
pub mod flags;
pub mod write;

use std::path::{Path, PathBuf};

/// Portable builds keep `assets` next to the executable. Inside a cargo build
/// tree (target/debug|release) fall back to the workspace `assets` folder so
/// development sees the repository library.
pub fn resolve_root(exe_dir: &Path) -> PathBuf {
    let portable = exe_dir.join("assets");
    if portable.is_dir() {
        return portable;
    }
    let in_target = exe_dir
        .components()
        .any(|component| component.as_os_str() == "target");
    if in_target {
        let mut current = Some(exe_dir);
        for _ in 0..6 {
            let Some(dir) = current else { break };
            let candidate = dir.join("assets");
            if candidate.is_dir() && dir.join("Cargo.toml").is_file() {
                return candidate;
            }
            current = dir.parent();
        }
    }
    portable
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "modforge-gfx-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn prefers_portable_assets_next_to_exe() {
        let dir = temp_dir("portable");
        fs::create_dir_all(dir.join("assets")).unwrap();
        assert_eq!(resolve_root(&dir), dir.join("assets"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn falls_back_to_workspace_assets_in_dev() {
        let dir = temp_dir("workspace");
        let exe_dir = dir.join("apps/desktop/src-tauri/target/debug");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[workspace]\n").unwrap();
        assert_eq!(resolve_root(&exe_dir), dir.join("assets"));
        fs::remove_dir_all(&dir).ok();
    }
}
