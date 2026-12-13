//! Chunk coordinates, storage and block access.

use crate::block::Block;

pub const CHUNK_SIZE: usize = 16;
pub const SECTION_SIZE: usize = 16;
pub const SECTION_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * SECTION_SIZE;
pub const SECTIONS_PER_CHUNK: usize = 8;
pub const WORLD_HEIGHT: usize = SECTIONS_PER_CHUNK * SECTION_SIZE;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT;

/// Column coordinate. One chunk covers 16x16 blocks across the full height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    #[inline]
    pub fn from_block(pos: BlockPos) -> Self {
        Self {
            x: pos.x.div_euclid(CHUNK_SIZE as i32),
            z: pos.z.div_euclid(CHUNK_SIZE as i32),
        }
    }

    #[inline]
    pub const fn origin(self) -> [i32; 3] {
        [self.x * CHUNK_SIZE as i32, 0, self.z * CHUNK_SIZE as i32]
    }

    #[inline]
    pub const fn center_xz(self) -> [f32; 2] {
        [
            self.x as f32 * CHUNK_SIZE as f32 + CHUNK_SIZE as f32 * 0.5,
            self.z as f32 * CHUNK_SIZE as f32 + CHUNK_SIZE as f32 * 0.5,
        ]
    }

    #[inline]
    pub fn distance_sq(self, other: ChunkPos) -> i32 {
        let dx = self.x - other.x;
        let dz = self.z - other.z;
        dx * dx + dz * dz
    }
}

/// A world-space block coordinate. The y axis is vertical, with bedrock at 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn from_f32(x: f32, y: f32, z: f32) -> Self {
        Self {
            x: x.floor() as i32,
            y: y.floor() as i32,
            z: z.floor() as i32,
        }
    }

    #[inline]
    pub const fn chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.x.div_euclid(CHUNK_SIZE as i32),
            z: self.z.div_euclid(CHUNK_SIZE as i32),
        }
    }

    #[inline]
    pub const fn section(self) -> SectionPos {
        let chunk = self.chunk();
        SectionPos {
            x: chunk.x,
            y: self.y.div_euclid(SECTION_SIZE as i32),
            z: chunk.z,
        }
    }

    #[inline]
    pub fn local(self) -> [usize; 3] {
        [
            self.x.rem_euclid(CHUNK_SIZE as i32) as usize,
            self.y.rem_euclid(WORLD_HEIGHT as i32) as usize,
            self.z.rem_euclid(CHUNK_SIZE as i32) as usize,
        ]
    }

    #[inline]
    pub fn in_world(self) -> bool {
        (0..WORLD_HEIGHT as i32).contains(&self.y)
    }

    #[inline]
    pub const fn offset(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    #[inline]
    pub fn as_vec3_array(self) -> [f32; 3] {
        [self.x as f32, self.y as f32, self.z as f32]
    }
}

/// Section coordinate: `x`/`z` identify the chunk, `y` is the vertical slice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SectionPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl SectionPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn from_chunk(chunk: ChunkPos, section_y: i32) -> Self {
        Self {
            x: chunk.x,
            y: section_y,
            z: chunk.z,
        }
    }

    #[inline]
    pub const fn chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.x,
            z: self.z,
        }
    }

    #[inline]
    pub const fn in_height(self) -> bool {
        self.y >= 0 && self.y < SECTIONS_PER_CHUNK as i32
    }

    #[inline]
    pub const fn origin(self) -> [i32; 3] {
        [
            self.x * CHUNK_SIZE as i32,
            self.y * SECTION_SIZE as i32,
            self.z * CHUNK_SIZE as i32,
        ]
    }

    #[inline]
    pub fn distance_sq_to_chunk(self, chunk: ChunkPos) -> i32 {
        let dx = self.x - chunk.x;
        let dz = self.z - chunk.z;
        dx * dx + dz * dz
    }
}

/// A 16x16x16 slice of a chunk.
#[derive(Clone)]
pub struct Section {
    blocks: Box<[Block]>,
    non_air: u16,
}

impl Default for Section {
    fn default() -> Self {
        Self::new()
    }
}

