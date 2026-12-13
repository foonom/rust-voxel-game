//! Procedural pixel-art block atlas and the shared world materials.
//!
//! Everything is generated at startup so the game needs no external art files.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, TextureAtlasLayout};
use bevy::math::UVec2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::block::{ATLAS_COLS, ATLAS_ROWS, TILE_SIZE, tiles};
use crate::noise::hash01;

#[derive(Resource, Clone)]
pub struct BlockAssets {
    pub atlas: Handle<Image>,
    pub atlas_layout: Handle<TextureAtlasLayout>,
    pub opaque_material: Handle<StandardMaterial>,
    pub water_material: Handle<StandardMaterial>,
}

/// Create the atlas texture, the atlas layout and the two chunk materials.
pub fn create_block_assets(
    images: &mut Assets<Image>,
    layouts: &mut Assets<TextureAtlasLayout>,
    materials: &mut Assets<StandardMaterial>,
) -> BlockAssets {
    let atlas = images.add(build_atlas());
    let atlas_layout = layouts.add(TextureAtlasLayout::from_grid(
        UVec2::splat(TILE_SIZE),
        ATLAS_COLS,
        ATLAS_ROWS,
        None,
        None,
    ));

    let opaque_material = materials.add(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
        base_color: Color::WHITE,
        perceptual_roughness: 0.92,
        metallic: 0.0,
        reflectance: 0.0,
        ..default()
    });

    let water_material = materials.add(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.66),
        perceptual_roughness: 0.18,
        metallic: 0.0,
        reflectance: 0.25,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        double_sided: true,
        ..default()
    });

    BlockAssets {
        atlas,
        atlas_layout,
        opaque_material,
        water_material,
    }
}

type Rgba = [u8; 4];

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r, g, b, 255]
}

fn shade(color: Rgba, delta: i16) -> Rgba {
    let channel = |value: u8| (value as i16 + delta).clamp(0, 255) as u8;
    [
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        color[3],
    ]
}

fn build_atlas() -> Image {
    let width = ATLAS_COLS * TILE_SIZE;
    let height = ATLAS_ROWS * TILE_SIZE;
    let mut data = vec![0u8; (width * height * 4) as usize];

    for tile in 0..(ATLAS_COLS * ATLAS_ROWS) as u16 {
        let painter = paint_tile(tile);
        let col = (tile as u32 % ATLAS_COLS) * TILE_SIZE;
        let row = (tile as u32 / ATLAS_COLS) * TILE_SIZE;
        for y in 0..TILE_SIZE {
            for x in 0..TILE_SIZE {
                let source = painter.get(x as i32, y as i32);
                let index = (((row + y) * width + col + x) * 4) as usize;
                data[index..index + 4].copy_from_slice(&source);
            }
        }
    }

    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

struct Painter {
    pixels: [Rgba; 256],
    seed: u32,
}

impl Painter {
    fn new(seed: u32) -> Self {
        Self {
            pixels: [[0, 0, 0, 0]; 256],
            seed,
        }
    }

    #[inline]
    fn hash(&self, x: i32, y: i32, salt: u32) -> f32 {
        hash01(self.seed ^ salt, x, y, 0)
    }

    #[inline]
    fn index(x: i32, y: i32) -> usize {
        (y as usize) * 16 + x as usize
    }

    #[inline]
    fn get(&self, x: i32, y: i32) -> Rgba {
        if !(0..16).contains(&x) || !(0..16).contains(&y) {
            return [0, 0, 0, 0];
        }
        self.pixels[Self::index(x, y)]
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, color: Rgba) {
        if (0..16).contains(&x) && (0..16).contains(&y) {
            self.pixels[Self::index(x, y)] = color;
        }
    }

    fn fill(&mut self, color: Rgba) {
        self.pixels = [color; 256];
    }

    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Rgba) {
        for py in y..y + height {
            for px in x..x + width {
                self.put(px, py, color);
            }
        }
    }

    /// Add deterministic light and dark speckles over the whole tile.
    fn speckle(&mut self, base: Rgba, amount: f32, salt: u32) {
        for y in 0..16 {
            for x in 0..16 {
                let value = self.hash(x, y, salt);
                if value < amount * 0.5 {
                    self.put(x, y, shade(base, -12));
                } else if value > 1.0 - amount * 0.5 {
                    self.put(x, y, shade(base, 10));
                }
            }
        }
    }

    fn splotch(&mut self, cx: i32, cy: i32, radius: i32, color: Rgba, salt: u32) {
        for y in cy - radius - 1..=cy + radius + 1 {
            for x in cx - radius - 1..=cx + radius + 1 {
                let dx = x - cx;
                let dy = y - cy;
                let dist = (dx * dx + dy * dy) as f32;
                let wobble = self.hash(x, y, salt) * 1.8;
                if dist <= (radius * radius) as f32 + wobble {
                    self.put(x, y, color);
                }
            }
        }
    }

    fn bevel_rect(&mut self, x: i32, y: i32, width: i32, height: i32, base: Rgba) {
        self.rect(x, y, width, height, base);
        for px in x..x + width {
            self.put(px, y, shade(base, 16));
            self.put(px, y + height - 1, shade(base, -18));
        }
        for py in y..y + height {
            self.put(x, py, shade(base, 10));
            self.put(x + width - 1, py, shade(base, -12));
        }
    }
}

