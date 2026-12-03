use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use horizon_registry::{BlockStateId, Registry};
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use thiserror::Error;
use zip::ZipArchive;

/// Standard 16x16 vanilla block tile size.
pub const TILE_SIZE: u32 = 16;

#[derive(Debug, Error)]
pub enum AtlasError {
    #[error("I/O error while reading resource pack: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("PNG decode error: {0}")]
    Image(#[from] image::ImageError),
}

/// Normalized UV rectangle `[u0, v0, u1, v1]` inside the packed texture atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

#[derive(Debug, Deserialize)]
struct VanillaModelJson {
    #[serde(default)]
    textures: HashMap<String, String>,
}

/// Packed RGBA8 block texture atlas (capped at 2048x2048 for OpenGL 3.1 / Intel HD 3000 safety).
pub struct TextureAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    uv_by_name: HashMap<String, UvRect>,
    fallback_uv: UvRect,
}

impl TextureAtlas {
    /// Builds a fallback procedural atlas with distinct 16x16 tiles for core 1.16.5 blocks.
    pub fn builtin_fallback() -> Self {
        let mut tiles: Vec<(String, RgbaImage)> = Vec::new();
        let presets: &[(&str, [u8; 4])] = &[
            ("missing", [248, 0, 248, 255]),
            ("stone", [125, 125, 125, 255]),
            ("grass_block", [95, 159, 53, 255]),
            ("dirt", [134, 96, 67, 255]),
            ("cobblestone", [110, 110, 110, 255]),
            ("oak_planks", [162, 130, 78, 255]),
            ("bedrock", [60, 60, 60, 255]),
            ("water", [48, 98, 210, 200]),
            ("lava", [235, 92, 24, 255]),
            ("sand", [219, 207, 163, 255]),
            ("ice", [145, 183, 253, 220]),
            ("packed_ice", [141, 180, 250, 255]),
            ("blue_ice", [116, 167, 253, 255]),
            ("slime_block", [111, 192, 91, 220]),
            ("soul_sand", [81, 62, 50, 255]),
            ("glowstone", [249, 212, 118, 255]),
            ("honey_block", [242, 179, 43, 230]),
            ("oak_slab", [162, 130, 78, 255]),
            ("ladder", [143, 110, 60, 255]),
        ];

        for &(name, rgba) in presets {
            tiles.push((name.to_owned(), make_bordered_tile(rgba)));
        }

        Self::pack_tiles(tiles)
    }

    /// Loads `assets/minecraft/textures/block/*.png` and model texture mappings from a 1.16.5 `.zip` resource pack.
    pub fn load_from_zip(zip_path: impl AsRef<Path>) -> Result<Self, AtlasError> {
        let file = File::open(zip_path)?;
        let mut archive = ZipArchive::new(file)?;
        let mut tiles: HashMap<String, RgbaImage> = HashMap::new();
        let mut model_aliases: HashMap<String, String> = HashMap::new();

        tiles.insert("missing".to_owned(), make_bordered_tile([248, 0, 248, 255]));

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_owned();

            if let Some(stem) = name
                .strip_prefix("assets/minecraft/textures/block/")
                .and_then(|s| s.strip_suffix(".png"))
            {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let rgba = img.to_rgba8();
                    let tile = if rgba.width() == TILE_SIZE && rgba.height() == TILE_SIZE {
                        rgba
                    } else {
                        image::imageops::resize(
                            &rgba,
                            TILE_SIZE,
                            TILE_SIZE,
                            image::imageops::FilterType::Nearest,
                        )
                    };
                    tiles.insert(stem.to_owned(), tile);
                }
            } else if let Some(model_name) = name
                .strip_prefix("assets/minecraft/models/block/")
                .and_then(|s| s.strip_suffix(".json"))
            {
                let mut text = String::new();
                if entry.read_to_string(&mut text).is_ok() {
                    if let Ok(parsed) = serde_json::from_str::<VanillaModelJson>(&text) {
                        if let Some(tex) = parsed
                            .textures
                            .get("all")
                            .or_else(|| parsed.textures.get("top"))
                            .or_else(|| parsed.textures.get("side"))
                        {
                            let clean = tex
                                .trim_start_matches("minecraft:")
                                .trim_start_matches("block/");
                            model_aliases.insert(model_name.to_owned(), clean.to_owned());
                        }
                    }
                }
            }
        }

        // Apply model texture aliases when direct block-name PNG is absent
        for (block_name, target_tex) in model_aliases {
            if !tiles.contains_key(&block_name) {
                if let Some(img) = tiles.get(&target_tex).cloned() {
                    tiles.insert(block_name, img);
                }
            }
        }

        let mut ordered: Vec<(String, RgbaImage)> = tiles.into_iter().collect();
        ordered.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Self::pack_tiles(ordered))
    }

    fn pack_tiles(tiles: Vec<(String, RgbaImage)>) -> Self {
        let count = tiles.len().max(1) as u32;
        let cols = (count as f32).sqrt().ceil() as u32;
        let dim_tiles = cols.next_power_of_two().max(1);
        let atlas_dim = (dim_tiles * TILE_SIZE).min(2048);
        let tiles_per_row = (atlas_dim / TILE_SIZE).max(1);

        let mut canvas = RgbaImage::new(atlas_dim, atlas_dim);
        let mut uv_by_name = HashMap::new();

        for (idx, (name, img)) in tiles.into_iter().enumerate() {
            let tx = (idx as u32) % tiles_per_row;
            let ty = (idx as u32) / tiles_per_row;
            if ty >= tiles_per_row {
                break;
            }
            let px = tx * TILE_SIZE;
            let py = ty * TILE_SIZE;
            image::imageops::replace(&mut canvas, &img, px as i64, py as i64);

            let inv = 1.0 / atlas_dim as f32;
            uv_by_name.insert(
                name,
                UvRect {
                    u0: px as f32 * inv,
                    v0: py as f32 * inv,
                    u1: (px + TILE_SIZE) as f32 * inv,
                    v1: (py + TILE_SIZE) as f32 * inv,
                },
            );
        }

        let fallback_uv = uv_by_name.get("missing").copied().unwrap_or(UvRect {
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
        });

        Self {
            width: atlas_dim,
            height: atlas_dim,
            pixels: canvas.into_raw(),
            uv_by_name,
            fallback_uv,
        }
    }

    /// Resolves the UV tile for a 1.16.5 `BlockStateId`.
    #[inline]
    pub fn uv_for_block_state(&self, state: BlockStateId, registry: &Registry) -> UvRect {
        if let Some(entry) = registry.block_state(state) {
            let short = entry
                .block_name
                .strip_prefix("minecraft:")
                .unwrap_or(&entry.block_name);
            if let Some(&uv) = self.uv_by_name.get(short) {
                return uv;
            }
        }
        self.fallback_uv
    }
}

fn make_bordered_tile(rgba: [u8; 4]) -> RgbaImage {
    let mut img = RgbaImage::new(TILE_SIZE, TILE_SIZE);
    let border = [
        rgba[0].saturating_sub(18),
        rgba[1].saturating_sub(18),
        rgba[2].saturating_sub(18),
        rgba[3],
    ];
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let is_edge = x == 0 || y == 0 || x == TILE_SIZE - 1 || y == TILE_SIZE - 1;
            img.put_pixel(x, y, Rgba(if is_edge { border } else { rgba }));
        }
    }
    img
}
