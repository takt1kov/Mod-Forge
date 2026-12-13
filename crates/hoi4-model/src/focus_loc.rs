//! Localisation lookup for national focuses.
//!
//! Focus title/description live in `localisation/**/*.yml` under keys
//! `<focus_id>_title` and `<focus_id>_desc`. Files are scanned from the mod
//! first, then the base game; within each source, English entries win over
//! other languages, and mod entries always override base ones.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

const MAX_LOC_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LOC_FILES: usize = 2000;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusLoc {
    pub title: Option<String>,
    pub desc: Option<String>,
}

#[derive(Debug, Default)]
pub struct LocIndex {
    /// key -> (priority, value); lower priority wins.
    entries: HashMap<String, (u8, String)>,
}

impl LocIndex {
    pub fn build(root: &Path, base_game: Option<&Path>) -> LocIndex {
        let fallbacks = base_game.into_iter().collect::<Vec<_>>();
        Self::build_with_fallbacks(root, &fallbacks)
    }

    pub fn build_with_fallbacks(root: &Path, fallbacks: &[&Path]) -> LocIndex {
        let mut index = LocIndex::default();
        index.scan_tree(root.join("localisation"), 0);
        for (priority, base) in fallbacks.iter().rev().enumerate() {
            let rank = 2u8.saturating_add((priority as u8).saturating_mul(2));
            index.scan_tree(base.join("localisation"), rank);
        }
        index
    }

    /// Inserts entries from one localisation tree. `source_rank` is 0 for
    /// the mod and 2 for the base game; English files get a 1-point bonus
    /// over other languages inside the same source.
    fn scan_tree(&mut self, dir: PathBuf, source_rank: u8) {
        let mut files = Vec::new();
        collect_yml(&dir, &mut files);
        files.sort();
        for file in files.into_iter().take(MAX_LOC_FILES) {
            let Ok(meta) = fs::metadata(&file) else {
                continue;
            };
            if meta.len() > MAX_LOC_FILE_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(&file) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let (parsed, _) = pdx_core::yml::parse(&text);
            let is_english = file.to_string_lossy().to_lowercase().contains("english");
            let lang_rank = if is_english { 0 } else { 1 };
            let priority = source_rank + lang_rank;
            for entry in parsed.entries {
                match self.entries.get(&entry.key) {
                    Some((existing, _)) if *existing <= priority => {}
                    _ => {
                        self.entries.insert(entry.key, (priority, entry.value));
                    }
                }
            }
        }
    }

    pub fn focus(&self, focus_id: &str) -> FocusLoc {
        FocusLoc {
            title: self.get(&format!("{focus_id}_title")),
            desc: self.get(&format!("{focus_id}_desc")),
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        self.entries.get(key).map(|(_, value)| value.clone())
    }
}

fn collect_yml(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_yml(&path, out);
        } else if file_type.is_file() {
            let is_yml = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| {
                    let ext = ext.to_ascii_lowercase();
                    ext == "yml" || ext == "yaml"
                })
                .unwrap_or(false);
            if is_yml {
                out.push(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "modforge-focus-loc-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("localisation/english")).unwrap();
        fs::create_dir_all(root.join("localisation/russian")).unwrap();
        root
    }

    #[test]
    fn finds_title_and_desc_preferring_mod_and_english() {
        let root = temp_root("basic");
        fs::write(
            root.join("localisation/russian/l_russian.yml"),
            "l_russian:\n FOO_a_title:0 \"Русское название\"\n",
        )
        .unwrap();
        fs::write(
            root.join("localisation/english/l_english.yml"),
            "l_english:\n FOO_a_title:0 \"English title\"\n FOO_a_desc:0 \"Desc text\"\n",
        )
        .unwrap();

        let index = LocIndex::build(&root, None);
        let loc = index.focus("FOO_a");
        assert_eq!(loc.title.as_deref(), Some("English title"));
        assert_eq!(loc.desc.as_deref(), Some("Desc text"));
        let missing = index.focus("FOO_missing");
        assert!(missing.title.is_none() && missing.desc.is_none());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn mod_overrides_base_game() {
        let root = temp_root("mod");
        let base = temp_root("base");
        fs::write(
            base.join("localisation/english/l_english.yml"),
            "l_english:\n FOO_a_title:0 \"Base title\"\n",
        )
        .unwrap();
        fs::write(
            root.join("localisation/english/l_english.yml"),
            "l_english:\n FOO_a_title:0 \"Mod title\"\n",
        )
        .unwrap();

        let index = LocIndex::build(&root, Some(base.as_path()));
        assert_eq!(index.focus("FOO_a").title.as_deref(), Some("Mod title"));
        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn tolerates_missing_localisation_dir() {
        let root = temp_root("empty");
        fs::remove_dir_all(root.join("localisation")).ok();
        let index = LocIndex::build(&root, None);
        assert!(index.focus("ANY").title.is_none());
        fs::remove_dir_all(&root).ok();
    }
}
