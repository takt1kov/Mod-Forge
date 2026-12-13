use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hoi4_gfx::export::GfxReport;
use hoi4_gfx::flags::FlagReport;
use hoi4_map::edit::{save_state_edits_with_fallbacks, SaveReport, StateEdit};
use hoi4_map::render::Mode;
use hoi4_map::{MapMeta, MapSession};
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::Manager;

struct MapStore(Mutex<Option<Arc<MapSession>>>);
struct AssetsStore(PathBuf);
struct LocStore(Mutex<Option<(String, Arc<hoi4_model::focus_loc::LocIndex>)>>);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginManifest {
    schema_version: u32,
    id: String,
    name: String,
    version: String,
    api_version: u32,
    #[serde(default)]
    description: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginInfo {
    id: String,
    name: String,
    version: String,
    api_version: u32,
    description: String,
    enabled: bool,
    folder: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginIssue {
    folder: String,
    message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginCatalog {
    directory: String,
    plugins: Vec<PluginInfo>,
    issues: Vec<PluginIssue>,
}

fn default_true() -> bool {
    true
}

#[tauri::command]
fn list_plugins(app: tauri::AppHandle) -> Result<PluginCatalog, String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|err| err.to_string())?
        .join("plugins");
    std::fs::create_dir_all(&directory).map_err(|err| err.to_string())?;
    let mut folders = std::fs::read_dir(&directory)
        .map_err(|err| err.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect::<Vec<_>>();
    folders.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());

    let mut plugins = Vec::new();
    let mut issues = Vec::new();
    for folder in folders {
        let folder_name = folder.file_name().to_string_lossy().to_string();
        let manifest_path = folder.path().join("modforge-plugin.json");
        let parsed = std::fs::read_to_string(&manifest_path)
            .map_err(|err| err.to_string())
            .and_then(|text| {
                serde_json::from_str::<PluginManifest>(&text).map_err(|err| err.to_string())
            });
        match parsed {
            Ok(manifest)
                if manifest.schema_version == 1
                    && manifest.api_version == 1
                    && !manifest.name.trim().is_empty()
                    && !manifest.version.trim().is_empty()
                    && (3..=100).contains(&manifest.id.len())
                    && manifest
                        .id
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-')) =>
            {
                plugins.push(PluginInfo {
                    id: manifest.id,
                    name: manifest.name,
                    version: manifest.version,
                    api_version: manifest.api_version,
                    description: manifest.description,
                    enabled: manifest.enabled,
                    folder: folder.path().display().to_string(),
                });
            }
            Ok(_) => issues.push(PluginIssue {
                folder: folder_name,
                message: "Unsupported or invalid plugin manifest".into(),
            }),
            Err(err) if manifest_path.exists() => issues.push(PluginIssue {
                folder: folder_name,
                message: format!("Invalid modforge-plugin.json: {err}"),
            }),
            Err(_) => issues.push(PluginIssue {
                folder: folder_name,
                message: "Missing modforge-plugin.json".into(),
            }),
        }
    }
    Ok(PluginCatalog {
        directory: directory.display().to_string(),
        plugins,
        issues,
    })
}

#[tauri::command]
fn open_plugins_directory(app: tauri::AppHandle) -> Result<(), String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|err| err.to_string())?
        .join("plugins");
    std::fs::create_dir_all(&directory).map_err(|err| err.to_string())?;
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer")
        .arg(&directory)
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&directory).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(&directory)
        .spawn();
    result
        .map(|_| ())
        .map_err(|err| format!("Cannot open plugins folder: {err}"))
}

#[tauri::command]
fn assets_root(state: tauri::State<'_, AssetsStore>) -> String {
    state.0.display().to_string()
}

#[tauri::command]
fn open_assets_directory(state: tauri::State<'_, AssetsStore>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(&state.0).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&state.0).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&state.0).spawn();
    result
        .map(|_| ())
        .map_err(|err| format!("Cannot open assets folder: {err}"))
}

#[tauri::command]
fn list_assets(
    state: tauri::State<'_, AssetsStore>,
) -> Result<Vec<hoi4_gfx::assets::AssetEntry>, String> {
    hoi4_gfx::assets::list_tree(&state.0)
}