const GRASS: Rgba = rgb(92, 148, 60);
const GRASS_DARK: Rgba = rgb(70, 122, 45);
const DIRT: Rgba = rgb(134, 96, 66);
const STONE: Rgba = rgb(126, 126, 130);
const SNOW: Rgba = rgb(234, 242, 250);
const WOOD: Rgba = rgb(112, 82, 51);
const LEAF: Rgba = rgb(56, 108, 44);

fn paint_tile(tile: u16) -> Painter {
    let mut p = Painter::new(0x9E37_79B9 ^ (tile as u32).wrapping_mul(0x85EB_CA6B));
    match tile {
        tiles::GRASS_TOP => paint_grass_top(&mut p),
        tiles::GRASS_SIDE => paint_grass_side(&mut p, GRASS),
        tiles::DIRT => paint_dirt(&mut p),
        tiles::STONE => paint_stone(&mut p),
        tiles::COBBLESTONE => paint_cobblestone(&mut p),
        tiles::SAND => paint_sand(&mut p),
        tiles::SANDSTONE => paint_sandstone(&mut p),
        tiles::SNOW => paint_snow(&mut p),
        tiles::SNOWY_GRASS_SIDE => paint_grass_side(&mut p, SNOW),
        tiles::LOG_SIDE => paint_log_side(&mut p),
        tiles::LOG_TOP => paint_log_top(&mut p),
        tiles::LEAVES => paint_leaves(&mut p),
        tiles::PLANKS => paint_planks(&mut p),
        tiles::BEDROCK => paint_bedrock(&mut p),
        tiles::WATER => paint_water(&mut p),
        tiles::COAL_ORE => paint_ore(&mut p, rgb(40, 40, 44), rgb(82, 82, 88)),
        tiles::IRON_ORE => paint_ore(&mut p, rgb(184, 148, 105), rgb(220, 190, 150)),
        tiles::CACTUS_SIDE => paint_cactus_side(&mut p),
        tiles::CACTUS_TOP => paint_cactus_top(&mut p),
        tiles::BRICK => paint_brick(&mut p),
        tiles::GRAVEL => paint_gravel(&mut p),
        _ => p.fill([0, 0, 0, 0]),
    }
    p
}

fn paint_grass_top(p: &mut Painter) {
    p.fill(GRASS);
    p.speckle(GRASS, 0.5, 0x1001);
    // A few short blades.
    for i in 0..10 {
        let x = (p.hash(i, 0, 0x1002) * 15.0) as i32;
        let y = (p.hash(i, 1, 0x1003) * 14.0) as i32;
        p.put(x, y, shade(GRASS, 20));
        p.put(x, y + 1, shade(GRASS_DARK, 4));
    }
}

