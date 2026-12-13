//! State files, country colors and state categories via the base + mod overlay.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use pdx_core::{Block, Document, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Mod,
    Base,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Mod => "mod",
            Source::Base => "base",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Building {
    pub name: String,
    pub level: u32,
    pub province: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceAmount {
    pub name: String,
    pub amount: u32,
}

#[derive(Debug, Clone)]
pub struct State {
    pub id: u32,
    pub name: Option<String>,
    pub owner: Option<String>,
    pub controller: Option<String>,
    pub category: Option<String>,
    pub manpower: u64,
    pub buildings: Vec<Building>,
    pub victory_points: Vec<(u32, u32)>,
    pub resources: Vec<ResourceAmount>,
    pub cores: Vec<String>,
    pub provinces: Vec<u32>,
    pub file_path: Option<String>,
    pub file_source: Source,
    pub bbox: Option<[u32; 4]>,
}

impl State {
    fn new(id: u32, source: Source, file_path: String) -> Self {
        Self {
            id,
            name: None,
            owner: None,
            controller: None,
            category: None,
            manpower: 0,
            buildings: Vec::new(),
            victory_points: Vec::new(),
            resources: Vec::new(),
            cores: Vec::new(),
            provinces: Vec::new(),
            file_path: Some(file_path),
            file_source: source,
            bbox: None,
        }
    }
}

pub fn load_states(root: &Path, base: Option<&Path>) -> Vec<State> {
    let fallbacks = base.into_iter().collect::<Vec<_>>();
    load_states_with_fallbacks(root, &fallbacks)
}

pub fn load_states_with_fallbacks(root: &Path, fallbacks: &[&Path]) -> Vec<State> {
    let mut states: HashMap<u32, State> = HashMap::new();
    let mod_dir = root.join("history").join("states");
    for base in fallbacks.iter().rev() {
        let base_dir = base.join("history").join("states");
        for path in text_files(&base_dir) {
            let Some(relative) = relative_path(&path, base) else {
                continue;
            };
            load_file(&path, &relative, Source::Base, &mut states);
        }
    }
    for path in text_files(&mod_dir) {
        let Some(relative) = relative_path(&path, root) else {
            continue;
        };
        load_file(&path, &relative, Source::Mod, &mut states);
    }
    let mut result: Vec<State> = states.into_values().collect();
    result.sort_by_key(|state| state.id);
    result
}

fn load_file(path: &Path, relative: &str, source: Source, states: &mut HashMap<u32, State>) {
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Ok(document) = Document::parse(text) else {
        return;
    };
    for value in document.root.get_all("state") {
        let Some(block) = value.as_block() else {
            continue;
        };
        let Some(id) = block
            .get("id")
            .and_then(Value::as_scalar)
            .and_then(|text| text.parse::<u32>().ok())
        else {
            continue;
        };
        let mut state = State::new(id, source, relative.to_string());
        state.name = block
            .get("name")
            .and_then(Value::as_scalar)
            .map(str::to_string);
        state.manpower = block
            .get("manpower")
            .and_then(Value::as_scalar)
            .and_then(parse_u64)
            .unwrap_or(0);
        state.category = block
            .get("state_category")
            .and_then(Value::as_scalar)
            .map(str::to_string);
        if let Some(provinces) = block.get("provinces").and_then(Value::as_block) {
            state.provinces = provinces
                .scalars()
                .filter_map(|scalar| scalar.text.parse::<u32>().ok())
                .collect();
        }
        if let Some(resources) = block.get("resources").and_then(Value::as_block) {
            state.resources = read_resources(resources);
        }
        if let Some(history) = block.get("history").and_then(Value::as_block) {
            state.owner = history
                .get("owner")
                .and_then(Value::as_scalar)
                .map(str::to_string);
            state.controller = history
                .get("controller")
                .and_then(Value::as_scalar)
                .map(str::to_string);
            if let Some(buildings) = history.get("buildings").and_then(Value::as_block) {
                state.buildings = read_buildings(buildings);
            }
            if let Some(points) = history.get("victory_points").and_then(Value::as_block) {
                state.victory_points = read_victory_points(points);
            }
            state.cores = history
                .get_all("add_core_of")
                .filter_map(Value::as_scalar)
                .map(str::to_string)
                .collect();
        }
        states.insert(id, state);
    }
}

fn read_buildings(block: &Block) -> Vec<Building> {
    let mut buildings = Vec::new();
    for entry in &block.entries {
        let Some(key) = entry.key.as_ref() else {
            continue;
        };
        if entry.op.as_deref() != Some("=") {
            continue;
        }
        if let Some(level) = entry.value.as_scalar().and_then(parse_u64) {
            buildings.push(Building {
                name: key.text.clone(),
                level: level as u32,
                province: None,
            });
            continue;
        }
        let Ok(province) = key.text.parse::<u32>() else {
            continue;
        };
        let Some(inner) = entry.value.as_block() else {
            continue;
        };
        for nested in &inner.entries {
            let Some(name) = nested.key.as_ref() else {
                continue;
            };
            let Some(level) = nested.value.as_scalar().and_then(parse_u64) else {
                continue;
            };
            buildings.push(Building {
                name: name.text.clone(),
                level: level as u32,
                province: Some(province),
            });
        }
    }
    buildings
}

/// Vanilla victory points are bare pairs (`633 10`). `633 = 10` is accepted too.
fn read_victory_points(block: &Block) -> Vec<(u32, u32)> {
    let mut points = Vec::new();
    let mut pending: Option<u32> = None;
    for entry in &block.entries {
        if entry.op.as_deref() == Some("=") {
            pending = None;
            let Some(key) = entry.key.as_ref() else {
                continue;
            };
            let Ok(province) = key.text.parse::<u32>() else {
                continue;
            };
            let Some(amount) = entry.value.as_scalar().and_then(parse_u64) else {
                continue;
            };
            points.push((province, amount as u32));
            continue;
        }
        let Value::Scalar(scalar) = &entry.value else {
            pending = None;
            continue;
        };
        if entry.key.is_some() {
            pending = None;
            continue;
        }
        if let Some(province) = pending.take() {
            if let Some(amount) = parse_u64(&scalar.text) {
                points.push((province, amount as u32));
            }
        } else if let Ok(province) = scalar.text.parse::<u32>() {
            pending = Some(province);
        }
    }
    points
}

fn read_resources(block: &Block) -> Vec<ResourceAmount> {
    let mut resources = Vec::new();
    for entry in &block.entries {
        let Some(key) = entry.key.as_ref() else {
            continue;
        };
        if entry.op.as_deref() != Some("=") {
            continue;
        }
        let Some(amount) = entry.value.as_scalar().and_then(parse_u64) else {
            continue;
        };
        resources.push(ResourceAmount {
            name: key.text.clone(),
            amount: amount as u32,
        });
    }
    resources
}

fn parse_u64(text: &str) -> Option<u64> {
    text.parse::<u64>().ok().or_else(|| {
        text.parse::<f64>()
            .ok()
            .map(|value| value.max(0.0).round() as u64)
    })
}

pub fn load_country_colors(root: &Path, base: Option<&Path>) -> HashMap<String, [u8; 3]> {
    let fallbacks = base.into_iter().collect::<Vec<_>>();
    load_country_colors_with_fallbacks(root, &fallbacks)
}

pub fn load_country_colors_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
) -> HashMap<String, [u8; 3]> {
    let mut colors = HashMap::new();
    for base in fallbacks.iter().rev() {
        load_colors_dir(&base.join("common").join("countries"), &mut colors);
    }
    load_colors_dir(&root.join("common").join("countries"), &mut colors);

    // Country files are named after the country (Germany.txt); tags come from country_tags.
    let mut tags: HashMap<String, String> = HashMap::new();
    for base in fallbacks.iter().rev() {
        load_tags_dir(&base.join("common").join("country_tags"), &mut tags);
    }
    load_tags_dir(&root.join("common").join("country_tags"), &mut tags);
    for (tag, relative) in tags {
        let mod_file = root.join("common").join(&relative);
        let path = if mod_file.is_file() {
            Some(mod_file)
        } else {
            fallbacks.iter().find_map(|base| {
                let candidate = base.join("common").join(&relative);
                candidate.is_file().then_some(candidate)
            })
        };
        if let Some(rgb) = path.and_then(|path| read_color_file(&path)) {
            colors.insert(tag, rgb);
        }
    }
    colors
}

