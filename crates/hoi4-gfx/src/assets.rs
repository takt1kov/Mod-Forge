//! Sandboxed file system view over the portable assets folder.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use hoi4_model::project_file::sanitize_relative;
use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, Rgba, RgbaImage};
use pdx_core::{Block, Document, Value};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetEntry {
    pub rel_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

const README: &str = "Графические ассеты HOI4 ModForge\n\
================================\n\
\n\
Библиотека исходных изображений. Структура папок произвольная; рекомендуется:\n\
  flags/      исходники флагов (PNG/JPG) для конвертации в gfx/flags мода;\n\
  portraits/  исходники портретов лидеров;\n\
  misc/       прочие изображения.\n";

pub fn sanitize(relative: &str, allow_empty: bool) -> Result<PathBuf, String> {
    if relative.trim().is_empty() {
        if allow_empty {
            return Ok(PathBuf::new());
        }
        return Err("Empty path".into());
    }
    sanitize_relative(relative)
}

pub fn ensure_root(root: &Path) -> Result<(), String> {
    if root.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(root).map_err(|err| format!("Cannot create assets folder: {err}"))?;
    let readme = root.join("README.txt");
    if !readme.exists() {
        let _ = fs::write(readme, README);
    }
    Ok(())
}

pub fn list_tree(root: &Path) -> Result<Vec<AssetEntry>, String> {
    ensure_root(root)?;
    let mut entries = Vec::new();
    collect(root, root, &mut entries)?;
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()))
    });
    Ok(entries)
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<AssetEntry>) -> Result<(), String> {
    let reader =
        fs::read_dir(dir).map_err(|err| format!("Cannot read {}: {err}", dir.display()))?;
    for item in reader {
        let item = item.map_err(|err| format!("Cannot read folder entry: {err}"))?;
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let rel_path = relative_string(root, &path);
        let metadata = item
            .metadata()
            .map_err(|err| format!("Cannot read {}: {err}", path.display()))?;
        if metadata.is_dir() {
            out.push(AssetEntry {
                rel_path,
                name,
                is_dir: true,
                size: 0,
            });
            collect(root, &path, out)?;
        } else if metadata.is_file() {
            out.push(AssetEntry {
                rel_path,
                name,
                is_dir: false,
                size: metadata.len(),
            });
        }
    }
    Ok(())
}

fn relative_string(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name cannot be empty".into());
    }
    if name == "." || name == ".." {
        return Err("Invalid name".into());
    }
    if name
        .chars()
        .any(|ch| matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err("Name contains forbidden characters".into());
    }
    Ok(name.to_string())
}

pub fn create_dir(root: &Path, parent_relative: &str, name: &str) -> Result<String, String> {
    ensure_root(root)?;
    let parent = sanitize(parent_relative, true)?;
    let name = validate_name(name)?;
    let path = root.join(&parent).join(&name);
    if path.exists() {
        return Err(format!("'{name}' already exists"));
    }
    fs::create_dir_all(&path).map_err(|err| format!("Cannot create folder '{name}': {err}"))?;
    Ok(relative_string(root, &path))
}

pub fn rename_entry(root: &Path, relative: &str, new_name: &str) -> Result<String, String> {
    let clean = sanitize(relative, false)?;
    let name = validate_name(new_name)?;
    let source = root.join(&clean);
    if !source.exists() {
        return Err("Entry not found".into());
    }
    let parent = clean.parent().unwrap_or(Path::new(""));
    let destination = root.join(parent).join(&name);
    if destination.exists() {
        return Err(format!("'{name}' already exists"));
    }
    fs::rename(&source, &destination).map_err(|err| format!("Cannot rename entry: {err}"))?;
    Ok(relative_string(root, &destination))
}

pub fn delete_entry(root: &Path, relative: &str) -> Result<(), String> {
    let clean = sanitize(relative, false)?;
    let path = root.join(&clean);
    if !path.exists() {
        return Err("Entry not found".into());
    }
    if path.is_dir() {
        fs::remove_dir_all(&path).map_err(|err| format!("Cannot delete folder: {err}"))?;
    } else {
        fs::remove_file(&path).map_err(|err| format!("Cannot delete file: {err}"))?;
    }
    Ok(())
}

