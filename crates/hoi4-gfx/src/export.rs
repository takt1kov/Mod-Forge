//! Resize a source image into an HOI4 DDS and register a spriteType.

use std::fs;
use std::path::Path;

use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};
use serde::Serialize;

use crate::assets;
use crate::write::write_with_backup;

const GFX_FILE: &str = "interface/modforge_gfx.gfx";

#[derive(Debug, Clone, Copy)]
struct Preset {
    kind: &'static str,
    width: u32,
    height: u32,
    /// Directory inside the mod. `{tag}` is replaced for portraits.
    directory: &'static str,
    needs_tag: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GfxReport {
    pub kind: String,
    pub sprite: String,
    pub width: u32,
    pub height: u32,
    pub written: Vec<String>,
    pub backups: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn convert_gfx(
    asset_root: &Path,
    asset_relative: &str,
    mod_root: &Path,
    kind: &str,
    name: &str,
    tag: Option<&str>,
) -> Result<GfxReport, String> {
    let preset = preset(kind)?;
    let (sprite, stem) = normalize_sprite(name)?;
    let tag = if preset.needs_tag {
        Some(normalize_tag(tag.unwrap_or(""))?)
    } else {
        None
    };

    let clean = assets::sanitize(asset_relative, false)?;
    let source = asset_root.join(&clean);
    if !source.is_file() {
        return Err("Source image not found".into());
    }
    let image = assets::decode_image(&source)?;
    let canvas = fit_inside(&image, preset.width, preset.height);
    let bytes = encode_dds(&canvas);
    let directory = match tag.as_deref() {
        Some(tag) => preset.directory.replace("{tag}", tag),
        None => preset.directory.to_string(),
    };
    let relative = format!("{directory}/{stem}.dds");

    let mut report = GfxReport {
        kind: preset.kind.to_string(),
        sprite: sprite.clone(),
        width: preset.width,
        height: preset.height,
        written: Vec::new(),
        backups: Vec::new(),
        warnings: Vec::new(),
    };
    match write_with_backup(mod_root, &relative, &bytes) {
        Ok(backup) => {
            report.written.push(relative.clone());
            if let Some(backup) = backup {
                report.backups.push(backup);
            }
        }
        Err(err) => return Err(err),
    }

    let texture = relative.clone();
    let gfx_text = read_text_lossy(&mod_root.join(GFX_FILE)).unwrap_or_default();
    let updated = upsert_sprite(&gfx_text, &sprite, &texture);
    match write_with_backup(mod_root, GFX_FILE, updated.as_bytes()) {
        Ok(backup) => {
            report.written.push(GFX_FILE.to_string());
            if let Some(backup) = backup {
                report.backups.push(backup);
            }
        }
        Err(err) => {
            report.warnings.push(format!(
                "DDS was written, but the sprite file was not: {err}"
            ));
        }
    }
    Ok(report)
}

fn preset(kind: &str) -> Result<Preset, String> {
    let preset = match kind.trim().to_ascii_lowercase().as_str() {
        "focus" => Preset {
            kind: "focus",
            width: 96,
            height: 80,
            directory: "gfx/interface/goals",
            needs_tag: false,
        },
        "event" => Preset {
            kind: "event",
            width: 442,
            height: 248,
            directory: "gfx/event_pictures",
            needs_tag: false,
        },
        "portrait" => Preset {
            kind: "portrait",
            width: 156,
            height: 210,
            directory: "gfx/leaders/{tag}",
            needs_tag: true,
        },
        "decision" => Preset {
            kind: "decision",
            width: 64,
            height: 64,
            directory: "gfx/interface/decisions",
            needs_tag: false,
        },
        "idea" => Preset {
            kind: "idea",
            width: 64,
            height: 64,
            directory: "gfx/interface/ideas",
            needs_tag: false,
        },
        other => {
            return Err(format!(
                "Unknown graphic kind '{other}'. Use focus, event, portrait, decision or idea"
            ))
        }
    };
    Ok(preset)
}

fn normalize_sprite(name: &str) -> Result<(String, String), String> {
    let name = name.trim();
    let body = name
        .strip_prefix("GFX_")
        .or_else(|| name.strip_prefix("gfx_"))
        .unwrap_or(name);
    if body.is_empty()
        || !body
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        || body.chars().next().is_some_and(|ch| ch.is_ascii_digit())
    {
        return Err(
            "Sprite name must start with a letter or underscore and contain only A-Z, 0-9 and _"
                .into(),
        );
    }
    let sprite = format!("GFX_{body}");
    let stem = body.to_ascii_lowercase();
    Ok((sprite, stem))
}

fn normalize_tag(tag: &str) -> Result<String, String> {
    let tag = tag.trim().to_ascii_uppercase();
    if !(2..=5).contains(&tag.len())
        || !tag
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
    {
        return Err("Country tag must be 2-5 characters (A-Z, 0-9)".into());
    }
    Ok(tag)
}

fn fit_inside(image: &DynamicImage, width: u32, height: u32) -> RgbaImage {
    let fitted = image.resize(width, height, FilterType::Lanczos3);
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    let x = i64::from(width.saturating_sub(fitted.width()) / 2);
    let y = i64::from(height.saturating_sub(fitted.height()) / 2);
    imageops::overlay(&mut canvas, &fitted, x, y);
    canvas
}

/// Uncompressed A8R8G8B8 DDS. Hearts of Iron IV loads this without a DXT encoder.
pub fn encode_dds(image: &RgbaImage) -> Vec<u8> {
    let width = image.width();
    let height = image.height();
    let pitch = width.saturating_mul(4);
    let mut out = Vec::with_capacity(128 + (pitch as usize) * (height as usize));
    out.extend_from_slice(b"DDS ");
    push_u32(&mut out, 124);
    // caps | height | width | pitch | pixel format | mipmap count
    push_u32(&mut out, 0x0002_100F);
    push_u32(&mut out, height);
    push_u32(&mut out, width);
    push_u32(&mut out, pitch);
    push_u32(&mut out, 0);
    push_u32(&mut out, 1);
    for _ in 0..11 {
        push_u32(&mut out, 0);
    }
    push_u32(&mut out, 32);
    // RGB + alpha
    push_u32(&mut out, 0x41);
    push_u32(&mut out, 0);
    push_u32(&mut out, 32);
    push_u32(&mut out, 0x00FF_0000);
    push_u32(&mut out, 0x0000_FF00);
    push_u32(&mut out, 0x0000_00FF);
    push_u32(&mut out, 0xFF00_0000);
    push_u32(&mut out, 0x1000);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    debug_assert_eq!(out.len(), 128);
    for pixel in image.pixels() {
        out.push(pixel[2]);
        out.push(pixel[1]);
        out.push(pixel[0]);
        out.push(pixel[3]);
    }
    out
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn upsert_sprite(text: &str, sprite: &str, texture: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(str::to_string)
        .collect();
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if !text_has_sprite_types(&lines) {
        if !lines.is_empty() && !lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("spriteTypes = {".into());
        lines.push("}".into());
    }
    if let Some(range) = find_sprite(&lines, sprite) {
        if range.0 == range.1 {
            // Single-line `spriteType = { ... }`: expand it into a block,
            // keeping any extra keys that were declared inline.
            let indent = leading_ws(&lines[range.0]).to_string();
            let inner = format!("{indent}\t");
            let mut block = vec![
                format!("{indent}spriteType = {{"),
                format!("{inner}name = \"{sprite}\""),
                format!("{inner}texturefile = \"{texture}\""),
            ];
            for (key, value) in inline_pairs(code_part(&lines[range.0])) {
                if key != "name" && key != "texturefile" {
                    block.push(format!("{inner}{key} = {value}"));
                }
            }
            block.push(format!("{indent}}}"));
            lines.splice(range.0..=range.0, block);
        } else if let Some(texture_at) = find_texture_line(&lines, range.0, range.1) {
            let indent = leading_ws(&lines[texture_at]);
            lines[texture_at] = format!("{indent}texturefile = \"{texture}\"");
        } else {
            let indent = child_indent(&lines, range.0, range.1);
            lines.insert(range.1, format!("{indent}texturefile = \"{texture}\""));
        }
    } else if let Some(close) = sprite_types_close(&lines) {
        let indent = child_indent_for_insert(&lines, close);
        let inner = format!("{indent}\t");
        let block = [
            format!("{indent}spriteType = {{"),
            format!("{inner}name = \"{sprite}\""),
            format!("{inner}texturefile = \"{texture}\""),
            format!("{indent}}}"),
        ];
        for (offset, line) in block.into_iter().enumerate() {
            lines.insert(close + offset, line);
        }
    }
    let mut out = lines.join(eol);
    out.push_str(eol);
    out
}

fn text_has_sprite_types(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        assignment(code_part(line))
            .map(|(key, rest)| key == "spriteTypes" && rest.contains('{'))
            .unwrap_or(false)
    })
}

fn find_sprite(lines: &[String], sprite: &str) -> Option<(usize, usize)> {
    let mut index = 0;
    while index < lines.len() {
        let code = code_part(&lines[index]);
        if let Some((key, rest)) = assignment(code) {
            if key == "spriteType" && rest.contains('{') {
                let close = block_end(lines, index)?;
                if sprite_name(lines, index, close).as_deref() == Some(sprite) {
                    return Some((index, close));
                }
                index = close + 1;
                continue;
            }
        }
        index += 1;
    }
    None
}

fn sprite_name(lines: &[String], open: usize, close: usize) -> Option<String> {
    if open == close {
        return inline_pairs(code_part(&lines[open]))
            .into_iter()
            .find(|(key, _)| key == "name")
            .map(|(_, value)| unquote(&value).to_string());
    }
    let mut depth = 0i32;
    for line in lines.iter().take(close).skip(open + 1) {
        let code = code_part(line);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "name" {
                    return Some(unquote(rest).to_string());
                }
            }
        }
        depth += brace_delta(code);
    }
    None
}