fn load_tags_dir(dir: &Path, tags: &mut HashMap<String, String>) {
    for path in text_files(dir) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let Ok(document) = Document::parse(text) else {
            continue;
        };
        for entry in &document.root.entries {
            let Some(key) = entry.key.as_ref() else {
                continue;
            };
            let Some(value) = entry.value.as_scalar() else {
                continue;
            };
            tags.insert(key.text.to_uppercase(), value.to_string());
        }
    }
}

fn load_colors_dir(dir: &Path, colors: &mut HashMap<String, [u8; 3]>) {
    for path in text_files(dir) {
        let Some(tag) = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_uppercase())
        else {
            continue;
        };
        if let Some(rgb) = read_color_file(&path) {
            colors.insert(tag, rgb);
        }
    }
}

fn read_color_file(path: &Path) -> Option<[u8; 3]> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let document = Document::parse(text).ok()?;
    let entries = &document.root.entries;
    for (index, entry) in entries.iter().enumerate() {
        let is_color = entry.op.as_deref() == Some("=")
            && entry
                .key
                .as_ref()
                .map(|key| key.text == "color")
                .unwrap_or(false);
        if !is_color {
            continue;
        }
        // `color = rgb { ... }` parses as a scalar followed by a sibling block.
        let trailing = entries.get(index + 1).and_then(|next| {
            if next.key.is_none() {
                next.value.as_block()
            } else {
                None
            }
        });
        if let Some(rgb) = parse_color(&entry.value, trailing) {
            return Some(rgb);
        }
    }
    None
}

