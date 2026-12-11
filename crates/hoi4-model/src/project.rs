use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::descriptor::{self, DescriptorInfo};
use crate::steam;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub provinces_bmp: bool,
    pub definition_csv: bool,
    pub default_map: bool,
    pub state_files: usize,
    pub focus_files: Vec<String>,
    pub event_files: Vec<String>,
    pub localisation_files: usize,
    pub has_descriptor: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub root: String,
    pub name: String,
    pub descriptor: Option<DescriptorInfo>,
    pub base_game: Option<String>,
    pub inventory: Inventory,
    pub warnings: Vec<String>,
}

pub fn scan_project(root: &Path, base_game_override: Option<&Path>) -> Result<ProjectInfo, String> {
    if !root.is_dir() {
        return Err(format!("Folder not found: {}", root.display()));
    }

    let root = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut warnings = Vec::new();

    let descriptor_path = root.join("descriptor.mod");
    let has_descriptor = descriptor_path.is_file();
    let descriptor = if has_descriptor {
        match read_text(&descriptor_path) {
            Ok(text) => descriptor::parse_descriptor_text(&text),
            Err(err) => {
                warnings.push(format!("Could not read descriptor.mod: {err}"));
                None
            }
        }
    } else {
        warnings.push("descriptor.mod was not found at the mod root".into());
        None
    };

    let name = descriptor
        .as_ref()
        .and_then(|d| d.name.clone())
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "Unnamed mod".into());

    let base_game = resolve_base_game(base_game_override, &mut warnings);

    let map_dir = root.join("map");
    let provinces_bmp = map_dir.join("provinces.bmp").is_file();
    let definition_csv = map_dir.join("definition.csv").is_file();
    let default_map = map_dir.join("default.map").is_file();

    let mut focus_files = Vec::new();
    collect_files(
        &root,
        &root.join("common").join("national_focus"),
        "txt",
        &mut focus_files,
    );
    focus_files.sort();

    let mut event_files = Vec::new();
    collect_files(&root, &root.join("events"), "txt", &mut event_files);
    event_files.sort();

    let mut state_files_vec = Vec::new();
    collect_files(
        &root,
        &root.join("history").join("states"),
        "txt",
        &mut state_files_vec,
    );

    let mut localisation_vec = Vec::new();
    collect_files(
        &root,
        &root.join("localisation"),
        "yml",
        &mut localisation_vec,
    );

    let looks_like_mod = ["common", "history", "map", "events", "localisation"]
        .iter()
        .any(|dir| root.join(dir).is_dir());
    if !looks_like_mod {
        warnings.push(
            "This folder does not look like an HOI4 mod root (no common/, history/, map/ or events/)"
                .into(),
        );
    }
    if !provinces_bmp && !definition_csv {
        warnings.push("No map data found (map/provinces.bmp and map/definition.csv)".into());
    }
    if base_game.is_none() {
        warnings.push("Hearts of Iron IV base game was not found automatically".into());
    }

    let inventory = Inventory {
        provinces_bmp,
        definition_csv,
        default_map,
        state_files: state_files_vec.len(),
        focus_files,
        event_files,
        localisation_files: localisation_vec.len(),
        has_descriptor,
    };

    Ok(ProjectInfo {
        root: root.display().to_string(),
        name,
        descriptor,
        base_game: base_game.map(|path| path.display().to_string()),
        inventory,
        warnings,
    })
}

fn resolve_base_game(override_path: Option<&Path>, warnings: &mut Vec<String>) -> Option<PathBuf> {
    match override_path {
        Some(path) if steam::is_base_game_dir(path) => Some(path.to_path_buf()),
        Some(path) => {
            warnings.push(format!(
                "Configured base game folder is not a valid HOI4 install: {}",
                path.display()
            ));
            steam::find_base_game()
        }
        None => steam::find_base_game(),
    }
}

fn read_text(path: &Path) -> Result<String, std::io::Error> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .to_string())
}

fn collect_files(root: &Path, dir: &Path, extension: &str, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, extension, out);
        } else if extension_matches(&path, extension) {
            if let Ok(relative) = path.strip_prefix(root) {
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn extension_matches(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case(extension))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_mod_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("modforge-scan-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn scans_minimal_mod() {
        let dir = temp_mod_dir();
        fs::create_dir_all(dir.join("common/national_focus")).unwrap();
        fs::create_dir_all(dir.join("history/states")).unwrap();
        fs::create_dir_all(dir.join("events")).unwrap();
        fs::create_dir_all(dir.join("localisation/english")).unwrap();
        fs::create_dir_all(dir.join("map")).unwrap();
        fs::write(dir.join("descriptor.mod"), "name = \"Test Mod\"\n").unwrap();
        fs::write(dir.join("map/provinces.bmp"), [0u8]).unwrap();
        fs::write(dir.join("map/definition.csv"), "0;0;0;0;sea;x\n").unwrap();
        fs::write(
            dir.join("common/national_focus/tree.txt"),
            "focus_tree = { id = t }",
        )
        .unwrap();
        fs::write(dir.join("history/states/1.txt"), "state = { id = 1 }").unwrap();
        fs::write(dir.join("events/ev.txt"), "add_namespace = x").unwrap();
        fs::write(dir.join("localisation/english/l_english.yml"), "l_english:").unwrap();

        let info = scan_project(&dir, None).unwrap();
        assert_eq!(info.name, "Test Mod");
        assert!(info.inventory.provinces_bmp);
        assert!(info.inventory.definition_csv);
        assert_eq!(info.inventory.state_files, 1);
        assert_eq!(
            info.inventory.focus_files,
            vec!["common/national_focus/tree.txt"]
        );
        assert_eq!(info.inventory.event_files, vec!["events/ev.txt"]);
        assert_eq!(info.inventory.localisation_files, 1);
        assert!(info.inventory.has_descriptor);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_missing_folder() {
        let err = scan_project(Path::new("Z:\\definitely-missing-modforge"), None).unwrap_err();
        assert!(err.contains("not found"));
    }
}
