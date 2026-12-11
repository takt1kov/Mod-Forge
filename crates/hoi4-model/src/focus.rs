//! Parsing of HOI4 national focus trees.
//!
//! A focus tree file contains a single `focus_tree = { ... }` block with a
//! `country = { ... }` header and zero or more `focus = { ... }` entries.
//! Each focus has position (x, y), cost, prerequisites, and a completion
//! reward block.

use std::path::{Path, PathBuf};

use pdx_core::{Block, Document, Value};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusCountry {
    pub factor: Option<f64>,
    pub modifier: Option<FocusModifier>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusModifier {
    pub add: Option<i32>,
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub id: String,
    pub icon: Option<String>,
    pub x: i32,
    pub y: i32,
    pub cost: i32,
    pub prerequisite: Vec<String>,
    pub mutually_exclusive: Vec<String>,
    pub ai_will_do: Option<f64>,
    pub completion_reward: Option<FocusReward>,
}

impl Focus {
    fn new(id: String, source: &Block) -> Self {
        Self {
            id,
            icon: source
                .get("icon")
                .and_then(Value::as_scalar)
                .map(str::to_string),
            x: source
                .get("x")
                .and_then(Value::as_scalar)
                .and_then(parse_i32)
                .unwrap_or(0),
            y: source
                .get("y")
                .and_then(Value::as_scalar)
                .and_then(parse_i32)
                .unwrap_or(0),
            cost: source
                .get("cost")
                .and_then(Value::as_scalar)
                .and_then(parse_i32)
                .unwrap_or(10),
            prerequisite: read_string_list(source, "prerequisite"),
            mutually_exclusive: read_string_list(source, "mutually_exclusive"),
            ai_will_do: source
                .get("ai_will_do")
                .and_then(Value::as_block)
                .and_then(|b| b.get("factor"))
                .and_then(Value::as_scalar)
                .and_then(|s| s.parse::<f64>().ok()),
            completion_reward: source
                .get("completion_reward")
                .and_then(Value::as_block)
                .map(|b| FocusReward {
                    raw: block_to_entries(b),
                }),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusReward {
    pub raw: Vec<RawEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RawEntry {
    pub key: Option<String>,
    pub op: Option<String>,
    pub value: RawValue,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum RawValue {
    Scalar(String),
    Block(Vec<RawEntry>),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusTree {
    pub country: Option<FocusCountry>,
    pub focuses: Vec<Focus>,
    pub file_path: String,
}

fn read_string_list(source: &Block, key: &str) -> Vec<String> {
    let mut result = Vec::new();
    for value in source.get_all(key) {
        match value {
            Value::Block(block) => {
                for entry in &block.entries {
                    if let Some(scalar) = entry.value.as_scalar() {
                        result.push(scalar.to_string());
                    }
                }
            }
            Value::Scalar(scalar) => result.push(scalar.text.clone()),
        }
    }
    result
}

fn block_to_entries(block: &Block) -> Vec<RawEntry> {
    block
        .entries
        .iter()
        .map(|e| RawEntry {
            key: e.key.as_ref().map(|s| s.text.clone()),
            op: e.op.clone(),
            value: match &e.value {
                Value::Scalar(s) => RawValue::Scalar(s.text.clone()),
                Value::Block(b) => RawValue::Block(block_to_entries(b)),
            },
        })
        .collect()
}

fn parse_i32(text: &str) -> Option<i32> {
    text.parse::<i32>().ok()
}

/// Find all focus tree files under common/national_focus/
pub fn find_focus_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let focus_dir = root.join("common").join("national_focus");
    collect_focus_files(&focus_dir, &mut files);
    files.sort();
    files
}

fn collect_focus_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_focus_files(&path, files);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("txt"))
            .unwrap_or(false)
        {
            files.push(path);
        }
    }
}

/// Extract unique country tags from focus tree files (from country = { tag = "XXX" } or filename)
pub fn list_focus_tags(root: &Path) -> Vec<String> {
    let mut tags = std::collections::BTreeSet::new();
    let focus_dir = root.join("common").join("national_focus");

    collect_focus_tags(&focus_dir, root, &mut tags);
    tags.into_iter().collect()
}

fn collect_focus_tags(dir: &Path, root: &Path, tags: &mut std::collections::BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_focus_tags(&path, root, tags);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("txt"))
            .unwrap_or(false)
        {
            // Try to extract tag from filename (e.g., GER.txt -> GER).
            // Only all-caps stems count, so "tree.txt" or "ger.txt"
            // do not produce bogus tags like TREE.
            if let Some(filename) = path.file_stem().and_then(|s| s.to_str()) {
                let tag = filename.to_uppercase();
                if filename
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    && (2..=5).contains(&tag.len())
                {
                    tags.insert(tag);
                }
            }

            // Also try to parse country tag from file content
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(text) = String::from_utf8(bytes) {
                    if let Some(doc) = Document::parse(&text).ok() {
                        if let Some(tree) = doc.root.get("focus_tree").and_then(|v| v.as_block()) {
                            if let Some(country) = tree.get("country").and_then(|v| v.as_block()) {
                                let tag_val =
                                    country.get("tag").and_then(|v| v.as_scalar()).or_else(|| {
                                        country
                                            .get("modifier")
                                            .and_then(|v| v.as_block())
                                            .and_then(|b| b.get("tag"))
                                            .and_then(|v| v.as_scalar())
                                    });
                                if let Some(tag_val) = tag_val {
                                    let tag = tag_val.to_string().to_uppercase();
                                    if !tag.is_empty() && tag.len() <= 5 {
                                        tags.insert(tag);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Parse a single focus tree file and return a FocusTree
pub fn parse_focus_tree(root: &Path, path: &Path) -> Result<FocusTree, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read file: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let document = Document::parse(text).map_err(|e| format!("Parse error: {e}"))?;

    let tree_block = document
        .root
        .get("focus_tree")
        .and_then(|v| v.as_block())
        .ok_or_else(|| "No focus_tree block found")?;

    let country = tree_block
        .get("country")
        .and_then(|v| v.as_block())
        .map(parse_focus_country);

    let mut focuses = Vec::new();
    for value in tree_block.get_all("focus") {
        if let Some(block) = value.as_block() {
            let id = block
                .get("id")
                .and_then(|v| v.as_scalar())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("unknown_{}", focuses.len()));
            focuses.push(Focus::new(id, block));
        }
    }

    focuses.sort_by_key(|f| (f.y, f.x));

    let file_path = path
        .strip_prefix(root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    Ok(FocusTree {
        country,
        focuses,
        file_path,
    })
}

fn parse_focus_country(block: &Block) -> FocusCountry {
    let mut modifier = None;
    if let Some(mod_block) = block.get("modifier").and_then(Value::as_block) {
        modifier = Some(FocusModifier {
            add: mod_block
                .get("add")
                .and_then(Value::as_scalar)
                .and_then(|s| s.parse::<i32>().ok()),
            tag: mod_block
                .get("tag")
                .and_then(Value::as_scalar)
                .map(str::to_string),
        });
    }
    FocusCountry {
        factor: block
            .get("factor")
            .and_then(Value::as_scalar)
            .and_then(|s| s.parse::<f64>().ok()),
        modifier,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_focus_tree() {
        let text = r#"
focus_tree = {
    id = test_tree
    country = {
        factor = 0
        modifier = {
            add = 10
            tag = TAG
        }
    }
    focus = {
        id = focus_a
        icon = GFX_focus_a
        x = 0
        y = 0
        cost = 10
        prerequisite = { focus = focus_b }
        completion_reward = {
            add_political_power = 25
        }
    }
    focus = {
        id = focus_c
        x = 1
        y = 0
        cost = 10
        prerequisite = { focus = focus_a }
        mutually_exclusive = { focus = focus_d }
    }
}
"#;
        let doc = Document::parse(text).unwrap();
        let tree = doc.root.get("focus_tree").unwrap().as_block().unwrap();
        let country = tree.get("country").and_then(Value::as_block);
        assert!(country.is_some());
        let focuses: Vec<&Block> = tree.get_all("focus").filter_map(|v| v.as_block()).collect();
        assert_eq!(focuses.len(), 2);
    }

    #[test]
    fn parses_byzantine_focus_tree() {
        let text = r#"focus_tree = {
	id = byz_focus_tree
	country = { factor = 0 modifier = { add = 10 original_tag = BYZ } }
	default = no
	continuous_focus_position = { x = 50 y = 3000 }
	focus = {
		id = BYZ_f196
		icon = GFX_pax_goal_new_BYZ_f196
		x = 56
		y = 0
		cost = 2
		search_filters = { FOCUS_FILTER_POLITICAL }
		completion_reward = { add_political_power = 25 hidden_effect = { set_country_flag = byz_ai_pol } }
		ai_will_do = { factor = 100 modifier = { factor = 0 has_country_flag = byz_prs_wait } modifier = { factor = 0.05 has_country_flag = byz_ai_pol has_country_flag = byz_first_election_done } }
	}
	focus = {
		id = BYZ_f175
		icon = GFX_pax_goal_crowd
		x = 54
		y = 1
		cost = 2
		prerequisite = { focus = BYZ_f196 }
		search_filters = { FOCUS_FILTER_POLITICAL }
		completion_reward = { add_political_power = 15 custom_effect_tooltip = BYZ_SUPX_nat2 hidden_effect = { add_to_variable = { byz_pop_nat = 2 } byz_normalize = yes } country_event = { id = pax_byz.1 days = 1 } hidden_effect = { set_country_flag = byz_ai_pol } }
		ai_will_do = { factor = 100 modifier = { factor = 0 has_country_flag = byz_prs_wait } modifier = { factor = 0.05 has_country_flag = byz_ai_pol has_country_flag = byz_first_election_done } }
	}
}
"#;
        let doc = Document::parse(text).unwrap();
        let tree = doc.root.get("focus_tree").unwrap().as_block().unwrap();
        let focuses: Vec<&Block> = tree.get_all("focus").filter_map(|v| v.as_block()).collect();
        assert_eq!(
            focuses.len(),
            2,
            "Expected 2 focuses but got {}",
            focuses.len()
        );
    }
}