fn find_texture_line(lines: &[String], open: usize, close: usize) -> Option<usize> {
    let mut depth = 0i32;
    for index in (open + 1)..close {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((key, _)) = assignment(code) {
                if key == "texturefile" {
                    return Some(index);
                }
            }
        }
        depth += brace_delta(code);
    }
    None
}

fn sprite_types_close(lines: &[String]) -> Option<usize> {
    let mut depth = 0i32;
    for (index, line) in lines.iter().enumerate() {
        let code = code_part(line);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "spriteTypes" && rest.contains('{') {
                    return block_end(lines, index);
                }
            }
        }
        depth += brace_delta(code);
    }
    None
}

fn child_indent(lines: &[String], open: usize, close: usize) -> String {
    for line in lines.iter().take(close).skip(open + 1) {
        if line.trim().is_empty() {
            continue;
        }
        return leading_ws(line).to_string();
    }
    "\t".into()
}

fn child_indent_for_insert(lines: &[String], close: usize) -> String {
    if close == 0 {
        return "\t".into();
    }
    for line in lines.iter().take(close).rev() {
        if line.trim().is_empty() {
            continue;
        }
        let ws = leading_ws(line);
        if !ws.is_empty() {
            return ws.to_string();
        }
    }
    "\t".into()
}

/// Extracts `key = value` pairs from a single-line block body
/// (`spriteType = { name = "X" texturefile = "y" }`). Values keep their
/// original quoting so they can be re-emitted verbatim.
fn inline_pairs(code: &str) -> Vec<(String, String)> {
    let Some(start) = code.find('{') else {
        return Vec::new();
    };
    let Some(end) = code.rfind('}') else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    let body = &code[start + 1..end];
    let chars: Vec<char> = body.chars().collect();
    let mut pairs = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let key_start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let key: String = chars[key_start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' || key.is_empty() {
            break;
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && chars[i] == '"' {
            value.push('"');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                value.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                value.push('"');
                i += 1;
            }
        } else {
            while i < chars.len() && !chars[i].is_whitespace() {
                value.push(chars[i]);
                i += 1;
            }
        }
        if !value.is_empty() {
            pairs.push((key, value));
        }
    }
    pairs
}