fn paint_grass_side(p: &mut Painter, cap: Rgba) {
    paint_dirt(p);
    for x in 0..16 {
        let depth = 3 + (p.hash(x, 0, 0x2002) * 3.0) as i32;
        for y in 0..depth {
            let tint = if y == 0 { 14 } else { 0 };
            p.put(x, y, shade(cap, tint));
        }
        p.put(x, depth, shade(cap, -24));
    }
}

fn paint_dirt(p: &mut Painter) {
    p.fill(DIRT);
    p.speckle(DIRT, 0.65, 0x3001);
    for i in 0..7 {
        let x = (p.hash(i, 3, 0x3002) * 15.0) as i32;
        let y = (p.hash(i, 4, 0x3003) * 15.0) as i32;
        p.put(x, y, shade(DIRT, -20));
    }
}

fn paint_stone(p: &mut Painter) {
    p.fill(STONE);
    p.speckle(STONE, 0.75, 0x4001);
    // Small cracks.
    for i in 0..4 {
        let x = 2 + (p.hash(i, 5, 0x4002) * 11.0) as i32;
        let y = 2 + (p.hash(i, 6, 0x4003) * 11.0) as i32;
        p.put(x, y, shade(STONE, -28));
        p.put(x + 1, y + 1, shade(STONE, -22));
        p.put(x + 1, y, shade(STONE, -16));
    }
}

fn paint_cobblestone(p: &mut Painter) {
    let mortar = rgb(68, 68, 72);
    p.fill(mortar);
    let stones = [
        (1, 1, 6, 5),
        (9, 1, 6, 7),
        (1, 8, 4, 6),
        (7, 9, 8, 6),
        (6, 6, 4, 3),
    ];
    for (i, (x, y, w, h)) in stones.into_iter().enumerate() {
        let base = shade(
            rgb(126, 126, 130),
            (p.hash(i as i32, 0, 0x5001) * 20.0) as i16 - 10,
        );
        p.bevel_rect(x, y, w, h, base);
        for py in y + 1..y + h - 1 {
            for px in x + 1..x + w - 1 {
                if p.hash(px, py, 0x5002 + i as u32) > 0.82 {
                    p.put(px, py, shade(base, -14));
                }
            }
        }
    }
}

fn paint_sand(p: &mut Painter) {
    let sand = rgb(218, 204, 156);
    p.fill(sand);
    p.speckle(sand, 0.7, 0x6001);
    for i in 0..6 {
        let x = (p.hash(i, 7, 0x6002) * 15.0) as i32;
        let y = (p.hash(i, 8, 0x6003) * 15.0) as i32;
        p.put(x, y, rgb(196, 180, 132));
    }
}

fn paint_sandstone(p: &mut Painter) {
    let base = rgb(222, 208, 160);
    p.fill(base);
    for y in 0..16 {
        let band = match y % 5 {
            0 => 12,
            1 => -4,
            4 => -14,
            _ => 0,
        };
        for x in 0..16 {
            let noise = if p.hash(x, y, 0x7001) > 0.9 { -8 } else { 0 };
            p.put(x, y, shade(base, band + noise));
        }
    }
}

fn paint_snow(p: &mut Painter) {
    p.fill(SNOW);
    for y in 0..16 {
        for x in 0..16 {
            let h = p.hash(x, y, 0x8001);
            if h > 0.86 {
                p.put(x, y, rgb(204, 222, 244));
            } else if h < 0.08 {
                p.put(x, y, rgb(255, 255, 255));
            }
        }
    }
}