pub(crate) fn decode_image(path: &Path) -> Result<image::DynamicImage, String> {
    let mut reader = ImageReader::open(path)
        .map_err(|err| format!("Cannot open {}: {err}", path.display()))?
        .with_guessed_format()
        .map_err(|err| format!("Cannot read {}: {err}", path.display()))?;
    if reader.format().is_none() {
        let guessed = path
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(|ext| ImageFormat::from_extension(ext));
        if let Some(format) = guessed {
            reader.set_format(format);
        }
    }
    match reader.decode() {
        Ok(image) => Ok(image),
        Err(err) => {
            let is_dds = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dds"));
            if is_dds {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(image) = decode_uncompressed_dds(&bytes) {
                        return Ok(DynamicImage::ImageRgba8(image));
                    }
                }
            }
            Err(format!("Cannot decode {}: {err}", path.display()))
        }
    }
}

/// The `image` DDS decoder handles DXT compression but not the uncompressed
/// A8R8G8B8 format written by ModForge. Decode common RGB DDS masks as fallback.
fn decode_uncompressed_dds(bytes: &[u8]) -> Result<RgbaImage, String> {
    fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
        ))
    }

    if bytes.get(..4) != Some(b"DDS ") {
        return Err("Invalid DDS signature".into());
    }
    let height = u32_at(bytes, 12).ok_or("Incomplete DDS header")?;
    let width = u32_at(bytes, 16).ok_or("Incomplete DDS header")?;
    let pitch = u32_at(bytes, 20).ok_or("Incomplete DDS header")?;
    let flags = u32_at(bytes, 80).ok_or("Incomplete DDS header")?;
    let bits = u32_at(bytes, 88).ok_or("Incomplete DDS header")?;
    let red_mask = u32_at(bytes, 92).ok_or("Incomplete DDS header")?;
    let green_mask = u32_at(bytes, 96).ok_or("Incomplete DDS header")?;
    let blue_mask = u32_at(bytes, 100).ok_or("Incomplete DDS header")?;
    let alpha_mask = u32_at(bytes, 104).ok_or("Incomplete DDS header")?;

    if flags & 0x40 == 0 || !matches!(bits, 16 | 24 | 32) {
        return Err("Unsupported uncompressed DDS pixel format".into());
    }
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err("Invalid DDS dimensions".into());
    }
    let pixel_count = width.checked_mul(height).ok_or("DDS dimensions overflow")?;
    if pixel_count > 64 * 1024 * 1024 {
        return Err("DDS image is too large to preview".into());
    }

    let bytes_per_pixel = bits / 8;
    let row_bytes = width
        .checked_mul(bytes_per_pixel)
        .ok_or("DDS row size overflow")?;
    let aligned_row = row_bytes.checked_add(3).ok_or("DDS row size overflow")? & !3;
    let row_pitch = if pitch >= row_bytes {
        pitch
    } else {
        aligned_row
    };
    let payload_len = (row_pitch as usize)
        .checked_mul(height as usize)
        .and_then(|length| length.checked_add(128))
        .ok_or("DDS payload size overflow")?;
    if bytes.len() < payload_len {
        return Err("DDS pixel data is incomplete".into());
    }

    fn channel(pixel: u32, mask: u32, default: u8) -> u8 {
        if mask == 0 {
            return default;
        }
        let shift = mask.trailing_zeros();
        let max = mask >> shift;
        let value = (pixel & mask) >> shift;
        ((u64::from(value) * 255 + u64::from(max) / 2) / u64::from(max)) as u8
    }

    let mut image = RgbaImage::new(width, height);
    for y in 0..height {
        let row_start = 128 + y as usize * row_pitch as usize;
        for x in 0..width {
            let start = row_start + x as usize * bytes_per_pixel as usize;
            let mut raw = [0u8; 4];
            raw[..bytes_per_pixel as usize]
                .copy_from_slice(&bytes[start..start + bytes_per_pixel as usize]);
            let pixel = u32::from_le_bytes(raw);
            image.put_pixel(
                x,
                y,
                Rgba([
                    channel(pixel, red_mask, 0),
                    channel(pixel, green_mask, 0),
                    channel(pixel, blue_mask, 0),
                    channel(pixel, alpha_mask, 255),
                ]),
            );
        }
    }
    Ok(image)
}

