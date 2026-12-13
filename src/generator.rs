//! Deterministic terrain, biome, cave and tree generation.

use crate::block::Block;
use crate::chunk::{CHUNK_SIZE, Chunk, ChunkPos, WORLD_HEIGHT};
use crate::noise::{Noise, hash01, smoothstep};

pub const SEA_LEVEL: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    Ocean,
    Beach,
    Plains,
    Forest,
    Desert,
    Snow,
    Mountains,
}

impl Biome {
    pub const fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "Ocean",
            Biome::Beach => "Beach",
            Biome::Plains => "Plains",
            Biome::Forest => "Forest",
            Biome::Desert => "Desert",
            Biome::Snow => "Snowy Peaks",
            Biome::Mountains => "Mountains",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Column {
    /// First air block above the terrain. Feet height for a player.
    pub height: i32,
    pub biome: Biome,
    pub surface: Block,
    pub filler: Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TreeKind {
    Oak,
    Spruce,
    Cactus,
}

#[derive(Clone, Copy, Debug)]
struct Tree {
    kind: TreeKind,
    base_y: i32,
    height: i32,
    seed: u32,
}

#[derive(Clone)]
pub struct Generator {
    pub seed: u32,
    continental: Noise,
    erosion: Noise,
    ridges: Noise,
    detail: Noise,
    temperature: Noise,
    humidity: Noise,
    cave_a: Noise,
    cave_b: Noise,
    caverns: Noise,
}

const SALT_ORE: u32 = 0x0A11_0E55;
const SALT_TREE: u32 = 0x7E33_1F0D;
const SALT_BEDROCK: u32 = 0x00B3_D0CC;

impl Generator {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            continental: Noise::new(seed ^ 0x1111_0101),
            erosion: Noise::new(seed ^ 0x2222_0202),
            ridges: Noise::new(seed ^ 0x3333_0303),
            detail: Noise::new(seed ^ 0x4444_0404),
            temperature: Noise::new(seed ^ 0x5555_0505),
            humidity: Noise::new(seed ^ 0x6666_0606),
            cave_a: Noise::new(seed ^ 0x7777_0707),
            cave_b: Noise::new(seed ^ 0x8888_0808),
            caverns: Noise::new(seed ^ 0x9999_0909),
        }
    }

    /// Compute one terrain column. This is the single source of truth for
    /// height, biome and surface materials.
    pub fn column(&self, wx: i32, wz: i32) -> Column {
        let x = wx as f32;
        let z = wz as f32;

        let continental = self.continental.fbm2(x * 0.0016, z * 0.0016, 4);
        let erosion = self.erosion.fbm2(x * 0.008, z * 0.008, 3);
        let ridge = 1.0 - self.ridges.fbm2(x * 0.0042, z * 0.0042, 4).abs();
        let detail = self.detail.fbm2(x * 0.045, z * 0.045, 2);
        let mountain = smoothstep(0.02, 0.6, continental);

        let raw_height = SEA_LEVEL as f32
            + 2.0
            + continental * 15.0
            + erosion * 4.0
            + ridge * mountain * 30.0
            + detail * 1.5;
        let height = (raw_height.round() as i32).clamp(4, WORLD_HEIGHT as i32 - 8);

        let temperature = self
            .temperature
            .fbm2(x * 0.0013 + 123.4, z * 0.0013 - 42.0, 3);
        let humidity = self
            .humidity
            .fbm2(x * 0.0017 - 500.0, z * 0.0017 + 300.0, 3);

        let biome = if height < SEA_LEVEL - 1 {
            Biome::Ocean
        } else if height <= SEA_LEVEL + 2 {
            Biome::Beach
        } else if temperature < -0.28 {
            Biome::Snow
        } else if height > 78 {
            Biome::Mountains
        } else if temperature > 0.28 && humidity < 0.05 {
            Biome::Desert
        } else if humidity > 0.1 {
            Biome::Forest
        } else {
            Biome::Plains
        };

        let (surface, filler) = match biome {
            Biome::Ocean => {
                if height > SEA_LEVEL - 5 {
                    (Block::Sand, Block::Sand)
                } else {
                    (Block::Gravel, Block::Gravel)
                }
            }
            Biome::Beach => (Block::Sand, Block::Sandstone),
            Biome::Desert => (Block::Sand, Block::Sandstone),
            Biome::Snow => {
                if height > 82 {
                    (Block::Snow, Block::Stone)
                } else {
                    (Block::SnowyGrass, Block::Dirt)
                }
            }
            Biome::Mountains => {
                if height > 86 {
                    (Block::Snow, Block::Stone)
                } else if height > 64 {
                    (Block::Stone, Block::Stone)
                } else {
                    (Block::Grass, Block::Dirt)
                }
            }
            Biome::Forest | Biome::Plains => (Block::Grass, Block::Dirt),
        };

        Column {
            height,
            biome,
            surface,
            filler,
        }
    }

