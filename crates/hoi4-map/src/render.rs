//! Map rendering: political / state / terrain PNGs plus a province-ID PNG.

use std::collections::HashMap;
use std::io::Cursor;

use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};

pub const OCEAN: [u8; 3] = [41, 60, 88];
pub const UNASSIGNED: [u8; 3] = [78, 82, 92];
const SEA: [u8; 3] = [36, 54, 82];
const LAKE: [u8; 3] = [48, 92, 130];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Political,
    States,
    Terrain,
}

impl Mode {
    pub fn parse(value: &str) -> Option<Mode> {
        match value {
            "political" => Some(Mode::Political),
            "states" => Some(Mode::States),
            "terrain" => Some(Mode::Terrain),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Mode::Political => "political",
            Mode::States => "states",
            Mode::Terrain => "terrain",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderKind {
    None,
    Province,
    State,
}

pub struct MapRender<'a> {
    pub width: u32,
    pub height: u32,
    pub grid: &'a [u32],
    pub colors: &'a HashMap<u32, [u8; 3]>,
    pub state_of_province: &'a [u32],
    pub border: BorderKind,
}

pub fn render_png(input: &MapRender<'_>) -> Result<Vec<u8>, String> {
    let width = input.width as usize;
    let height = input.height as usize;
    if input.grid.len() < width * height {
        return Err("Province grid is smaller than the map".into());
    }

    let mut buffer = vec![0u8; width * height * 4];
    for (index, &province) in input.grid.iter().take(width * height).enumerate() {
        let color = input.colors.get(&province).copied().unwrap_or(OCEAN);
        let base = index * 4;
        buffer[base] = color[0];
        buffer[base + 1] = color[1];
        buffer[base + 2] = color[2];
        buffer[base + 3] = 255;
    }

    if input.border != BorderKind::None {
        apply_borders(&mut buffer, input);
    }

    encode(width as u32, height as u32, buffer)
}

fn key_of(province: u32, input: &MapRender<'_>) -> u32 {
    match input.border {
        BorderKind::State => input
            .state_of_province
            .get(province as usize)
            .copied()
            .unwrap_or(0),
        _ => province,
    }
}

fn apply_borders(buffer: &mut [u8], input: &MapRender<'_>) {
    let width = input.width as usize;
    let height = input.height as usize;
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let province = input.grid[index];
            if province == 0 {
                continue;
            }
            let key = key_of(province, input);
            let mut edge = false;
            if x + 1 < width {
                let right = input.grid[index + 1];
                let right_key = key_of(right, input);
                if right != 0 && right_key != 0 && right_key != key {
                    edge = true;
                }
            }
            if !edge && y + 1 < height {
                let below = input.grid[index + width];
                let below_key = key_of(below, input);
                if below != 0 && below_key != 0 && below_key != key {
                    edge = true;
                }
            }
            if edge {
                let base = index * 4;
                for channel in 0..3 {
                    let value = buffer[base + channel] as f32;
                    buffer[base + channel] = (value * 0.45).max(18.0) as u8;
                }
            }
        }
    }
}

pub fn render_ids_png(width: u32, height: u32, grid: &[u32]) -> Result<Vec<u8>, String> {
    let pixels = width as usize * height as usize;
    if grid.len() < pixels {
        return Err("Province grid is smaller than the map".into());
    }
    let mut buffer = vec![0u8; pixels * 4];
    for index in 0..pixels {
        let id = grid[index];
        let base = index * 4;
        buffer[base] = (id >> 16) as u8;
        buffer[base + 1] = (id >> 8) as u8;
        buffer[base + 2] = id as u8;
        buffer[base + 3] = 255;
    }
    encode(width, height, buffer)
}

fn encode(width: u32, height: u32, buffer: Vec<u8>) -> Result<Vec<u8>, String> {
    let image: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(width, height, buffer)
        .ok_or_else(|| "Could not create the image buffer".to_string())?;
    let mut cursor = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image)
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|err| format!("PNG encoding failed: {err}"))?;
    Ok(cursor.into_inner())
}

pub fn terrain_color(terrain: &str, kind: &str) -> [u8; 3] {
    match kind.to_ascii_lowercase().as_str() {
        "sea" | "ocean" => return SEA,
        "lake" => return LAKE,
        _ => {}
    }
    match terrain.to_ascii_lowercase().as_str() {
        "forest" => [64, 104, 62],
        "hills" => [116, 110, 66],
        "mountain" => [122, 108, 92],
        "desert" => [196, 176, 118],
        "plains" => [110, 138, 84],
        "marsh" => [78, 116, 104],
        "urban" => [128, 124, 120],
        "jungle" => [52, 100, 60],
        "swamp" => [86, 106, 84],
        "ocean" => SEA,
        "" => UNASSIGNED,
        _ => [98, 122, 84],
    }
}

pub fn state_color(id: u32) -> [u8; 3] {
    let hue = (id as f32 * 137.508) % 360.0;
    hsv(hue, 0.52, 0.82)
}

fn hsv(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let c = value * saturation;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match hue {
        _ if hue < 60.0 => (c, x, 0.0),
        _ if hue < 120.0 => (x, c, 0.0),
        _ if hue < 180.0 => (0.0, c, x),
        _ if hue < 240.0 => (0.0, x, c),
        _ if hue < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    ]
}