/// Renders a PNG thumbnail (no upscaling) for previews.
pub fn thumbnail(root: &Path, relative: &str, max_side: u32) -> Result<Vec<u8>, String> {
    let clean = sanitize(relative, false)?;
    let path = root.join(&clean);
    if !path.is_file() {
        return Err("File not found".into());
    }
    let image = decode_image(&path)?;
    let max_side = max_side.clamp(16, 2048);
    let thumb = image.thumbnail(max_side, max_side).to_rgba8();
    let mut cursor = Cursor::new(Vec::new());
    thumb
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|err| format!("Cannot encode preview: {err}"))?;
    Ok(cursor.into_inner())
}

/// Selects the highest-resolution flag available across a mod and its game roots.
/// HOI4 mods sometimes place tiny previews in the regular flags folder, so the
/// filename alone cannot be used to decide which image is the best preview.
pub fn flag_thumbnail(
    mod_root: &Path,
    base_game: Option<&Path>,
    tag: &str,
    ideology: Option<&str>,
    max_side: u32,
) -> Result<Option<Vec<u8>>, String> {
    let fallbacks = base_game
        .into_iter()
        .map(Path::to_path_buf)
        .collect::<Vec<_>>();
    flag_thumbnail_with_roots(mod_root, &fallbacks, tag, ideology, max_side)
}

pub fn flag_thumbnail_with_roots(
    mod_root: &Path,
    fallback_roots: &[PathBuf],
    tag: &str,
    ideology: Option<&str>,
    max_side: u32,
) -> Result<Option<Vec<u8>>, String> {
    let mut roots = vec![mod_root.to_path_buf()];
    append_dlc_roots(mod_root, &mut roots);
    for base in fallback_roots {
        if base != mod_root && !roots.contains(base) {
            roots.push(base.to_path_buf());
            append_dlc_roots(base, &mut roots);
        }
    }

    let tag = tag.to_ascii_uppercase();
    let ideology = ideology
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        })
        .map(str::to_ascii_lowercase);

    // HOI4 often stores only ideology-specific large flags. For example, a
    // country's plain TAG.tga may exist only in gfx/flags/small while the
    // detailed art is in TAG_neutrality.tga. Resolve the current party first.
    let mut preferred_stems = Vec::new();
    if let Some(ideology) = ideology {
        preferred_stems.push(format!("{tag}_{ideology}"));
    }
    let mut image = find_best_flag_image(&roots, &preferred_stems);
    if image.is_none() {
        image = find_best_flag_image(&roots, &[tag.clone()]);
    }
    if image.is_none() {
        let other_stems = discover_ideology_flag_stems(&roots, &tag);
        image = find_best_flag_image(&roots, &other_stems);
    }
    let Some(image) = image else {
        return Ok(None);
    };
    let max_side = max_side.clamp(16, 2048);
    let thumb = image.thumbnail(max_side, max_side).to_rgba8();
    let mut cursor = Cursor::new(Vec::new());
    thumb
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|err| format!("Cannot encode flag preview: {err}"))?;
    Ok(Some(cursor.into_inner()))
}