    pub fn height_at(&self, wx: i32, wz: i32) -> i32 {
        self.column(wx, wz).height
    }

    pub fn biome_at(&self, wx: i32, wz: i32) -> Biome {
        self.column(wx, wz).biome
    }

    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new(pos);
        let origin_x = pos.x * CHUNK_SIZE as i32;
        let origin_z = pos.z * CHUNK_SIZE as i32;

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = origin_x + lx as i32;
                let wz = origin_z + lz as i32;
                let column = self.column(wx, wz);

                for y in 0..WORLD_HEIGHT as i32 {
                    let block = if y >= column.height {
                        if y <= SEA_LEVEL && column.height < SEA_LEVEL {
                            Block::Water
                        } else {
                            Block::Air
                        }
                    } else if y == 0 || (y <= 2 && self.is_bedrock(wx, y, wz, column.height)) {
                        Block::Bedrock
                    } else {
                        let depth = column.height - 1 - y;
                        let mut block = if depth == 0 {
                            column.surface
                        } else if depth < 4 {
                            column.filler
                        } else {
                            Block::Stone
                        };
                        if block == Block::Stone && depth >= 4 {
                            block = self.ore_at(wx, y, wz);
                        }
                        if block != Block::Bedrock && self.is_cave(wx, y, wz, column.height) {
                            block = Block::Air;
                        }
                        block
                    };
                    chunk.set_local(lx, y as usize, lz, block);
                }
            }
        }

        self.decorate_trees(&mut chunk, pos);
        chunk
    }

    fn is_bedrock(&self, wx: i32, y: i32, wz: i32, _height: i32) -> bool {
        let threshold = match y {
            1 => 0.58,
            2 => 0.24,
            _ => 0.0,
        };
        hash01(self.seed ^ SALT_BEDROCK, wx, y, wz) < threshold
    }

    fn ore_at(&self, wx: i32, y: i32, wz: i32) -> Block {
        let roll = hash01(self.seed ^ SALT_ORE, wx, y, wz);
        if y < 26 && roll < 0.032 {
            Block::IronOre
        } else if y < 62 && roll > 0.93 {
            Block::CoalOre
        } else if roll < 0.012 {
            Block::Gravel
        } else {
            Block::Stone
        }
    }

    fn is_cave(&self, wx: i32, y: i32, wz: i32, height: i32) -> bool {
        // Keep caves away from the surface and from shallow sea floors so the
        // ocean never appears to leak into the underground.
        if y <= 3 || y >= height - 4 || height <= SEA_LEVEL + 2 {
            return false;
        }
        let x = wx as f32;
        let z = wz as f32;
        let yy = y as f32;
        let a = self.cave_a.fbm3(x * 0.048, yy * 0.06, z * 0.048, 3);
        let b = self
            .cave_b
            .fbm3(x * 0.048 + 31.4, yy * 0.06 - 17.2, z * 0.048 + 9.1, 3);
        if a.abs() < 0.075 && b.abs() < 0.075 {
            return true;
        }
        let cavern = self.caverns.fbm3(x * 0.022, yy * 0.035, z * 0.022, 3);
        cavern > 0.62
    }

    fn tree_at(&self, wx: i32, wz: i32) -> Option<Tree> {
        let column = self.column(wx, wz);
        if column.height <= SEA_LEVEL || column.height > 74 {
            return None;
        }

        let roll = hash01(self.seed ^ SALT_TREE, wx, 0, wz);
        let kind = match column.biome {
            Biome::Forest if roll < 0.032 => TreeKind::Oak,
            Biome::Plains if roll < 0.0075 => TreeKind::Oak,
            Biome::Snow if roll < 0.025 => TreeKind::Spruce,
            Biome::Desert if roll < 0.012 => TreeKind::Cactus,
            _ => return None,
        };

        let size_roll = hash01(self.seed ^ SALT_TREE ^ 0x5151_5151, wx, 1, wz);
        let height = match kind {
            TreeKind::Oak => 4 + (size_roll * 3.0) as i32,
            TreeKind::Spruce => 6 + (size_roll * 4.0) as i32,
            TreeKind::Cactus => 2 + (size_roll * 3.0) as i32,
        };
        Some(Tree {
            kind,
            base_y: column.height,
            height,
            seed: (roll * u32::MAX as f32) as u32 ^ (wx as u32).wrapping_mul(31),
        })
    }

    fn decorate_trees(&self, chunk: &mut Chunk, pos: ChunkPos) {
        let min_x = pos.x * CHUNK_SIZE as i32 - 3;
        let max_x = (pos.x + 1) * CHUNK_SIZE as i32 + 3;
        let min_z = pos.z * CHUNK_SIZE as i32 - 3;
        let max_z = (pos.z + 1) * CHUNK_SIZE as i32 + 3;

        for wz in min_z..=max_z {
            for wx in min_x..=max_x {
                if let Some(tree) = self.tree_at(wx, wz) {
                    self.place_tree(chunk, pos, tree, wx, wz);
                }
            }
        }
    }

    fn place_tree(&self, chunk: &mut Chunk, pos: ChunkPos, tree: Tree, wx: i32, wz: i32) {
        match tree.kind {
            TreeKind::Oak => {
                for dy in 0..tree.height {
                    self.write(chunk, pos, wx, tree.base_y + dy, wz, Block::Log, false);
                }
                let top = tree.base_y + tree.height - 1;
                for ly in (top - 2)..=(top + 1) {
                    let radius: i32 = if ly <= top { 2 } else { 1 };
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            self.write(chunk, pos, wx + dx, ly, wz + dz, Block::Leaves, true);
                        }
                    }
                }
                for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    self.write(chunk, pos, wx + dx, top + 2, wz + dz, Block::Leaves, true);
                }
            }
            TreeKind::Spruce => {
                for dy in 0..tree.height {
                    self.write(chunk, pos, wx, tree.base_y + dy, wz, Block::Log, false);
                }
                let top = tree.base_y + tree.height - 1;
                for layer in 2..tree.height {
                    let y = tree.base_y + layer;
                    let remaining = top - y;
                    let radius: i32 = if remaining >= 5 {
                        2
                    } else if remaining >= 2 {
                        1
                    } else {
                        0
                    };
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            if radius == 0 && (dx != 0 || dz != 0) {
                                continue;
                            }
                            self.write(chunk, pos, wx + dx, y, wz + dz, Block::Leaves, true);
                        }
                    }
                }
                for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    self.write(chunk, pos, wx + dx, top + 1, wz + dz, Block::Leaves, true);
                }
            }
            TreeKind::Cactus => {
                for dy in 0..tree.height {
                    self.write(chunk, pos, wx, tree.base_y + dy, wz, Block::Cactus, false);
                }
                // A small arm gives the cactus a recognisable silhouette.
                if tree.seed.is_multiple_of(3) && tree.height > 2 {
                    let arm_y = tree.base_y + tree.height - 2;
                    let side = if tree.seed.is_multiple_of(2) { 1 } else { -1 };
                    self.write(chunk, pos, wx + side, arm_y, wz, Block::Cactus, true);
                    self.write(chunk, pos, wx + side, arm_y + 1, wz, Block::Cactus, true);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &self,
        chunk: &mut Chunk,
        pos: ChunkPos,
        wx: i32,
        y: i32,
        wz: i32,
        block: Block,
        air_only: bool,
    ) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let min_x = pos.x * CHUNK_SIZE as i32;
        let min_z = pos.z * CHUNK_SIZE as i32;
        if wx < min_x || wx >= min_x + CHUNK_SIZE as i32 {
            return;
        }
        if wz < min_z || wz >= min_z + CHUNK_SIZE as i32 {
            return;
        }
        let lx = (wx - min_x) as usize;
        let lz = (wz - min_z) as usize;
        let current = chunk.get_local(lx, y as usize, lz);
        if air_only && !current.is_air() {
            return;
        }
        if !current.is_air() && current.is_solid() {
            return;
        }
        chunk.set_local(lx, y as usize, lz, block);
    }

    /// Find a pleasant, dry, tree-free spawn point near the origin.
    pub fn find_spawn(&self) -> [f32; 3] {
        let mut best: Option<(i32, i32, i32)> = None;
        for z in (-72..=72).step_by(2) {
            for x in (-72..=72).step_by(2) {
                let column = self.column(x, z);
                if column.height <= SEA_LEVEL + 1 || column.height > 76 {
                    continue;
                }
                if !matches!(column.biome, Biome::Plains | Biome::Forest) {
                    continue;
                }
                if self.tree_at(x, z).is_some() {
                    continue;
                }
                let dist = (x - 8) * (x - 8) + (z - 8) * (z - 8);
                if best.is_none_or(|(best_dist, _, _)| dist < best_dist) {
                    best = Some((dist, x, z));
                }
            }
        }

        if let Some((_, x, z)) = best {
            let height = self.height_at(x, z);
            return [x as f32 + 0.5, height as f32 + 0.01, z as f32 + 0.5];
        }

        // Fallback: any dry land at all.
        for z in (-96..=96).step_by(4) {
            for x in (-96..=96).step_by(4) {
                let column = self.column(x, z);
                if column.height > SEA_LEVEL + 1 {
                    return [x as f32 + 0.5, column.height as f32 + 0.01, z as f32 + 0.5];
                }
            }
        }

        [8.5, SEA_LEVEL as f32 + 3.0, 8.5]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_stay_inside_the_world() {
        let generator = Generator::new(0x1234_5678);
        for z in (-200..=200).step_by(17) {
            for x in (-200..=200).step_by(19) {
                let column = generator.column(x, z);
                assert!((4..WORLD_HEIGHT as i32 - 7).contains(&column.height));
                assert!(column.surface.is_solid());
                assert!(column.filler.is_solid());
            }
        }
    }

    #[test]
    fn generation_is_deterministic() {
        let generator = Generator::new(42);
        let a = generator.generate_chunk(ChunkPos::new(3, -2));
        let b = generator.generate_chunk(ChunkPos::new(3, -2));
        for y in 0..WORLD_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    assert_eq!(a.get_local(x, y, z), b.get_local(x, y, z));
                }
            }
        }
    }

    #[test]
    fn spawn_is_on_dry_land() {
        let generator = Generator::new(0x1234_5678);
        let [x, y, z] = generator.find_spawn();
        let wx = x.floor() as i32;
        let wz = z.floor() as i32;
        let column = generator.column(wx, wz);
        assert!(y > SEA_LEVEL as f32);
        assert!(column.height > SEA_LEVEL + 1);
        assert_eq!(column.height as f32, y.floor());
    }

    #[test]
    fn generated_chunks_contain_terrain() {
        let generator = Generator::new(7);
        let chunk = generator.generate_chunk(ChunkPos::new(0, 0));
        let mut solid = 0;
        for y in 0..WORLD_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    if chunk.get_local(x, y, z).is_solid() {
                        solid += 1;
                    }
                }
            }
        }
        assert!(solid > 4000, "terrain too sparse: {solid}");
    }

    #[test]
    fn trees_are_generated_somewhere() {
        let generator = Generator::new(0x1234_5678);
        let mut location = None;
        'search: for wz in -96i32..=96 {
            for wx in -96i32..=96 {
                // Keep the whole canopy inside the generated chunk.
                let lx = wx.rem_euclid(CHUNK_SIZE as i32);
                let lz = wz.rem_euclid(CHUNK_SIZE as i32);
                if !(3..=CHUNK_SIZE as i32 - 4).contains(&lx)
                    || !(3..=CHUNK_SIZE as i32 - 4).contains(&lz)
                {
                    continue;
                }
                if let Some(tree) = generator.tree_at(wx, wz)
                    && tree.kind != TreeKind::Cactus
                {
                    location = Some((wx, wz, tree));
                    break 'search;
                }
            }
        }

        let (wx, wz, tree) = location.expect("the test region should contain a tree");
        let chunk_pos = ChunkPos::new(
            wx.div_euclid(CHUNK_SIZE as i32),
            wz.div_euclid(CHUNK_SIZE as i32),
        );
        let chunk = generator.generate_chunk(chunk_pos);
        let lx = wx.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE as i32) as usize;
        assert_eq!(
            chunk.get_local(lx, tree.base_y as usize, lz),
            Block::Log,
            "tree trunk missing at {wx}, {} {wz}",
            tree.base_y
        );

        let mut leaves = 0;
        for y in 0..WORLD_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    if chunk.get_local(x, y, z) == Block::Leaves {
                        leaves += 1;
                    }
                }
            }
        }
        assert!(
            leaves >= 5,
            "tree canopy was not generated: {leaves} leaves"
        );
    }
}
