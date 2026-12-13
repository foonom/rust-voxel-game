//! Deterministic voxel world core for Voxelcraft.
//!
//! The library is split in two layers:
//!
//! * The core modules (`block`, `chunk`, `generator`, `mesher`, `physics`,
//!   `raycast`, `save`, `voxel_world`) contain the world rules and are fully
//!   independent of the ECS, which keeps them easy to test.
//! * The Bevy modules (`app`, `assets`, `player`, `streaming`, `ui`,
//!   `visuals`) turn that core into a playable game.

pub mod app;
pub mod assets;
pub mod block;
pub mod chunk;
pub mod generator;
pub mod mesher;
pub mod noise;
pub mod physics;
pub mod player;
pub mod raycast;
pub mod save;
pub mod streaming;
pub mod ui;
pub mod visuals;
pub mod voxel_world;

pub use block::Block;
pub use chunk::{
    BlockPos, CHUNK_SIZE, Chunk, ChunkPos, SECTIONS_PER_CHUNK, SectionPos, WORLD_HEIGHT,
};
pub use generator::{Biome, Generator, SEA_LEVEL};
pub use raycast::{BlockHit, raycast};
pub use voxel_world::VoxelWorld;