fn find_best_flag_image(roots: &[PathBuf], stems: &[String]) -> Option<DynamicImage> {
    let mut best: Option<(u64, DynamicImage)> = None;
    for root in roots {
        for stem in stems {
            for variant in ["", "medium/", "small/"] {
                for extension in ["tga", "dds", "png", "bmp"] {
                    let path = root.join(format!("gfx/flags/{variant}{stem}.{extension}"));
                    if !path.is_file() {
                        continue;
                    }
                    let Ok(image) = decode_image(&path) else {
                        continue;
                    };
                    let (width, height) = image.dimensions();
                    let area = u64::from(width) * u64::from(height);
                    if best
                        .as_ref()
                        .map_or(true, |(best_area, _)| area > *best_area)
                    {
                        best = Some((area, image));
                    }
                }
            }
        }
    }
    best.map(|(_, image)| image)
}

fn discover_ideology_flag_stems(roots: &[PathBuf], tag: &str) -> Vec<String> {
    let prefix = format!("{tag}_");
    let mut stems = HashSet::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root.join("gfx/flags")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file()
                || !path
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
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if stem.to_ascii_uppercase().starts_with(&prefix) {
                stems.insert(stem.to_string());
            }
        }
    }
    let mut stems = stems.into_iter().collect::<Vec<_>>();
    stems.sort_by_key(|stem| stem.to_ascii_lowercase());
    stems
}

/// Renders thumbnails for focus sprite names declared by a mod or the base game.
/// Mod sprite declarations and texture files take precedence over the base game.
pub fn focus_thumbnails(
    mod_root: &Path,
    base_game: Option<&Path>,
    sprites: &[String],
) -> HashMap<String, Option<Vec<u8>>> {
    let fallbacks = base_game
        .into_iter()
        .map(Path::to_path_buf)
        .collect::<Vec<_>>();
    focus_thumbnails_with_roots(mod_root, &fallbacks, sprites)
}

pub fn focus_thumbnails_with_roots(
    mod_root: &Path,
    fallback_roots: &[PathBuf],
    sprites: &[String],
) -> HashMap<String, Option<Vec<u8>>> {
    let mut roots = vec![mod_root.to_path_buf()];
    append_dlc_roots(mod_root, &mut roots);
    for base in fallback_roots {
        if base != mod_root && !roots.contains(base) {
            roots.push(base.to_path_buf());
            append_dlc_roots(base, &mut roots);
        }
    }

    let requested: HashSet<String> = sprites
        .iter()
        .map(|sprite| sprite.to_ascii_lowercase())
        .filter(|sprite| !sprite.is_empty())
        .collect();
    let mut resources = Vec::new();
    for root in &roots {
        let mut declared = HashMap::<String, Vec<String>>::new();
        let mut files = Vec::new();
        collect_gfx_files(&root.join("interface"), &mut files);
        files.sort();
        for file in files {
            let Some(text) = read_game_text(&file) else {
                continue;
            };
            let Ok(document) = Document::parse(&text) else {
                continue;
            };
            collect_sprite_declarations(&document.root, &requested, &mut declared);
        }
        let mut images = Vec::new();
        collect_image_files(&root.join("gfx/interface"), &mut images);
        images.sort();
        let mut image_by_stem = HashMap::<String, Vec<PathBuf>>::new();
        for image in images {
            if let Some(stem) = image.file_stem().and_then(|stem| stem.to_str()) {
                let Some(relative) = image.strip_prefix(root).ok().map(Path::to_path_buf) else {
                    continue;
                };
                let paths = image_by_stem.entry(stem.to_ascii_lowercase()).or_default();
                if !paths.contains(&relative) {
                    paths.push(relative);
                }
            }
        }
        resources.push((declared, image_by_stem));
    }

    let mut result = HashMap::new();
    for sprite in sprites {
        let mut png = None;
        let short_name = if sprite
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GFX_"))
        {
            &sprite[4..]
        } else {
            sprite
        };

        // A DLC declaration may point at a texture in the shared base-game
        // gfx folder (or vice versa), so resolve each declaration against all
        // resource roots, preferring the root that supplied the declaration.
        'declarations: for (source_index, (declarations, _)) in resources.iter().enumerate() {
            if let Some(textures) = declarations.get(&sprite.to_ascii_lowercase()) {
                for texture in textures {
                    let mut candidates = Vec::<PathBuf>::new();
                    add_texture_path_variants(texture, &mut candidates);
                    for target_index in std::iter::once(source_index)
                        .chain((0..roots.len()).filter(|index| *index != source_index))
                    {
                        let root = &roots[target_index];
                        for candidate in &candidates {
                            if !root.join(candidate).is_file() {
                                continue;
                            }
                            if let Ok(bytes) = thumbnail(root, &candidate.to_string_lossy(), 40) {
                                png = Some(bytes);
                                break 'declarations;
                            }
                        }
                    }
                }
            }
        }

        // If declarations are absent or broken, try every same-stem image and
        // conventional goals path in every resource root.
        if png.is_none() {
            for (root, (_, images)) in roots.iter().zip(&resources) {
                let mut candidates = Vec::<PathBuf>::new();
                if let Some(paths) = images.get(&short_name.to_ascii_lowercase()) {
                    candidates.extend(paths.iter().cloned());
                }
                if let Some(paths) = images.get(&sprite.to_ascii_lowercase()) {
                    candidates.extend(paths.iter().cloned());
                }
                for ext in ["dds", "tga", "png", "bmp", "jpg", "jpeg", "webp"] {
                    if let Ok(path) =
                        sanitize_relative(&format!("gfx/interface/goals/{short_name}.{ext}"))
                    {
                        candidates.push(path);
                    }
                }

                let mut seen_candidates = HashSet::new();
                for candidate in candidates {
                    if !seen_candidates.insert(candidate.clone())
                        || !root.join(&candidate).is_file()
                    {
                        continue;
                    }
                    if let Ok(bytes) = thumbnail(root, &candidate.to_string_lossy(), 40) {
                        png = Some(bytes);
                        break;
                    }
                }
                if png.is_some() {
                    break;
                }
            }
        }
        result.insert(sprite.clone(), png);
    }
    result
}

