//! Flag conversion: one source image -> three HOI4 flag sizes as TGA.

use std::io::Cursor;
use std::path::Path;

use image::imageops::FilterType;
use image::ImageFormat;
use serde::Serialize;

use crate::assets;
use crate::write::write_with_backup;

/// Folder suffix ("" = gfx/flags), width and height.
pub const FLAG_SIZES: [(&str, u32, u32); 3] = [("", 82, 52), ("medium", 41, 26), ("small", 10, 7)];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagReport {
    pub tag: String,
    pub written: Vec<String>,
    pub backups: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn validate_tag(tag: &str) -> Result<String, String> {
    let tag = tag.trim().to_ascii_uppercase();
    if !(2..=5).contains(&tag.len()) {
        return Err("Country tag must be 2-5 characters".into());
    }
    if !tag
        .chars()
        .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
    {
        return Err("Country tag may contain only A-Z and 0-9".into());
    }
    Ok(tag)
}

pub fn target_relatives(tag: &str) -> Vec<String> {
    FLAG_SIZES
        .iter()
        .map(|(folder, _, _)| {
            if folder.is_empty() {
                format!("gfx/flags/{tag}.tga")
            } else {
                format!("gfx/flags/{folder}/{tag}.tga")
            }
        })
        .collect()
}

pub fn convert_flag(
    asset_root: &Path,
    asset_relative: &str,
    mod_root: &Path,
    tag: &str,
) -> Result<FlagReport, String> {
    let tag = validate_tag(tag)?;
    convert_flag_stem(asset_root, asset_relative, mod_root, &tag)
}

pub fn convert_ideology_flag(
    asset_root: &Path,
    asset_relative: &str,
    mod_root: &Path,
    tag: &str,
    ideology: &str,
) -> Result<FlagReport, String> {
    let tag = validate_tag(tag)?;
    let ideology = ideology.trim();
    if ideology.is_empty()
        || ideology.len() > 64
        || !ideology
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))
    {
        return Err("Ideology id contains unsupported filename characters".into());
    }
    let stem = format!("{tag}_{ideology}");
    convert_flag_stem(asset_root, asset_relative, mod_root, &stem)
}

fn convert_flag_stem(
    asset_root: &Path,
    asset_relative: &str,
    mod_root: &Path,
    stem: &str,
) -> Result<FlagReport, String> {
    let clean = assets::sanitize(asset_relative, false)?;
    let source = asset_root.join(&clean);
    if !source.is_file() {
        return Err("Source image not found".into());
    }
    let image = assets::decode_image(&source)?;

    let mut report = FlagReport {
        tag: stem.to_string(),
        ..FlagReport::default()
    };
    for (folder, width, height) in FLAG_SIZES {
        let resized = image
            .resize_exact(width, height, FilterType::Lanczos3)
            .to_rgba8();
        let mut cursor = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(resized)
            .write_to(&mut cursor, ImageFormat::Tga)
            .map_err(|err| format!("Cannot encode {width}x{height} flag: {err}"))?;
        let relative = if folder.is_empty() {
            format!("gfx/flags/{stem}.tga")
        } else {
            format!("gfx/flags/{folder}/{stem}.tga")
        };
        match write_with_backup(mod_root, &relative, &cursor.into_inner()) {
            Ok(backup) => {
                report.written.push(relative);
                if let Some(backup) = backup {
                    report.backups.push(backup);
                }
            }
            Err(err) => report.warnings.push(err),
        }
    }
    if report.written.is_empty() {
        return Err(report
            .warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "No flag files were written".to_string()));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "modforge-flags-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn validates_tags() {
        assert_eq!(validate_tag(" ger ").unwrap(), "GER");
        assert!(validate_tag("G").is_err());
        assert!(validate_tag("TOOLONG").is_err());
        assert!(validate_tag("G-R").is_err());
        assert!(validate_tag("ГЕР").is_err());
    }

    #[test]
    fn writes_three_flag_sizes() {
        let dir = temp_dir("sizes");
        let assets_root = dir.join("assets");
        let mod_root = dir.join("mod");
        fs::create_dir_all(&assets_root).unwrap();
        fs::create_dir_all(&mod_root).unwrap();
        image::RgbaImage::from_pixel(160, 100, image::Rgba([10, 80, 200, 255]))
            .save(assets_root.join("flag.png"))
            .unwrap();

        let report = convert_flag(&assets_root, "flag.png", &mod_root, "ger").unwrap();
        assert_eq!(report.tag, "GER");
        assert_eq!(
            report.written,
            vec![
                "gfx/flags/GER.tga",
                "gfx/flags/medium/GER.tga",
                "gfx/flags/small/GER.tga"
            ]
        );
        assert!(report.backups.is_empty());

        for (relative, width, height) in [
            ("gfx/flags/GER.tga", 82u32, 52u32),
            ("gfx/flags/medium/GER.tga", 41, 26),
            ("gfx/flags/small/GER.tga", 10, 7),
        ] {
            let image = image::ImageReader::open(mod_root.join(relative))
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .decode()
                .unwrap();
            assert_eq!(
                (image.width(), image.height()),
                (width, height),
                "{relative}"
            );
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn backs_up_existing_flags() {
        let dir = temp_dir("backup");
        let assets_root = dir.join("assets");
        let mod_root = dir.join("mod");
        fs::create_dir_all(&assets_root).unwrap();
        let target = mod_root.join("gfx/flags/GER.tga");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"old-flag").unwrap();
        image::RgbaImage::from_pixel(82, 52, image::Rgba([1, 2, 3, 255]))
            .save(assets_root.join("flag.png"))
            .unwrap();

        let report = convert_flag(&assets_root, "flag.png", &mod_root, "GER").unwrap();
        assert_eq!(report.backups.len(), 1);
        let backup = PathBuf::from(&report.backups[0]);
        assert_eq!(fs::read(&backup).unwrap(), b"old-flag");
        assert_ne!(fs::read(&target).unwrap(), b"old-flag");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_missing_source() {
        let dir = temp_dir("missing");
        let mod_root = dir.join("mod");
        fs::create_dir_all(&mod_root).unwrap();
        assert!(convert_flag(&dir, "nope.png", &mod_root, "GER").is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