fn parse_color(value: &Value, trailing: Option<&Block>) -> Option<[u8; 3]> {
    match value {
        Value::Block(block) => parse_color_block(block),
        Value::Scalar(scalar) => {
            let block = trailing?;
            if scalar.text.eq_ignore_ascii_case("rgb") {
                return numbers(block).map(rgb_from_255);
            }
            if scalar.text.eq_ignore_ascii_case("hsv") || scalar.text.eq_ignore_ascii_case("hsv360")
            {
                let values = numbers(block)?;
                return Some(hsv_to_rgb(values[0], values[1], values[2]));
            }
            None
        }
    }
}

fn parse_color_block(block: &Block) -> Option<[u8; 3]> {
    if let Some(entry) = block.entries.first() {
        let name = entry
            .key
            .as_ref()
            .map(|key| key.text.as_str())
            .or_else(|| entry.value.as_scalar());
        let payload = entry
            .value
            .as_block()
            .or_else(|| block.entries.get(1).and_then(|next| next.value.as_block()));
        if let Some(name) = name {
            if name.eq_ignore_ascii_case("rgb") {
                return payload.and_then(numbers).map(rgb_from_255);
            }
            if name.eq_ignore_ascii_case("hsv") || name.eq_ignore_ascii_case("hsv360") {
                let values = payload.and_then(numbers)?;
                return Some(hsv_to_rgb(values[0], values[1], values[2]));
            }
        }
    }
    numbers(block).map(rgb_from_255)
}

fn numbers(block: &Block) -> Option<[f64; 3]> {
    let mut values = [0.0; 3];
    let mut count = 0;
    for entry in &block.entries {
        let Some(text) = entry.value.as_scalar() else {
            continue;
        };
        if count == 3 {
            break;
        }
        values[count] = text.parse::<f64>().ok()?;
        count += 1;
    }
    if count == 3 {
        Some(values)
    } else {
        None
    }
}

fn rgb_from_255(values: [f64; 3]) -> [u8; 3] {
    [
        values[0].clamp(0.0, 255.0) as u8,
        values[1].clamp(0.0, 255.0) as u8,
        values[2].clamp(0.0, 255.0) as u8,
    ]
}