fn unquote(value: &str) -> &str {
    value.trim().trim_matches('"')
}

fn leading_ws(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace())
        .map(|(index, _)| index)
        .unwrap_or(line.len());
    &line[..end]
}

fn code_part(line: &str) -> &str {
    let mut in_quote = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quote && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if ch == '#' && !in_quote {
            return &line[..index];
        }
    }
    line
}

fn assignment(code: &str) -> Option<(&str, &str)> {
    let trimmed = code.trim();
    let index = trimmed.find('=')?;
    let key = trimmed[..index].trim();
    if key.is_empty() || key.contains('{') {
        return None;
    }
    Some((key, trimmed[index + 1..].trim()))
}

fn brace_delta(code: &str) -> i32 {
    let mut in_quote = false;
    let mut delta = 0i32;
    for ch in code.chars() {
        match ch {
            '"' => in_quote = !in_quote,
            '{' if !in_quote => delta += 1,
            '}' if !in_quote => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn block_end(lines: &[String], open: usize) -> Option<usize> {
    let mut depth = brace_delta(code_part(&lines[open]));
    if depth <= 0 {
        return Some(open);
    }
    for (offset, line) in lines.iter().enumerate().skip(open + 1) {
        depth += brace_delta(code_part(line));
        if depth == 0 {
            return Some(offset);
        }
        if depth < 0 {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "modforge-gfx-export-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn normalizes_sprite_names() {
        assert_eq!(
            normalize_sprite("focus_example").unwrap(),
            ("GFX_focus_example".into(), "focus_example".into())
        );
        assert_eq!(
            normalize_sprite("GFX_Event_Pic").unwrap(),
            ("GFX_Event_Pic".into(), "event_pic".into())
        );
        assert!(normalize_sprite("1bad").is_err());
        assert!(normalize_sprite("has space").is_err());
        assert!(normalize_sprite("GFX_").is_err());
    }

    /// Decodes the uncompressed A8R8G8B8 DDS written by `encode_dds`.
    /// The `image` crate only decodes DXT-compressed DDS, so tests parse
    /// the header and BGRA payload directly.
    fn decode_dds(bytes: &[u8]) -> RgbaImage {
        assert!(bytes.starts_with(b"DDS "));
        let field =
            |offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        assert_eq!(field(4), 124, "unexpected DDS header size");
        let height = field(12);
        let width = field(16);
        assert_eq!(field(88), 32, "expected 32-bit DDS");
        let pixels = &bytes[128..];
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        let mut image = RgbaImage::new(width, height);
        for (index, px) in pixels.chunks_exact(4).enumerate() {
            image.put_pixel(
                index as u32 % width,
                index as u32 / width,
                Rgba([px[2], px[1], px[0], px[3]]),
            );
        }
        image
    }

    #[test]
    fn encodes_dds_roundtrip() {
        let image = RgbaImage::from_pixel(4, 2, Rgba([10, 20, 30, 255]));
        let bytes = encode_dds(&image);
        let decoded = decode_dds(&bytes);
        assert_eq!(decoded.dimensions(), (4, 2));
        assert_eq!(decoded.get_pixel(0, 0).0, [10, 20, 30, 255]);
    }

    #[test]
    fn upserts_without_duplicating_sprite() {
        let first = upsert_sprite("", "GFX_focus_a", "gfx/interface/goals/focus_a.dds");
        assert_eq!(first.matches("spriteType = {").count(), 1);
        assert!(first.contains("name = \"GFX_focus_a\""));
        let second = upsert_sprite(&first, "GFX_focus_a", "gfx/interface/goals/other.dds");
        assert_eq!(second.matches("spriteType = {").count(), 1);
        assert!(second.contains("texturefile = \"gfx/interface/goals/other.dds\""));
        assert!(!second.contains("focus_a.dds"));
        let third = upsert_sprite(&second, "GFX_focus_b", "gfx/interface/goals/focus_b.dds");
        assert_eq!(third.matches("name = ").count(), 2);
    }

    #[test]
    fn upserts_single_line_sprite_type() {
        let text = "spriteTypes = {\n\tspriteType = { name = \"GFX_old\" texturefile = \"gfx/old.dds\" }\n}\n";
        let updated = upsert_sprite(text, "GFX_old", "gfx/new.dds");
        assert_eq!(updated.matches("spriteType = {").count(), 1);
        assert!(updated.contains("name = \"GFX_old\""));
        assert!(updated.contains("texturefile = \"gfx/new.dds\""));
        assert!(!updated.contains("gfx/old.dds"));
    }

    #[test]
    fn writes_focus_dds_and_sprite() {
        let dir = temp_dir("focus");
        let assets_root = dir.join("assets");
        let mod_root = dir.join("mod");
        fs::create_dir_all(&assets_root).unwrap();
        fs::create_dir_all(&mod_root).unwrap();
        image::RgbaImage::from_pixel(40, 40, Rgba([200, 10, 10, 255]))
            .save(assets_root.join("icon.png"))
            .unwrap();

        let report = convert_gfx(
            &assets_root,
            "icon.png",
            &mod_root,
            "focus",
            "focus_demo",
            None,
        )
        .unwrap();
        assert_eq!(report.sprite, "GFX_focus_demo");
        assert_eq!(report.width, 96);
        assert_eq!(report.height, 80);
        let dds = decode_dds(&fs::read(mod_root.join(&report.written[0])).unwrap());
        assert_eq!(dds.dimensions(), (96, 80));
        assert_eq!(dds.get_pixel(48, 40).0[0], 200);
        let gfx = fs::read_to_string(mod_root.join(GFX_FILE)).unwrap();
        assert!(gfx.contains("GFX_focus_demo"));
        assert!(gfx.contains("gfx/interface/goals/focus_demo.dds"));

        fs::write(mod_root.join(&report.written[0]), b"old").unwrap();
        let again = convert_gfx(
            &assets_root,
            "icon.png",
            &mod_root,
            "focus",
            "GFX_focus_demo",
            None,
        )
        .unwrap();
        assert_eq!(again.backups.len(), 2);
        assert_eq!(again.written[0], "gfx/interface/goals/focus_demo.dds");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn portrait_requires_a_tag() {
        let dir = temp_dir("portrait");
        let assets_root = dir.join("assets");
        fs::create_dir_all(&assets_root).unwrap();
        image::RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]))
            .save(assets_root.join("face.png"))
            .unwrap();
        assert!(convert_gfx(
            &assets_root,
            "face.png",
            &dir.join("mod"),
            "portrait",
            "portrait_leader",
            None,
        )
        .is_err());
        fs::create_dir_all(dir.join("mod")).unwrap();
        let report = convert_gfx(
            &assets_root,
            "face.png",
            &dir.join("mod"),
            "portrait",
            "portrait_leader",
            Some("ger"),
        )
        .unwrap();
        assert_eq!(report.written[0], "gfx/leaders/GER/portrait_leader.dds");
        fs::remove_dir_all(&dir).ok();
    }
}
