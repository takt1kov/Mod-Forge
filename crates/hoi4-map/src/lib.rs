//! Map session: provinces.bmp + definition.csv + states, rendered on demand.

pub mod definition;
pub mod edit;
pub mod render;
pub mod states;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::definition::Definition;
use crate::render::{BorderKind, MapRender, Mode, OCEAN, UNASSIGNED};
use crate::states::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingInfo {
    pub name: String,
    pub level: u32,
    pub province: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceInfo {
    pub name: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VictoryPoint {
    pub province: u32,
    pub points: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateMeta {
    pub id: u32,
    pub name: Option<String>,
    pub owner: Option<String>,
    pub controller: Option<String>,
    pub category: Option<String>,
    pub manpower: u64,
    pub provinces: usize,
    pub buildings: Vec<BuildingInfo>,
    pub victory_points: Vec<VictoryPoint>,
    pub resources: Vec<ResourceInfo>,
    pub cores: Vec<String>,
    pub province_ids: Vec<u32>,
    pub file_path: Option<String>,
    pub file_source: &'static str,
    pub bbox: Option<[u32; 4]>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapMeta {
    pub width: u32,
    pub height: u32,
    pub map_source: &'static str,
    pub states: Vec<StateMeta>,
    pub categories: Vec<String>,
    pub province_states: Vec<u32>,
}

pub struct MapSession {
    pub width: u32,
    pub height: u32,
    pub map_source: &'static str,
    pub grid: Vec<u32>,
    pub province_states: Vec<u32>,
    pub states: Vec<State>,
    pub categories: Vec<String>,
    pub definition: Definition,
    country_colors: HashMap<String, [u8; 3]>,
    colors: HashMap<&'static str, HashMap<u32, [u8; 3]>>,
    png_cache: Mutex<HashMap<String, Arc<Vec<u8>>>>,
}

impl MapSession {
    pub fn load(root: &Path, base_game: Option<&Path>) -> Result<Arc<MapSession>, String> {
        let fallbacks = base_game.into_iter().collect::<Vec<_>>();
        Self::load_with_fallbacks(root, &fallbacks)
    }

    pub fn load_with_fallbacks(
        root: &Path,
        fallbacks: &[&Path],
    ) -> Result<Arc<MapSession>, String> {
        let (map_dir, map_source) = locate_map_dir(root, fallbacks)?;
        let definition = definition::load(&map_dir.join("definition.csv"))?;

        let image = image::open(map_dir.join("provinces.bmp"))
            .map_err(|err| format!("Cannot read provinces.bmp: {err}"))?
            .to_rgb8();
        let (width, height) = image.dimensions();
        let mut grid = Vec::with_capacity((width * height) as usize);
        for pixel in image.pixels() {
            let key = ((pixel[0] as u32) << 16) | ((pixel[1] as u32) << 8) | pixel[2] as u32;
            grid.push(definition.color_to_id.get(&key).copied().unwrap_or(0));
        }

        let states = states::load_states_with_fallbacks(root, fallbacks);
        let max_grid = grid.iter().copied().max().unwrap_or(0);
        let len = max_grid.max(definition.max_id) as usize + 1;
        let mut province_states = vec![0u32; len];
        for state in &states {
            for &province in &state.provinces {
                if let Some(slot) = province_states.get_mut(province as usize) {
                    *slot = state.id;
                }
            }
        }

        let country_colors = states::load_country_colors_with_fallbacks(root, fallbacks);
        let categories = states::load_categories_with_fallbacks(root, fallbacks);

        let mut bboxes: HashMap<u32, [u32; 4]> = HashMap::new();
        for y in 0..height {
            for x in 0..width {
                let province = grid[(y * width + x) as usize];
                if province == 0 {
                    continue;
                }
                let Some(&state) = province_states.get(province as usize) else {
                    continue;
                };
                if state == 0 {
                    continue;
                }
                let entry = bboxes.entry(state).or_insert([x, y, x, y]);
                entry[0] = entry[0].min(x);
                entry[1] = entry[1].min(y);
                entry[2] = entry[2].max(x);
                entry[3] = entry[3].max(y);
            }
        }
        let mut states = states;
        for state in &mut states {
            state.bbox = bboxes.get(&state.id).copied();
        }

        let colors = build_colors(&definition, &province_states, &states, &country_colors);

        Ok(Arc::new(MapSession {
            width,
            height,
            map_source,
            grid,
            province_states,
            states,
            categories,
            definition,
            country_colors,
            colors,
            png_cache: Mutex::new(HashMap::new()),
        }))
    }

    pub fn meta(&self) -> MapMeta {
        MapMeta {
            width: self.width,
            height: self.height,
            map_source: self.map_source,
            categories: self.categories.clone(),
            province_states: self.province_states.clone(),
            states: self
                .states
                .iter()
                .map(|state| StateMeta {
                    id: state.id,
                    name: state.name.clone(),
                    owner: state.owner.clone(),
                    controller: state.controller.clone(),
                    category: state.category.clone(),
                    manpower: state.manpower,
                    provinces: state.provinces.len(),
                    buildings: state
                        .buildings
                        .iter()
                        .map(|building| BuildingInfo {
                            name: building.name.clone(),
                            level: building.level,
                            province: building.province,
                        })
                        .collect(),
                    victory_points: state
                        .victory_points
                        .iter()
                        .map(|(province, points)| VictoryPoint {
                            province: *province,
                            points: *points,
                        })
                        .collect(),
                    resources: state
                        .resources
                        .iter()
                        .map(|resource| ResourceInfo {
                            name: resource.name.clone(),
                            amount: resource.amount,
                        })
                        .collect(),
                    cores: state.cores.clone(),
                    province_ids: state.provinces.clone(),
                    file_path: state.file_path.clone(),
                    file_source: state.file_source.as_str(),
                    bbox: state.bbox,
                })
                .collect(),
        }
    }

    pub fn state(&self, id: u32) -> Option<&State> {
        self.states.iter().find(|state| state.id == id)
    }

    pub fn render(&self, mode: Mode) -> Result<Arc<Vec<u8>>, String> {
        let key = mode.key();
        if let Some(cached) = self.cached(key)? {
            return Ok(cached);
        }
        let colors = self
            .colors
            .get(key)
            .ok_or_else(|| format!("No palette for mode {key}"))?;
        let border = match mode {
            Mode::Political | Mode::States => BorderKind::State,
            Mode::Terrain => BorderKind::Province,
        };
        let png = render::render_png(&MapRender {
            width: self.width,
            height: self.height,
            grid: &self.grid,
            colors,
            state_of_province: &self.province_states,
            border,
        })?;
        let arc = Arc::new(png);
        self.png_cache
            .lock()
            .map_err(|_| "Map cache is poisoned".to_string())?
            .insert(key.to_string(), arc.clone());
        Ok(arc)
    }

    pub fn province_ids(&self) -> Result<Arc<Vec<u8>>, String> {
        if let Some(cached) = self.cached("ids")? {
            return Ok(cached);
        }
        let png = render::render_ids_png(self.width, self.height, &self.grid)?;
        let arc = Arc::new(png);
        self.png_cache
            .lock()
            .map_err(|_| "Map cache is poisoned".to_string())?
            .insert("ids".to_string(), arc.clone());
        Ok(arc)
    }

    fn cached(&self, key: &str) -> Result<Option<Arc<Vec<u8>>>, String> {
        Ok(self
            .png_cache
            .lock()
            .map_err(|_| "Map cache is poisoned".to_string())?
            .get(key)
            .cloned())
    }

    /// Country colors are used for the political view and the state panel.
    pub fn country_color(&self, tag: &str) -> Option<[u8; 3]> {
        self.country_colors.get(&tag.to_ascii_uppercase()).copied()
    }
}

fn locate_map_dir(root: &Path, fallbacks: &[&Path]) -> Result<(PathBuf, &'static str), String> {
    let mod_map = root.join("map");
    if has_map_files(&mod_map) {
        return Ok((mod_map, "mod"));
    }
    for base in fallbacks {
        let base_map = base.join("map");
        if has_map_files(&base_map) {
            return Ok((base_map, "base"));
        }
    }
    Err("No map/provinces.bmp and map/definition.csv were found in the selected mod, its dependencies, or the HOI4 base game".into())
}

fn has_map_files(dir: &Path) -> bool {
    dir.join("provinces.bmp").is_file() && dir.join("definition.csv").is_file()
}

fn build_colors(
    definition: &Definition,
    province_states: &[u32],
    states: &[State],
    country_colors: &HashMap<String, [u8; 3]>,
) -> HashMap<&'static str, HashMap<u32, [u8; 3]>> {
    let mut state_fill: HashMap<u32, [u8; 3]> = HashMap::new();
    for state in states {
        let color = state
            .owner
            .as_deref()
            .and_then(|owner| country_colors.get(&owner.to_ascii_uppercase()).copied())
            .unwrap_or_else(|| render::state_color(state.id));
        state_fill.insert(state.id, color);
    }

    let mut political = HashMap::new();
    let mut state_view = HashMap::new();
    let mut terrain = HashMap::new();

    for (&province, def) in &definition.provinces {
        let kind = def.kind.to_ascii_lowercase();
        terrain.insert(province, render::terrain_color(&def.terrain, &def.kind));
        if kind == "sea" || kind == "ocean" {
            political.insert(province, OCEAN);
            continue;
        }
        if kind == "lake" {
            political.insert(province, render::terrain_color("", "lake"));
            continue;
        }
        let state = province_states.get(province as usize).copied().unwrap_or(0);
        if state == 0 {
            political.insert(province, UNASSIGNED);
            state_view.insert(province, UNASSIGNED);
            continue;
        }
        if let Some(&fill) = state_fill.get(&state) {
            political.insert(province, fill);
        }
        state_view.insert(province, render::state_color(state));
    }

    let mut colors = HashMap::new();
    colors.insert("political", political);
    colors.insert("states", state_view);
    colors.insert("terrain", terrain);
    colors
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
            "modforge-map-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_test_map(root: &Path) {
        fs::create_dir_all(root.join("map")).unwrap();
        fs::create_dir_all(root.join("history/states")).unwrap();
        fs::create_dir_all(root.join("common/countries")).unwrap();

        let mut raw = vec![0u8; 4 * 2 * 3];
        for y in 0..2 {
            for x in 0..4 {
                let offset = (y * 4 + x) * 3;
                let (r, g, b) = if x < 2 { (255, 0, 0) } else { (0, 255, 0) };
                raw[offset] = r;
                raw[offset + 1] = g;
                raw[offset + 2] = b;
            }
        }
        image::RgbImage::from_raw(4, 2, raw)
            .unwrap()
            .save(root.join("map/provinces.bmp"))
            .unwrap();
        fs::write(
            root.join("map/definition.csv"),
            "id;red;green;blue;x;x\n1;255;0;0;land;plains;europe\n2;0;255;0;land;forest;europe\n",
        )
        .unwrap();
        fs::write(
            root.join("history/states/1.txt"),
            "state = {\n\tid = 1\n\tname = \"STATE_1\"\n\tmanpower = 10\n\thistory = {\n\t\towner = FRA\n\t}\n\tprovinces = { 1 }\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("history/states/2.txt"),
            "state = {\n\tid = 2\n\tname = \"STATE_2\"\n\thistory = {\n\t\towner = GER\n\t}\n\tprovinces = { 2 }\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("common/countries/FRA.txt"),
            "color = { 0 0 255 }\n",
        )
        .unwrap();
        fs::write(
            root.join("common/countries/GER.txt"),
            "color = rgb { 128 128 0 }\n",
        )
        .unwrap();
    }

    #[test]
    fn loads_grid_states_and_renders_modes() {
        let dir = temp_dir("load");
        write_test_map(&dir);

        let session = MapSession::load(&dir, None).unwrap();
        assert_eq!((session.width, session.height), (4, 2));
        assert_eq!(session.map_source, "mod");
        assert_eq!(session.grid, vec![1, 1, 2, 2, 1, 1, 2, 2]);
        assert_eq!(session.states.len(), 2);
        assert_eq!(session.states[0].bbox, Some([0, 0, 1, 1]));
        assert_eq!(session.states[1].bbox, Some([2, 0, 3, 1]));
        assert_eq!(session.states[1].owner.as_deref(), Some("GER"));
        assert_eq!(session.country_color("GER"), Some([128, 128, 0]));

        let meta = session.meta();
        assert_eq!(meta.states[0].owner.as_deref(), Some("FRA"));
        assert_eq!(meta.states[0].file_source, "mod");
        assert!(meta.categories.contains(&"town".to_string()));

        for mode in [Mode::Political, Mode::States, Mode::Terrain] {
            let png = session.render(mode).unwrap();
            let image = image::load_from_memory(&png).unwrap().to_rgba8();
            assert_eq!(image.dimensions(), (4, 2));
        }

        let political = image::load_from_memory(&session.render(Mode::Political).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(political.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(political.get_pixel(3, 0).0, [128, 128, 0, 255]);

        let ids = image::load_from_memory(&session.province_ids().unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(ids.get_pixel(0, 0).0, [0, 0, 1, 255]);
        assert_eq!(ids.get_pixel(3, 0).0, [0, 0, 2, 255]);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn falls_back_to_base_map() {
        let dir = temp_dir("fallback");
        let base = dir.join("base");
        let root = dir.join("mod");
        write_test_map(&base);
        fs::create_dir_all(root.join("history/states")).unwrap();

        let session = MapSession::load(&root, Some(&base)).unwrap();
        assert_eq!(session.map_source, "base");
        assert_eq!(session.states[0].file_source, crate::states::Source::Base);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn errors_without_any_map() {
        let dir = temp_dir("nomapland");
        let err = match MapSession::load(&dir, None) {
            Ok(_) => panic!("map should not load"),
            Err(err) => err,
        };
        assert!(err.contains("base game"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resolves_country_colors_through_tags() {
        let dir = temp_dir("tags");
        fs::create_dir_all(dir.join("common/country_tags")).unwrap();
        fs::create_dir_all(dir.join("common/countries")).unwrap();
        fs::write(
            dir.join("common/country_tags/00.txt"),
            "GER = \"countries/Germany.txt\"\nFRA = \"countries/France.txt\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("common/countries/Germany.txt"),
            "graphical_culture = western_european_gfx\ncolor = { 106 119 89 }\n",
        )
        .unwrap();
        fs::write(
            dir.join("common/countries/France.txt"),
            "color = rgb { 0 85 164 }\n",
        )
        .unwrap();

        let colors = crate::states::load_country_colors(&dir, None);
        assert_eq!(colors.get("GER"), Some(&[106, 119, 89]));
        assert_eq!(colors.get("FRA"), Some(&[0, 85, 164]));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unwraps_state_categories_block() {
        let dir = temp_dir("categories");
        fs::create_dir_all(dir.join("common/state_category")).unwrap();
        fs::write(
            dir.join("common/state_category/city.txt"),
            "state_categories = {\n\tcity = {\n\t\tlocal_building_slots = 6\n\t\tcolor = { 0 200 0 }\n\t}\n\trural = { local_building_slots = 1 }\n}\n",
        )
        .unwrap();

        let categories = crate::states::load_categories(&dir, None);
        assert_eq!(categories, vec!["city".to_string(), "rural".to_string()]);

        fs::remove_dir_all(&dir).ok();
    }
}