fn hsv_to_rgb(hue: f64, saturation: f64, value: f64) -> [u8; 3] {
    let h = if hue > 1.0 { hue % 360.0 } else { hue * 360.0 };
    let s = if saturation > 1.0 {
        (saturation / 100.0).min(1.0)
    } else {
        saturation
    };
    let v = if value > 1.0 {
        (value / 100.0).min(1.0)
    } else {
        value
    };
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h {
        _ if h < 60.0 => (c, x, 0.0),
        _ if h < 120.0 => (x, c, 0.0),
        _ if h < 180.0 => (0.0, c, x),
        _ if h < 240.0 => (0.0, x, c),
        _ if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    ]
}

pub fn load_categories(root: &Path, base: Option<&Path>) -> Vec<String> {
    let fallbacks = base.into_iter().collect::<Vec<_>>();
    load_categories_with_fallbacks(root, &fallbacks)
}

pub fn load_categories_with_fallbacks(root: &Path, fallbacks: &[&Path]) -> Vec<String> {
    let mut categories = BTreeSet::new();
    for base in fallbacks.iter().rev() {
        load_categories_dir(&base.join("common").join("state_category"), &mut categories);
    }
    load_categories_dir(&root.join("common").join("state_category"), &mut categories);
    if categories.is_empty() {
        for fallback in ["rural", "town", "city", "metropolis", "megalopolis"] {
            categories.insert(fallback.to_string());
        }
    }
    categories.into_iter().collect()
}

fn load_categories_dir(dir: &Path, categories: &mut BTreeSet<String>) {
    for path in text_files(dir) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let Ok(document) = Document::parse(text) else {
            continue;
        };
        for entry in &document.root.entries {
            let Some(key) = entry.key.as_ref() else {
                continue;
            };
            if key.text == "state_categories" {
                if let Some(inner) = entry.value.as_block() {
                    for child in &inner.entries {
                        if let Some(name) = child.key.as_ref() {
                            categories.insert(name.text.clone());
                        }
                    }
                }
                continue;
            }
            categories.insert(key.text.clone());
        }
    }
}

pub fn text_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_text_files(dir, &mut files);
    files.sort();
    files
}

fn collect_text_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_text_files(&path, files);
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

fn relative_path(path: &Path, root: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn reads_vanilla_state_details() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("modforge-states-{nanos}"));
        fs::create_dir_all(root.join("history/states")).unwrap();
        fs::write(
            root.join("history/states/1.txt"),
            r#"
state = {
    id = 1
    name = "STATE_1"
    manpower = 100
    resources = {
        steel = 12
        oil = 2
    }
    history = {
        owner = FRA
        buildings = {
            infrastructure = 4
            industrial_complex = 1
            10 = {
                naval_base = 2
                bunker = 1
            }
        }
        victory_points = {
            10 5
            11 1
        }
        add_core_of = FRA
        add_core_of = GER
    }
    provinces = { 10 11 }
}
"#,
        )
        .unwrap();

        let states = load_states(&root, None);
        assert_eq!(states.len(), 1);
        let state = &states[0];
        assert_eq!(
            state.buildings,
            vec![
                Building {
                    name: "infrastructure".into(),
                    level: 4,
                    province: None,
                },
                Building {
                    name: "industrial_complex".into(),
                    level: 1,
                    province: None,
                },
                Building {
                    name: "naval_base".into(),
                    level: 2,
                    province: Some(10),
                },
                Building {
                    name: "bunker".into(),
                    level: 1,
                    province: Some(10),
                },
            ]
        );
        assert_eq!(state.victory_points, vec![(10, 5), (11, 1)]);
        assert_eq!(state.resources[0].name, "steel");
        assert_eq!(state.resources[0].amount, 12);
        assert_eq!(state.cores, vec!["FRA".to_string(), "GER".to_string()]);
        assert_eq!(state.provinces, vec![10, 11]);
        fs::remove_dir_all(&root).ok();
    }
}
