//! Loaded chunk world plus persistent player edits.

use std::collections::HashMap;

use crate::block::Block;
use crate::chunk::{BlockPos, Chunk, ChunkPos, SectionPos};
use crate::generator::Generator;

#[derive(Default)]
pub struct VoxelWorld {
    seed: u32,
    chunks: HashMap<ChunkPos, Chunk>,
    /// Every block the player has changed, keyed by world coordinate. These
    /// survive chunk unloading and are re-applied when a chunk is generated.
    edits: HashMap<BlockPos, Block>,
}

impl VoxelWorld {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            chunks: HashMap::new(),
            edits: HashMap::new(),
        }
    }

    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Generate and insert a column. Returns false when it was already loaded.
    pub fn generate_chunk(&mut self, pos: ChunkPos, generator: &Generator) -> bool {
        if self.chunks.contains_key(&pos) {
            return false;
        }
        let mut chunk = generator.generate_chunk(pos);
        self.apply_edits_to(&mut chunk, pos);
        self.chunks.insert(pos, chunk);
        true
    }

    /// Insert an already-built chunk (used by tests and tooling).
    pub fn insert_chunk(&mut self, pos: ChunkPos, mut chunk: Chunk) {
        self.apply_edits_to(&mut chunk, pos);
        self.chunks.insert(pos, chunk);
    }

    fn apply_edits_to(&self, chunk: &mut Chunk, pos: ChunkPos) {
        for (block_pos, block) in &self.edits {
            if block_pos.chunk() == pos && block_pos.in_world() {
                chunk.set_world(*block_pos, *block);
            }
        }
    }

    #[inline]
    pub fn get_block(&self, pos: BlockPos) -> Block {
        if !pos.in_world() {
            return Block::Air;
        }
        let chunk_pos = pos.chunk();
        let Some(chunk) = self.chunks.get(&chunk_pos) else {
            return Block::Air;
        };
        chunk.get_world(pos)
    }

    /// Change a block. The edit is recorded even if the chunk is not loaded.
    pub fn set_block(&mut self, pos: BlockPos, block: Block) -> bool {
        if !pos.in_world() {
            return false;
        }
        let previous = self.get_block(pos);
        if previous == block {
            return false;
        }
        if let Some(chunk) = self.chunks.get_mut(&pos.chunk()) {
            chunk.set_world(pos, block);
        }
        self.edits.insert(pos, block);
        true
    }

    #[inline]
    pub fn is_loaded(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
    }

    #[inline]
    pub fn chunk(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }

    #[inline]
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    #[inline]
    pub fn edit_count(&self) -> usize {
        self.edits.len()
    }

    pub fn chunk_positions(&self) -> Vec<ChunkPos> {
        self.chunks.keys().copied().collect()
    }

    pub fn remove_chunk(&mut self, pos: ChunkPos) -> bool {
        self.chunks.remove(&pos).is_some()
    }

    #[inline]
    pub fn section_non_air(&self, pos: SectionPos) -> usize {
        if !pos.in_height() {
            return 0;
        }
        self.chunks
            .get(&pos.chunk())
            .and_then(|chunk| chunk.section(pos.y as usize))
            .map_or(0, |section| section.non_air_count() as usize)
    }

    /// Force a section to contain a block. Only used while constructing test
    /// chunks, never during normal play.
    pub fn load_edits(&mut self, edits: HashMap<BlockPos, Block>) {
        self.edits = edits
            .into_iter()
            .filter(|(pos, _)| pos.in_world())
            .collect();
    }

    pub fn edits(&self) -> &HashMap<BlockPos, Block> {
        &self.edits
    }

    pub fn around_column(&self, pos: ChunkPos, radius: i32) -> Vec<ChunkPos> {
        let mut result = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let candidate = ChunkPos::new(pos.x + dx, pos.z + dz);
                if self.is_loaded(candidate) {
                    result.push(candidate);
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::WORLD_HEIGHT;
    use crate::generator::Generator;

    #[test]
    fn edits_survive_chunk_unload() {
        let generator = Generator::new(9);
        let mut world = VoxelWorld::new(9);
        let pos = ChunkPos::new(0, 0);
        world.generate_chunk(pos, &generator);
        let block_pos = BlockPos::new(3, 60, 4);
        assert!(world.set_block(block_pos, Block::Brick));
        assert_eq!(world.get_block(block_pos), Block::Brick);
        world.remove_chunk(pos);
        assert!(!world.is_loaded(pos));
        world.generate_chunk(pos, &generator);
        assert_eq!(world.get_block(block_pos), Block::Brick);
    }

    #[test]
    fn out_of_bounds_blocks_are_air_and_rejected() {
        let mut world = VoxelWorld::new(1);
        assert_eq!(world.get_block(BlockPos::new(0, -1, 0)), Block::Air);
        assert_eq!(
            world.get_block(BlockPos::new(0, WORLD_HEIGHT as i32, 0)),
            Block::Air
        );
        assert!(!world.set_block(BlockPos::new(0, -1, 0), Block::Stone));
    }

    #[test]
    fn edits_are_stored_for_unloaded_chunks() {
        let generator = Generator::new(1);
        let mut world = VoxelWorld::new(1);
        let pos = ChunkPos::new(4, 5);
        let block_pos = BlockPos::new(4 * 16 + 2, 70, 5 * 16 + 3);
        assert!(world.set_block(block_pos, Block::Planks));
        assert!(!world.is_loaded(pos));
        assert_eq!(world.edit_count(), 1);
        world.generate_chunk(pos, &generator);
        assert_eq!(world.get_block(block_pos), Block::Planks);
    }
}