fn paint_log_side(p: &mut Painter) {
    p.fill(WOOD);
    for x in 0..16 {
        let stripe = match x % 5 {
            0 => 10,
            1 => 4,
            3 => -8,
            4 => -16,
            _ => 0,
        };
        for y in 0..16 {
            let grain = if p.hash(x, y, 0x9001) > 0.8 { -6 } else { 0 };
            p.put(x, y, shade(WOOD, stripe + grain));
        }
    }
    // Bark cracks and a knot.
    for y in 2..14 {
        p.put(4, y, shade(WOOD, -28));
        p.put(11, y + 1, shade(WOOD, -24));
    }
    p.splotch(7, 6, 1, shade(WOOD, -30), 0x9002);
    p.put(7, 6, shade(WOOD, 14));
}

fn paint_log_top(p: &mut Painter) {
    p.fill(shade(WOOD, 18));
    for y in 0..16 {
        for x in 0..16 {
            let dx = x - 8;
            let dy = y - 8;
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            let ring = ((dist * 0.9) as i32) % 3;
            let color = match ring {
                0 => shade(WOOD, 20),
                1 => shade(WOOD, -8),
                _ => shade(WOOD, 6),
            };
            p.put(x, y, color);
        }
    }
    for x in 0..16 {
        p.put(x, 0, shade(WOOD, -28));
        p.put(x, 15, shade(WOOD, -20));
    }
    for y in 0..16 {
        p.put(0, y, shade(WOOD, -28));
        p.put(15, y, shade(WOOD, -20));
    }
    p.put(8, 8, shade(WOOD, -30));
}

fn paint_leaves(p: &mut Painter) {
    p.fill(LEAF);
    for y in 0..16 {
        for x in 0..16 {
            let h = p.hash(x, y, 0xA001);
            if h < 0.22 {
                p.put(x, y, shade(LEAF, -16));
            } else if h > 0.8 {
                p.put(x, y, shade(LEAF, 18));
            }
        }
    }
    // Dark gaps give the canopy depth.
    for (x, y) in [(3, 4), (12, 3), (6, 11), (13, 12), (9, 7)] {
        p.put(x, y, rgb(28, 62, 26));
        p.put(x + 1, y, rgb(34, 74, 30));
    }
}

fn paint_planks(p: &mut Painter) {
    let base = rgb(174, 136, 86);
    p.fill(base);
    for y in 0..16 {
        for x in 0..16 {
            let seam = y % 4 == 3;
            let grain = if p.hash(x, y, 0xB001) > 0.82 {
                -10
            } else if p.hash(x, y, 0xB002) > 0.9 {
                8
            } else {
                0
            };
            let color = if seam {
                shade(base, -34)
            } else {
                shade(base, grain)
            };
            p.put(x, y, color);
        }
    }
    // Staggered vertical board joints.
    for (row, x) in [(0, 5), (1, 12), (2, 3), (3, 9)] {
        let y0 = row * 4;
        for y in y0..y0 + 3 {
            p.put(x, y, shade(base, -30));
        }
    }
}

fn paint_bedrock(p: &mut Painter) {
    let base = rgb(62, 62, 68);
    p.fill(base);
    for i in 0..22 {
        let x = (p.hash(i, 0, 0xC001) * 15.0) as i32;
        let y = (p.hash(i, 1, 0xC002) * 15.0) as i32;
        let delta = if p.hash(i, 2, 0xC003) > 0.5 { 22 } else { -16 };
        p.put(x, y, shade(base, delta));
        if p.hash(i, 3, 0xC004) > 0.5 {
            p.put(x + 1, y, shade(base, delta / 2));
        }
    }
}

fn paint_water(p: &mut Painter) {
    let base = rgb(42, 96, 178);
    p.fill(base);
    for y in 0..16 {
        for x in 0..16 {
            let wave = ((x as f32 * 0.7 + y as f32 * 0.5).sin() * 12.0) as i16;
            p.put(x, y, shade(base, wave / 2));
        }
    }
    for y in [3, 9, 14] {
        for x in 0..16 {
            if p.hash(x, y, 0xD001) > 0.45 {
                p.put(x, y, rgb(88, 148, 224));
            }
        }
    }
}