impl Section {
    pub fn new() -> Self {
        Self {
            blocks: vec![Block::Air; SECTION_VOLUME].into_boxed_slice(),
            non_air: 0,
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> Block {
        debug_assert!(x < SECTION_SIZE && y < SECTION_SIZE && z < SECTION_SIZE);
        self.blocks[Self::index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: Block) -> bool {
        debug_assert!(x < SECTION_SIZE && y < SECTION_SIZE && z < SECTION_SIZE);
        let index = Self::index(x, y, z);
        let previous = self.blocks[index];
        if previous == block {
            return false;
        }
        if previous.is_air() && !block.is_air() {
            self.non_air = self.non_air.saturating_add(1);
        } else if !previous.is_air() && block.is_air() {
            self.non_air = self.non_air.saturating_sub(1);
        }
        self.blocks[index] = block;
        true
    }

    #[inline]
    pub const fn index(x: usize, y: usize, z: usize) -> usize {
        y * CHUNK_SIZE * SECTION_SIZE + z * CHUNK_SIZE + x
    }

    #[inline]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    #[inline]
    pub const fn non_air_count(&self) -> u16 {
        self.non_air
    }

    #[inline]
    pub const fn has_blocks(&self) -> bool {
        self.non_air > 0
    }
}

/// A full vertical column of sections.
#[derive(Clone)]
pub struct Chunk {
    pos: ChunkPos,
    sections: Vec<Section>,
}

impl Chunk {
    pub fn new(pos: ChunkPos) -> Self {
        Self {
            pos,
            sections: (0..SECTIONS_PER_CHUNK).map(|_| Section::new()).collect(),
        }
    }

    #[inline]
    pub const fn pos(&self) -> ChunkPos {
        self.pos
    }

    #[inline]
    pub fn section(&self, section_y: usize) -> Option<&Section> {
        self.sections.get(section_y)
    }

    #[inline]
    pub fn section_mut(&mut self, section_y: usize) -> Option<&mut Section> {
        self.sections.get_mut(section_y)
    }

    #[inline]
    pub fn get_local(&self, x: usize, y: usize, z: usize) -> Block {
        if x >= CHUNK_SIZE || z >= CHUNK_SIZE || y >= WORLD_HEIGHT {
            return Block::Air;
        }
        self.sections[y / SECTION_SIZE].get(x, y % SECTION_SIZE, z)
    }

    #[inline]
    pub fn set_local(&mut self, x: usize, y: usize, z: usize, block: Block) -> bool {
        if x >= CHUNK_SIZE || z >= CHUNK_SIZE || y >= WORLD_HEIGHT {
            return false;
        }
        self.sections[y / SECTION_SIZE].set(x, y % SECTION_SIZE, z, block)
    }

    #[inline]
    pub fn get_world(&self, pos: BlockPos) -> Block {
        let [x, y, z] = pos.local();
        self.get_local(x, y, z)
    }

    #[inline]
    pub fn set_world(&mut self, pos: BlockPos, block: Block) -> bool {
        let [x, y, z] = pos.local();
        self.set_local(x, y, z, block)
    }

    #[inline]
    pub fn section_has_blocks(&self, section_y: usize) -> bool {
        self.sections
            .get(section_y)
            .is_some_and(|section| section.has_blocks())
    }

    pub fn non_empty_sections(&self) -> impl Iterator<Item = usize> + '_ {
        self.sections
            .iter()
            .enumerate()
            .filter_map(|(y, section)| section.has_blocks().then_some(y))
    }

    #[inline]
    pub fn column_index(x: usize, z: usize) -> usize {
        z * CHUNK_SIZE + x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_index_round_trips() {
        for y in 0..SECTION_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let index = Section::index(x, y, z);
                    assert_eq!(index / (CHUNK_SIZE * SECTION_SIZE), y);
                    assert_eq!((index / CHUNK_SIZE) % SECTION_SIZE, z);
                    assert_eq!(index % CHUNK_SIZE, x);
                }
            }
        }
    }

    #[test]
    fn negative_coordinates_use_euclidean_division() {
        assert_eq!(BlockPos::new(-1, 10, -17).chunk(), ChunkPos::new(-1, -2));
        assert_eq!(BlockPos::new(-1, 10, -17).local(), [15, 10, 15]);
    }

    #[test]
    fn chunk_storage_tracks_non_air_counts() {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        assert!(!chunk.section_has_blocks(0));
        assert!(chunk.set_local(3, 4, 5, Block::Stone));
        assert_eq!(chunk.get_local(3, 4, 5), Block::Stone);
        assert!(chunk.section_has_blocks(0));
        assert!(chunk.set_local(3, 4, 5, Block::Air));
        assert!(!chunk.section_has_blocks(0));
        assert!(!chunk.set_local(3, 4, 5, Block::Air));
    }

    #[test]
    fn section_coordinates_are_consistent() {
        let block = BlockPos::new(21, 33, -4);
        let section = block.section();
        assert_eq!(section.origin(), [16, 32, -16]);
        assert_eq!(section.chunk(), ChunkPos::new(1, -1));
        assert!(section.in_height());
        assert!(!SectionPos::new(0, -1, 0).in_height());
        assert!(!SectionPos::new(0, 8, 0).in_height());
    }
}