fn append_dlc_roots(root: &Path, roots: &mut Vec<PathBuf>) {
    for dirname in ["dlc", "DLC"] {
        let Ok(entries) = fs::read_dir(root.join(dirname)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && !roots.contains(&path) {
                roots.push(path);
            }
        }
    }
}

fn read_game_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units = body
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
        return Some(String::from_utf16_lossy(&units.collect::<Vec<_>>()));
    }
    if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = body
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
        return Some(String::from_utf16_lossy(&units.collect::<Vec<_>>()));
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Some(String::from_utf8_lossy(body).into_owned())
}

fn collect_gfx_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_gfx_files(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gfx"))
        {
            out.push(path);
        }
    }
}

fn collect_image_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_image_files(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["dds", "tga", "png", "bmp", "jpg", "jpeg", "webp"]
                    .iter()
                    .any(|candidate| ext.eq_ignore_ascii_case(candidate))
            })
        {
            out.push(path);
        }
    }
}

fn collect_sprite_declarations(
    block: &Block,
    requested: &HashSet<String>,
    out: &mut HashMap<String, Vec<String>>,
) {
    for entry in &block.entries {
        let Some(key) = entry.key.as_ref().map(|key| key.text.as_str()) else {
            continue;
        };
        let Value::Block(inner) = &entry.value else {
            continue;
        };
        if key.eq_ignore_ascii_case("spriteType") {
            let name = get_scalar_ignore_ascii_case(inner, "name");
            let texture = get_scalar_ignore_ascii_case(inner, "texturefile");
            if let (Some(name), Some(texture)) = (name, texture) {
                let key = name.to_ascii_lowercase();
                if requested.contains(&key) {
                    let paths = out.entry(key).or_default();
                    if !paths.iter().any(|path| path.eq_ignore_ascii_case(texture)) {
                        paths.push(texture.to_string());
                    }
                }
            }
        }
        collect_sprite_declarations(inner, requested, out);
    }
}