#[tauri::command]
async fn asset_thumb(
    state: tauri::State<'_, AssetsStore>,
    relative: String,
) -> Result<Response, String> {
    let root = state.0.clone();
    let png = tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::assets::thumbnail(&root, &relative, 320)
    })
    .await
    .map_err(|err| err.to_string())??;
    Ok(Response::new(png))
}

#[tauri::command]
fn create_asset_dir(
    state: tauri::State<'_, AssetsStore>,
    parent: String,
    name: String,
) -> Result<String, String> {
    hoi4_gfx::assets::create_dir(&state.0, &parent, &name)
}

#[tauri::command]
fn rename_asset(
    state: tauri::State<'_, AssetsStore>,
    relative: String,
    name: String,
) -> Result<String, String> {
    hoi4_gfx::assets::rename_entry(&state.0, &relative, &name)
}

#[tauri::command]
fn delete_asset(state: tauri::State<'_, AssetsStore>, relative: String) -> Result<(), String> {
    hoi4_gfx::assets::delete_entry(&state.0, &relative)
}

#[tauri::command]
async fn convert_flag(
    state: tauri::State<'_, AssetsStore>,
    path: String,
    relative: String,
    tag: String,
) -> Result<FlagReport, String> {
    let assets_root = state.0.clone();
    let mod_root = PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::flags::convert_flag(&assets_root, &relative, &mod_root, &tag)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn convert_ideology_flag(
    state: tauri::State<'_, AssetsStore>,
    path: String,
    relative: String,
    tag: String,
    ideology: String,
) -> Result<FlagReport, String> {
    let assets_root = state.0.clone();
    let mod_root = PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::flags::convert_ideology_flag(&assets_root, &relative, &mod_root, &tag, &ideology)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveStatesResult {
    report: SaveReport,
    meta: MapMeta,
}

fn current_map(state: &tauri::State<'_, MapStore>) -> Result<Arc<MapSession>, String> {
    state
        .0
        .lock()
        .map_err(|_| "Map state is locked".to_string())?
        .clone()
        .ok_or_else(|| "No map is open".to_string())
}

#[tauri::command]
async fn convert_gfx(
    state: tauri::State<'_, AssetsStore>,
    path: String,
    relative: String,
    kind: String,
    name: String,
    tag: Option<String>,
) -> Result<GfxReport, String> {
    let assets_root = state.0.clone();
    let mod_root = PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::export::convert_gfx(
            &assets_root,
            &relative,
            &mod_root,
            &kind,
            &name,
            tag.as_deref(),
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
fn detect_base_game() -> Option<String> {
    hoi4_model::steam::find_base_game().map(|path| path.display().to_string())
}

#[tauri::command]
fn check_base_game(path: String) -> bool {
    hoi4_model::steam::is_base_game_dir(&PathBuf::from(path))
}

fn project_fallback_paths(
    dependency_roots: Option<Vec<String>>,
    base_game: Option<String>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for value in dependency_roots.unwrap_or_default() {
        let path = PathBuf::from(value);
        if path.is_dir() && !roots.contains(&path) {
            roots.push(path);
        }
    }
    if let Some(value) = base_game {
        let path = PathBuf::from(value);
        if path.is_dir() && !roots.contains(&path) {
            roots.push(path);
        }
    }
    roots
}

fn fallback_refs(roots: &[PathBuf]) -> Vec<&std::path::Path> {
    roots.iter().map(PathBuf::as_path).collect()
}

#[tauri::command]
fn scan_project(
    path: String,
    base_game: Option<String>,
) -> Result<hoi4_model::ProjectInfo, String> {
    let root = PathBuf::from(path);
    let base_game = base_game.map(PathBuf::from);
    hoi4_model::scan_project(&root, base_game.as_deref())
}

#[tauri::command]
fn list_project_files(path: String) -> Result<Vec<hoi4_model::files::FileEntry>, String> {
    hoi4_model::files::list_files(&PathBuf::from(path))
}

#[tauri::command]
fn read_project_file(
    path: String,
    base_game: Option<String>,
    relative: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<hoi4_model::project_file::FileContent, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, base_game);
    hoi4_model::project_file::read_project_file_with_fallbacks(
        &root,
        &fallback_refs(&fallbacks),
        &relative,
    )
}

#[tauri::command]
fn save_project_file(
    path: String,
    relative: String,
    content: String,
    had_bom: bool,
    eol: String,
) -> Result<hoi4_model::project_file::SaveOutcome, String> {
    hoi4_model::project_file::save_project_file(
        &PathBuf::from(path),
        &relative,
        &content,
        had_bom,
        &eol,
    )
}

#[tauri::command]
fn validate_file(relative: String, content: String) -> Vec<hoi4_model::Diagnostic> {
    hoi4_model::validate_file(&relative, &content)
}

#[tauri::command]
fn list_focus_files(
    path: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    let root = PathBuf::from(path);
    let mut paths = vec![root.clone()];
    paths.extend(project_fallback_paths(dependency_roots, None));
    let mut seen = std::collections::BTreeSet::new();
    for source in paths {
        for file in hoi4_model::find_focus_files(&source) {
            if let Ok(relative) = file.strip_prefix(&source) {
                seen.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    Ok(seen.into_iter().collect())
}

#[tauri::command]
fn list_country_files(
    path: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    let root = PathBuf::from(path);
    if !root.is_dir() {
        return Err(format!("Project folder not found: {}", root.display()));
    }
    let mut files = Vec::new();
    let mut roots = vec![root.clone()];
    roots.extend(project_fallback_paths(dependency_roots, None));
    for relative in [
        "common/country_tags",
        "common/countries",
        "common/ideologies",
        "history/countries",
        "localisation/english",
        "localisation/russian",
        "localization/english",
        "localization/russian",
    ] {
        for source in &roots {
            collect_country_files(source, &source.join(relative), &mut files);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_country_files(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_country_files(root, &path, files);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["txt", "yml", "yaml"]
                    .iter()
                    .any(|candidate| ext.eq_ignore_ascii_case(candidate))
            })
        {
            if let Ok(relative) = path.strip_prefix(root) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

#[tauri::command]
fn list_focus_tags(
    path: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    let root = PathBuf::from(path);
    let mut tags = std::collections::BTreeSet::new();
    let mut roots = vec![root];
    roots.extend(project_fallback_paths(dependency_roots, None));
    for source in roots {
        tags.extend(hoi4_model::list_focus_tags(&source));
    }
    Ok(tags.into_iter().collect())
}

#[tauri::command]
fn read_focus_file(
    path: String,
    relative: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<hoi4_model::FocusTree, String> {
    let root = PathBuf::from(path);
    let relative = hoi4_model::project_file::sanitize_relative(&relative)?;
    let mut roots = vec![root.clone()];
    roots.extend(project_fallback_paths(dependency_roots, None));
    let source = roots
        .iter()
        .find(|source| source.join(&relative).is_file())
        .ok_or_else(|| format!("Focus file not found: {}", relative.display()))?;
    hoi4_model::parse_focus_tree(source, &source.join(&relative))
}

#[tauri::command]
fn save_focus_edit(
    path: String,
    relative: String,
    edit: hoi4_model::focus_edit::FocusEdit,
    dependency_roots: Option<Vec<String>>,
) -> Result<hoi4_model::FocusTree, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, None);
    hoi4_model::focus_edit::apply_focus_edit_with_fallbacks(
        &root,
        &fallback_refs(&fallbacks),
        &relative,
        &edit,
    )?;
    let relative = hoi4_model::project_file::sanitize_relative(&relative)?;
    hoi4_model::parse_focus_tree(&root, &root.join(&relative))
}

#[tauri::command]
fn read_focus_block(
    path: String,
    relative: String,
    focus_id: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<String, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, None);
    hoi4_model::focus_edit::focus_block_text_with_fallbacks(
        &root,
        &fallback_refs(&fallbacks),
        &relative,
        &focus_id,
    )
}

#[tauri::command]
fn save_focus_block(
    path: String,
    relative: String,
    focus_id: String,
    content: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<hoi4_model::FocusTree, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, None);
    hoi4_model::focus_edit::apply_focus_block_edit_with_fallbacks(
        &root,
        &fallback_refs(&fallbacks),
        &relative,
        &focus_id,
        &content,
    )?;
    let relative = hoi4_model::project_file::sanitize_relative(&relative)?;
    hoi4_model::parse_focus_tree(&root, &root.join(&relative))
}

#[tauri::command]
fn add_focus_block(
    path: String,
    relative: String,
    content: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<hoi4_model::FocusTree, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, None);
    hoi4_model::focus_edit::insert_focus_block_with_fallbacks(
        &root,
        &fallback_refs(&fallbacks),
        &relative,
        &content,
    )?;
    let relative = hoi4_model::project_file::sanitize_relative(&relative)?;
    hoi4_model::parse_focus_tree(&root, &root.join(&relative))
}

#[tauri::command]
fn read_focus_loc(
    state: tauri::State<'_, LocStore>,
    path: String,
    base_game: Option<String>,
    focus_id: String,
    dependency_roots: Option<Vec<String>>,
) -> hoi4_model::focus_loc::FocusLoc {
    let fallback_paths = project_fallback_paths(dependency_roots, base_game);
    let key = format!(
        "{path}|{}",
        fallback_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(";")
    );
    let index = {
        let mut guard = match state.0.lock() {
            Ok(guard) => guard,
            Err(_) => return hoi4_model::focus_loc::FocusLoc::default(),
        };
        match &*guard {
            Some((cached_key, index)) if *cached_key == key => index.clone(),
            _ => {
                let index = Arc::new(hoi4_model::focus_loc::LocIndex::build_with_fallbacks(
                    &PathBuf::from(&path),
                    &fallback_refs(&fallback_paths),
                ));
                *guard = Some((key, index.clone()));
                index
            }
        }
    };
    index.focus(focus_id.trim())
}

#[tauri::command]
async fn focus_icon_thumbnails(
    path: String,
    base_game: Option<String>,
    sprites: Vec<String>,
    dependency_roots: Option<Vec<String>>,
) -> Result<std::collections::HashMap<String, Option<Vec<u8>>>, String> {
    let mod_root = PathBuf::from(path);
    let fallback_roots = project_fallback_paths(dependency_roots, base_game);
    tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::assets::focus_thumbnails_with_roots(&mod_root, &fallback_roots, &sprites)
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
async fn country_flag_thumbnail(
    path: String,
    base_game: Option<String>,
    tag: String,
    ideology: Option<String>,
    dependency_roots: Option<Vec<String>>,
) -> Result<Option<Vec<u8>>, String> {
    if !(2..=5).contains(&tag.len()) || !tag.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        return Err("Invalid country tag".into());
    }
    let mod_root = PathBuf::from(path);
    let fallback_roots = project_fallback_paths(dependency_roots, base_game);
    tauri::async_runtime::spawn_blocking(move || {
        hoi4_gfx::assets::flag_thumbnail_with_roots(
            &mod_root,
            &fallback_roots,
            &tag,
            ideology.as_deref(),
            1024,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn country_flag_ideologies(
    path: String,
    tag: String,
    dependency_roots: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    if !(2..=5).contains(&tag.len()) || !tag.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        return Err("Invalid country tag".into());
    }
    let root = PathBuf::from(path);
    let mut roots = vec![root.clone()];
    roots.extend(project_fallback_paths(dependency_roots, None));
    tauri::async_runtime::spawn_blocking(move || {
        let prefix = format!("{}_", tag.to_ascii_uppercase());
        let mut ideologies = std::collections::BTreeSet::new();
        for root in &roots {
            for variant in ["", "medium", "small"] {
                let directory = if variant.is_empty() {
                    root.join("gfx/flags")
                } else {
                    root.join("gfx/flags").join(variant)
                };
                let Ok(entries) = std::fs::read_dir(directory) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let file = entry.path();
                    if !file.is_file()
                        || !file
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| {
                                ["tga", "dds", "png", "bmp"]
                                    .iter()
                                    .any(|candidate| ext.eq_ignore_ascii_case(candidate))
                            })
                    {
                        continue;
                    }
                    let Some(stem) = file.file_stem().and_then(|stem| stem.to_str()) else {
                        continue;
                    };
                    if stem.to_ascii_uppercase().starts_with(&prefix) {
                        let ideology = stem[prefix.len()..].to_ascii_lowercase();
                        if !ideology.is_empty()
                            && ideology.chars().all(|ch| {
                                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-')
                            })
                        {
                            ideologies.insert(ideology);
                        }
                    }
                }
            }
        }
        Ok(ideologies.into_iter().collect())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn open_map(
    state: tauri::State<'_, MapStore>,
    path: String,
    base_game: Option<String>,
    dependency_roots: Option<Vec<String>>,
) -> Result<MapMeta, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, base_game);
    let session = tauri::async_runtime::spawn_blocking(move || {
        MapSession::load_with_fallbacks(&root, &fallback_refs(&fallbacks))
    })
    .await
    .map_err(|err| err.to_string())??;
    let meta = session.meta();
    *state
        .0
        .lock()
        .map_err(|_| "Map state is locked".to_string())? = Some(session);
    Ok(meta)
}

#[tauri::command]
async fn render_map(state: tauri::State<'_, MapStore>, mode: String) -> Result<Response, String> {
    let session = current_map(&state)?;
    let mode = Mode::parse(&mode).ok_or_else(|| format!("Unknown map mode: {mode}"))?;
    let png = tauri::async_runtime::spawn_blocking(move || session.render(mode))
        .await
        .map_err(|err| err.to_string())??;
    Ok(Response::new(png.as_ref().clone()))
}

#[tauri::command]
async fn render_province_ids(state: tauri::State<'_, MapStore>) -> Result<Response, String> {
    let session = current_map(&state)?;
    let png = tauri::async_runtime::spawn_blocking(move || session.province_ids())
        .await
        .map_err(|err| err.to_string())??;
    Ok(Response::new(png.as_ref().clone()))
}

#[tauri::command]
async fn save_states(
    state: tauri::State<'_, MapStore>,
    path: String,
    base_game: Option<String>,
    edits: Vec<StateEdit>,
    dependency_roots: Option<Vec<String>>,
) -> Result<SaveStatesResult, String> {
    let root = PathBuf::from(path);
    let fallbacks = project_fallback_paths(dependency_roots, base_game);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let report = save_state_edits_with_fallbacks(&root, &fallback_refs(&fallbacks), &edits)?;
        let session = MapSession::load_with_fallbacks(&root, &fallback_refs(&fallbacks))?;
        let meta = session.meta();
        Ok::<_, String>((report, meta, session))
    })
    .await
    .map_err(|err| err.to_string())??;
    let (report, meta, session) = result;
    *state
        .0
        .lock()
        .map_err(|_| "Map state is locked".to_string())? = Some(session);
    Ok(SaveStatesResult { report, meta })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(MapStore(Mutex::new(None)))
        .manage(LocStore(Mutex::new(None)))
        .setup(|app| {
            let exe = std::env::current_exe().map_err(|err| err.to_string())?;
            let dir = exe.parent().map(PathBuf::from).unwrap_or_default();
            let root = hoi4_gfx::resolve_root(&dir);
            app.manage(AssetsStore(root));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_base_game,
            check_base_game,
            scan_project,
            list_project_files,
            read_project_file,
            save_project_file,
            validate_file,
            list_focus_files,
            list_country_files,
            list_focus_tags,
            read_focus_file,
            save_focus_edit,
            read_focus_block,
            save_focus_block,
            add_focus_block,
            read_focus_loc,
            focus_icon_thumbnails,
            country_flag_thumbnail,
            country_flag_ideologies,
            list_plugins,
            open_plugins_directory,
            open_map,
            render_map,
            render_province_ids,
            save_states,
            assets_root,
            open_assets_directory,
            list_assets,
            asset_thumb,
            create_asset_dir,
            rename_asset,
            delete_asset,
            convert_flag,
            convert_ideology_flag,
            convert_gfx
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