fn paint_ore(p: &mut Painter, ore: Rgba, highlight: Rgba) {
    paint_stone(p);
    let blobs = [(4, 4, 2), (11, 6, 1), (7, 11, 2), (13, 12, 1), (2, 11, 1)];
    for (i, (x, y, radius)) in blobs.into_iter().enumerate() {
        p.splotch(x, y, radius, ore, 0xE001 + i as u32);
        p.put(x - 1, y - 1, highlight);
    }
}

fn paint_cactus_side(p: &mut Painter) {
    let base = rgb(62, 128, 58);
    p.fill(base);
    for x in 0..16 {
        for y in 0..16 {
            let ridge = if x % 5 == 0 {
                -18
            } else if x % 5 == 2 {
                10
            } else {
                0
            };
            let grain = if p.hash(x, y, 0xF001) > 0.88 { -6 } else { 0 };
            p.put(x, y, shade(base, ridge + grain));
        }
    }
    // Spines.
    for i in 0..13 {
        let x = (p.hash(i, 0, 0xF002) * 15.0) as i32;
        let y = (p.hash(i, 1, 0xF003) * 15.0) as i32;
        p.put(x, y, rgb(224, 228, 196));
    }
}

fn paint_cactus_top(p: &mut Painter) {
    let base = rgb(68, 138, 62);
    p.fill(base);
    for y in 0..16 {
        for x in 0..16 {
            let dx = x - 8;
            let dy = y - 8;
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            if dist > 6.5 {
                p.put(x, y, shade(base, -24));
            } else if dist > 4.5 {
                p.put(x, y, shade(base, 10));
            }
        }
    }
    p.splotch(8, 8, 1, shade(base, -12), 0xF101);
}

fn paint_brick(p: &mut Painter) {
    let mortar = rgb(186, 176, 160);
    p.fill(mortar);
    for row in 0..4 {
        let y = row * 4;
        let offset = if row % 2 == 0 { 0 } else { 4 };
        let mut x = -offset;
        while x < 16 {
            let width = 7;
            let base = shade(rgb(150, 72, 58), (p.hash(x, y, 0xF201) * 18.0) as i16 - 9);
            p.rect(x + 1, y, width, 3, base);
            p.rect(x + 1, y, width, 1, shade(base, 12));
            x += width + 1;
        }
    }
}

fn paint_gravel(p: &mut Painter) {
    let base = rgb(112, 108, 103);
    p.fill(base);
    let pebble_colors = [
        rgb(88, 86, 84),
        rgb(138, 134, 128),
        rgb(102, 94, 86),
        rgb(123, 115, 106),
        rgb(78, 78, 82),
    ];
    for i in 0..34 {
        let x = (p.hash(i, 0, 0xF301) * 15.0) as i32;
        let y = (p.hash(i, 1, 0xF302) * 15.0) as i32;
        let color = pebble_colors[(p.hash(i, 2, 0xF303) * 4.999) as usize];
        p.put(x, y, color);
        if p.hash(i, 3, 0xF304) > 0.55 {
            p.put(x + 1, y, shade(color, 10));
            p.put(x, y + 1, shade(color, -8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_has_opaque_pixels_in_every_used_tile() {
        let image = build_atlas();
        let size = image.size();
        assert_eq!(size.x, ATLAS_COLS * TILE_SIZE);
        assert_eq!(size.y, ATLAS_ROWS * TILE_SIZE);
        let data = image.data.as_ref().expect("atlas has CPU data");
        assert_eq!(data.len(), (size.x * size.y * 4) as usize);
        for tile in 0..21u32 {
            let col = tile % ATLAS_COLS;
            let row = tile / ATLAS_COLS;
            let mut opaque = 0;
            for y in 0..TILE_SIZE {
                for x in 0..TILE_SIZE {
                    let index =
                        (((row * TILE_SIZE + y) * size.x + col * TILE_SIZE + x) * 4) as usize;
                    if data[index + 3] > 0 {
                        opaque += 1;
                    }
                }
            }
            assert_eq!(opaque, 256, "tile {tile} is not fully painted");
        }
    }
}
