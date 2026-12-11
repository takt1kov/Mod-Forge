//! `map/definition.csv` parsing.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct ProvinceDef {
    pub terrain: String,
    pub kind: String,
    pub continent: String,
}

#[derive(Debug, Clone, Default)]
pub struct Definition {
    pub provinces: HashMap<u32, ProvinceDef>,
    pub color_to_id: HashMap<u32, u32>,
    pub max_id: u32,
}

pub fn load(path: &Path) -> Result<Definition, String> {
    let bytes = fs::read(path).map_err(|err| format!("Cannot read {}: {err}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut definition = Definition::default();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(';').collect();
        if fields.len() < 4 {
            continue;
        }
        let (Ok(id), Ok(red), Ok(green), Ok(blue)) = (
            fields[0].trim().parse::<u32>(),
            fields[1].trim().parse::<u8>(),
            fields[2].trim().parse::<u8>(),
            fields[3].trim().parse::<u8>(),
        ) else {
            continue;
        };
        let kind = fields.get(4).map(|value| value.trim()).unwrap_or("");
        let terrain = fields.get(5).map(|value| value.trim()).unwrap_or("");
        let continent = fields.get(6).map(|value| value.trim()).unwrap_or("");
        let key = ((red as u32) << 16) | ((green as u32) << 8) | blue as u32;
        definition.color_to_id.insert(key, id);
        definition.max_id = definition.max_id.max(id);
        definition.provinces.insert(
            id,
            ProvinceDef {
                terrain: terrain.to_string(),
                kind: kind.to_string(),
                continent: continent.to_string(),
            },
        );
    }

    if definition.provinces.is_empty() {
        return Err(format!("No provinces found in {}", path.display()));
    }
    Ok(definition)
}