fn add_texture_path_variants(texture: &str, candidates: &mut Vec<PathBuf>) {
    let normalized = texture.trim().trim_matches('"').replace('\\', "/");
    let mut paths = vec![normalized.clone()];
    let trimmed = normalized.trim_start_matches("./").trim_start_matches('/');
    if trimmed != normalized {
        paths.push(trimmed.to_string());
    }
    if !trimmed.to_ascii_lowercase().starts_with("gfx/") {
        paths.push(format!("gfx/{trimmed}"));
    }
    if trimmed.to_ascii_lowercase().starts_with("interface/") {
        paths.push(format!("gfx/{trimmed}"));
    } else if !trimmed.to_ascii_lowercase().starts_with("gfx/interface/") {
        paths.push(format!("gfx/interface/{trimmed}"));
        paths.push(format!("gfx/interface/goals/{trimmed}"));
    }

    for path in paths {
        let extension_missing = Path::new(&path).extension().is_none();
        let variants = if extension_missing {
            ["dds", "tga", "png", "bmp", "jpg", "jpeg", "webp"]
                .iter()
                .map(|ext| format!("{path}.{ext}"))
                .collect::<Vec<_>>()
        } else {
            vec![path]
        };
        for variant in variants {
            if let Ok(path) = sanitize_relative(&variant) {
                if !candidates.contains(&path) {
                    candidates.push(path);
                }
            }
        }
    }
}

fn get_scalar_ignore_ascii_case<'a>(block: &'a Block, key: &str) -> Option<&'a str> {
    block
        .entries
        .iter()
        .find(|entry| {
            entry.key.as_ref().is_some_and(|entry_key| {
                entry_key.text.eq_ignore_ascii_case(key) && entry.op.as_deref() == Some("=")
            })
        })
        .and_then(|entry| entry.value.as_scalar())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "modforge-assets-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn lists_tree_and_skips_hidden() {
        let base = temp_dir("tree");
        let dir = base.join("assets");
        ensure_root(&dir).unwrap();
        create_dir(&dir, "", "flags").unwrap();
        create_dir(&dir, "flags", "sub").unwrap();
        fs::write(dir.join("flags/a.png"), [1u8, 2, 3]).unwrap();
        fs::write(dir.join(".hidden"), "x").unwrap();

        let entries = list_tree(&dir).unwrap();
        let paths: Vec<_> = entries
            .iter()
            .map(|entry| entry.rel_path.as_str())
            .collect();
        assert_eq!(
            paths,
            vec!["flags", "flags/sub", "flags/a.png", "README.txt"]
        );
        assert!(dir.join("README.txt").is_file());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn rejects_traversal_and_bad_names() {
        let dir = temp_dir("safety");
        ensure_root(&dir).unwrap();
        assert!(sanitize("../evil", false).is_err());
        assert!(sanitize("C:\\evil.png", false).is_err());
        assert!(create_dir(&dir, "", "a/b").is_err());
        assert!(create_dir(&dir, "", "..").is_err());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn creates_renames_and_deletes_entries() {
        let dir = temp_dir("ops");
        ensure_root(&dir).unwrap();
        create_dir(&dir, "", "flags").unwrap();
        assert!(create_dir(&dir, "", "flags").is_err());
        fs::write(dir.join("flags/a.png"), [0u8; 4]).unwrap();

        let renamed = rename_entry(&dir, "flags/a.png", "b.png").unwrap();
        assert_eq!(renamed, "flags/b.png");
        assert!(dir.join("flags/b.png").is_file());

        delete_entry(&dir, "flags/b.png").unwrap();
        assert!(!dir.join("flags/b.png").exists());
        delete_entry(&dir, "flags").unwrap();
        assert!(!dir.join("flags").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn renders_thumbnail_for_png() {
        let dir = temp_dir("thumb");
        ensure_root(&dir).unwrap();
        image::RgbaImage::from_pixel(400, 200, image::Rgba([200, 30, 30, 255]))
            .save(dir.join("flag.png"))
            .unwrap();

        let bytes = thumbnail(&dir, "flag.png", 100).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(decoded.width(), 100);
        assert_eq!(decoded.height(), 50);

        assert!(thumbnail(&dir, "missing.png", 100).is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
