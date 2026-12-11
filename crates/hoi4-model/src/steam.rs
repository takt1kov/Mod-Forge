use std::path::{Path, PathBuf};

pub const GAME_DIR_NAME: &str = "Hearts of Iron IV";

/// A valid HOI4 base-game folder contains both `common` and `map`.
pub fn is_base_game_dir(path: &Path) -> bool {
    path.is_dir() && path.join("common").is_dir() && path.join("map").is_dir()
}

pub fn find_base_game() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("HOI4_BASE_PATH") {
        let path = PathBuf::from(explicit);
        if is_base_game_dir(&path) {
            return Some(path);
        }
    }

    let mut steam_roots: Vec<PathBuf> = Vec::new();

    #[cfg(windows)]
    if let Some(path) = steam_root_from_registry() {
        steam_roots.push(path);
    }

    steam_roots.extend(default_steam_roots());

    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in steam_roots {
        if !root.is_dir() {
            continue;
        }
        libraries.push(root.clone());
        libraries.extend(read_library_folders(&root));
    }

    libraries
        .into_iter()
        .map(|library| library.join("steamapps").join("common").join(GAME_DIR_NAME))
        .find(|candidate| is_base_game_dir(candidate))
        .map(|path| dunce::canonicalize(&path).unwrap_or(path))
}

fn default_steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(program_files_x86) = std::env::var("ProgramFiles(x86)") {
        roots.push(PathBuf::from(program_files_x86).join("Steam"));
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        roots.push(PathBuf::from(program_files).join("Steam"));
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    roots.push(PathBuf::from(r"D:\Steam"));
    roots.push(PathBuf::from(r"E:\Steam"));
    roots
}

fn read_library_folders(steam_root: &Path) -> Vec<PathBuf> {
    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    match std::fs::read_to_string(vdf_path) {
        Ok(text) => parse_library_paths(&text),
        Err(_) => Vec::new(),
    }
}

/// Extracts absolute paths from `libraryfolders.vdf` (both the legacy and the
/// modern layout, where paths appear as quoted strings).
pub fn parse_library_paths(vdf: &str) -> Vec<PathBuf> {
    let mut results = Vec::new();
    let mut in_quote = false;
    let mut current = String::new();

    for ch in vdf.chars() {
        if ch == '"' {
            if in_quote {
                if looks_like_path(&current) {
                    results.push(PathBuf::from(current.replace("\\\\", "\\")));
                }
                current.clear();
                in_quote = false;
            } else {
                in_quote = true;
                current.clear();
            }
        } else if in_quote {
            current.push(ch);
        }
    }

    results
}

fn looks_like_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    (bytes.len() >= 3 && bytes[1] == b':') || value.starts_with('/')
}

#[cfg(windows)]
fn steam_root_from_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = current_user.open_subkey("Software\\Valve\\Steam") {
        if let Ok(path) = key.get_value::<String, _>("SteamPath") {
            let path = PathBuf::from(path);
            if path.is_dir() {
                return Some(path);
            }
        }
    }

    let local_machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(key) = local_machine.open_subkey("SOFTWARE\\WOW6432Node\\Valve\\Steam") {
        if let Ok(path) = key.get_value::<String, _>("InstallPath") {
            let path = PathBuf::from(path);
            if path.is_dir() {
                return Some(path);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_library_paths_from_modern_vdf() {
        let vdf = r#""libraryfolders"
{
    "0"
    {
        "path"        "C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path"        "D:\\Games\\SteamLibrary"
    }
}"#;
        let paths = parse_library_paths(vdf);
        assert!(paths
            .iter()
            .any(|p| p.display().to_string().contains("Games")));
        assert!(paths
            .iter()
            .all(|p| !p.display().to_string().contains("\"\"")));
    }

    #[test]
    fn extracts_library_paths_from_legacy_vdf() {
        let vdf = "\"LibraryFolders\"\n{\n\t\"TimeNextStatsReport\"\t\"0\"\n\t\"1\"\t\"E:\\\\SteamLibrary\"\n}";
        let paths = parse_library_paths(vdf);
        assert!(paths
            .iter()
            .any(|p| p.display().to_string().contains("SteamLibrary")));
    }
}
