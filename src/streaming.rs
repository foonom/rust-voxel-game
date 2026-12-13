//! Chunk streaming: generation queue, section remeshing and render entities.

use std::collections::{HashMap, HashSet};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::app::GameScreen;
use crate::assets::BlockAssets;
use crate::block::Block;
use crate::chunk::{BlockPos, CHUNK_SIZE, ChunkPos, SECTIONS_PER_CHUNK, SectionPos};
use crate::generator::Generator;
use crate::mesher::build_section_mesh;
use crate::player::PlayerState;
use crate::voxel_world::VoxelWorld;

pub const GENERATION_RADIUS: i32 = 7;
pub const MESH_RADIUS: i32 = 6;
pub const UNLOAD_RADIUS: i32 = 9;

#[derive(Default)]
struct SectionVisual {
    opaque: Option<Entity>,
    water: Option<Entity>,
}

#[derive(Resource)]
pub struct Streaming {
    pub world: VoxelWorld,
    pub generator: Generator,
    visuals: HashMap<SectionPos, SectionVisual>,
    pending_generation: HashSet<ChunkPos>,
    dirty_sections: HashSet<SectionPos>,
    /// Sections that have been meshed at least once, including fully buried
    /// ones that produce no visible mesh. Without this, buried sections would
    /// be rebuilt forever because they never gain a render entity.
    meshed_sections: HashSet<SectionPos>,
    pub center: ChunkPos,
    initialized: bool,
    pub chunks_meshed_this_frame: usize,
    pub chunks_generated_this_frame: usize,
}

impl Streaming {
    pub fn new(seed: u32, edits: HashMap<BlockPos, Block>, spawn: [f32; 3]) -> Self {
        let mut world = VoxelWorld::new(seed);
        world.load_edits(edits);
        let center = ChunkPos::from_block(BlockPos::from_f32(spawn[0], 0.0, spawn[2]));
        let mut streaming = Self {
            world,
            generator: Generator::new(seed),
            visuals: HashMap::new(),
            pending_generation: HashSet::new(),
            dirty_sections: HashSet::new(),
            meshed_sections: HashSet::new(),
            center,
            initialized: false,
            chunks_meshed_this_frame: 0,
            chunks_generated_this_frame: 0,
        };
        // A small synchronous starter area avoids a fall through the world on
        // the first frame and gives the title screen something to show.
        streaming.generate_region(center, 2);
        streaming.set_center(center);
        streaming
    }

    pub fn visual_section_count(&self) -> usize {
        self.visuals.len()
    }

    pub fn pending_count(&self) -> usize {
        self.pending_generation.len()
    }

    pub fn dirty_count(&self) -> usize {
        self.dirty_sections.len()
    }

    /// Generate a square of columns immediately. Used at startup and on respawn.
    pub fn generate_region(&mut self, center: ChunkPos, radius: i32) {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                if self.world.generate_chunk(pos, &self.generator) {
                    self.queue_chunk_sections(pos);
                }
            }
        }
    }

    /// Move the streaming focus, requesting new columns and refreshing visible
    /// sections. Cheap when the centre has not changed.
    pub fn set_center(&mut self, center: ChunkPos) {
        if self.initialized && self.center == center {
            return;
        }
        self.center = center;
        self.initialized = true;

        for dz in -GENERATION_RADIUS..=GENERATION_RADIUS {
            for dx in -GENERATION_RADIUS..=GENERATION_RADIUS {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                if !self.world.is_loaded(pos) {
                    self.pending_generation.insert(pos);
                }
            }
        }
        let keep = (GENERATION_RADIUS + 1) * (GENERATION_RADIUS + 1);
        self.pending_generation
            .retain(|pos| pos.distance_sq(center) <= keep);
    }

    /// Queue every non-empty section of a freshly generated chunk.
    fn queue_chunk_sections(&mut self, pos: ChunkPos) {
        let sections: Vec<i32> = match self.world.chunk(pos) {
            Some(chunk) => chunk
                .non_empty_sections()
                .map(|section| section as i32)
                .collect(),
            None => return,
        };
        for section_y in sections {
            self.dirty_sections
                .insert(SectionPos::from_chunk(pos, section_y));
        }
    }

    /// Mark a changed block's section and any touching neighbouring sections
    /// for remeshing.
    pub fn mark_block_dirty(&mut self, pos: BlockPos) {
        let section = pos.section();
        if !section.in_height() {
            return;
        }
        let [x, y, z] = pos.local();
        let mut targets = vec![section];
        if x == 0 {
            targets.push(SectionPos::new(section.x - 1, section.y, section.z));
        } else if x == CHUNK_SIZE - 1 {
            targets.push(SectionPos::new(section.x + 1, section.y, section.z));
        }
        if z == 0 {
            targets.push(SectionPos::new(section.x, section.y, section.z - 1));
        } else if z == CHUNK_SIZE - 1 {
            targets.push(SectionPos::new(section.x, section.y, section.z + 1));
        }
        if y == 0 {
            targets.push(SectionPos::new(section.x, section.y - 1, section.z));
        } else if y == SECTIONS_PER_CHUNK * 16 - 1 {
            targets.push(SectionPos::new(section.x, section.y + 1, section.z));
        }
        for section in targets {
            if section.in_height() && self.world.is_loaded(section.chunk()) {
                self.dirty_sections.insert(section);
            }
        }
    }

    fn neighbors_loaded(&self, chunk: ChunkPos) -> bool {
        self.world.is_loaded(ChunkPos::new(chunk.x - 1, chunk.z))
            && self.world.is_loaded(ChunkPos::new(chunk.x + 1, chunk.z))
            && self.world.is_loaded(ChunkPos::new(chunk.x, chunk.z - 1))
            && self.world.is_loaded(ChunkPos::new(chunk.x, chunk.z + 1))
    }

    /// Queue sections that ought to be visible but currently have no render
    /// entity. This automatically heals skipped meshes and returning visits.
    fn queue_visible_sections(&mut self) {
        let radius_sq = MESH_RADIUS * MESH_RADIUS;
        let mut wanted = Vec::new();
        for dz in -MESH_RADIUS..=MESH_RADIUS {
            for dx in -MESH_RADIUS..=MESH_RADIUS {
                let chunk_pos = ChunkPos::new(self.center.x + dx, self.center.z + dz);
                if !self.world.is_loaded(chunk_pos) || !self.neighbors_loaded(chunk_pos) {
                    continue;
                }
                if chunk_pos.distance_sq(self.center) > radius_sq {
                    continue;
                }
                if let Some(chunk) = self.world.chunk(chunk_pos) {
                    for section_y in chunk.non_empty_sections() {
                        let section = SectionPos::from_chunk(chunk_pos, section_y as i32);
                        if !self.visuals.contains_key(&section)
                            && !self.meshed_sections.contains(&section)
                        {
                            wanted.push(section);
                        }
                    }
                }
            }
        }
        self.dirty_sections.extend(wanted);
    }

    fn generate_batch(&mut self, budget: usize) {
        self.chunks_generated_this_frame = 0;
        if self.pending_generation.is_empty() {
            return;
        }
        let mut pending: Vec<ChunkPos> = self.pending_generation.iter().copied().collect();
        pending.sort_by_key(|pos| pos.distance_sq(self.center));
        for pos in pending.into_iter().take(budget) {
            self.pending_generation.remove(&pos);
            if self.world.generate_chunk(pos, &self.generator) {
                self.queue_chunk_sections(pos);
                self.chunks_generated_this_frame += 1;
            }
        }
    }

    fn mesh_batch(
        &mut self,
        budget: usize,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &BlockAssets,
    ) {
        self.chunks_meshed_this_frame = 0;
        if self.dirty_sections.is_empty() {
            return;
        }
        let mut candidates: Vec<SectionPos> = self
            .dirty_sections
            .iter()
            .copied()
            .filter(|pos| pos.distance_sq_to_chunk(self.center) <= MESH_RADIUS * MESH_RADIUS)
            .collect();
        candidates.sort_by_key(|pos| pos.distance_sq_to_chunk(self.center));

        let mut built = 0;
        for section in candidates {
            if built >= budget {
                break;
            }
            if !section.in_height() {
                self.dirty_sections.remove(&section);
                continue;
            }
            if !self.world.is_loaded(section.chunk()) || !self.neighbors_loaded(section.chunk()) {
                // Leave it queued; the neighbour columns are still streaming in.
                continue;
            }
            self.dirty_sections.remove(&section);
            self.rebuild_section(section, commands, meshes, assets);
            built += 1;
        }
        self.chunks_meshed_this_frame = built;
    }

    fn rebuild_section(
        &mut self,
        pos: SectionPos,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &BlockAssets,
    ) {
        let previous = self.visuals.remove(&pos).unwrap_or_default();
        self.meshed_sections.insert(pos);
        let built = build_section_mesh(&self.world, pos);
        let [x, y, z] = pos.origin();
        let transform = Transform::from_xyz(x as f32, y as f32, z as f32);
        let mut visual = SectionVisual::default();

        match built.opaque {
            Some(mesh) => {
                let mesh = meshes.add(mesh);
                if let Some(entity) = previous.opaque {
                    commands.entity(entity).insert(Mesh3d(mesh));
                    visual.opaque = Some(entity);
                } else {
                    let entity = commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(assets.opaque_material.clone()),
                            transform,
                        ))
                        .id();
                    visual.opaque = Some(entity);
                }
            }
            None => {
                if let Some(entity) = previous.opaque {
                    commands.entity(entity).despawn();
                }
            }
        }

        match built.water {
            Some(mesh) => {
                let mesh = meshes.add(mesh);
                if let Some(entity) = previous.water {
                    commands.entity(entity).insert(Mesh3d(mesh));
                    visual.water = Some(entity);
                } else {
                    let entity = commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(assets.water_material.clone()),
                            transform,
                            NotShadowCaster,
                        ))
                        .id();
                    visual.water = Some(entity);
                }
            }
            None => {
                if let Some(entity) = previous.water {
                    commands.entity(entity).despawn();
                }
            }
        }

        if visual.opaque.is_some() || visual.water.is_some() {
            self.visuals.insert(pos, visual);
        }
    }

    fn unload_distant(&mut self, commands: &mut Commands) {
        let radius_sq = UNLOAD_RADIUS * UNLOAD_RADIUS;
        let unload: Vec<ChunkPos> = self
            .world
            .chunk_positions()
            .into_iter()
            .filter(|pos| pos.distance_sq(self.center) > radius_sq)
            .collect();
        for chunk in unload {
            self.world.remove_chunk(chunk);
            let stale: Vec<SectionPos> = self
                .visuals
                .keys()
                .copied()
                .filter(|section| section.chunk() == chunk)
                .collect();
            for section in stale {
                if let Some(visual) = self.visuals.remove(&section) {
                    if let Some(entity) = visual.opaque {
                        commands.entity(entity).despawn();
                    }
                    if let Some(entity) = visual.water {
                        commands.entity(entity).despawn();
                    }
                }
                self.dirty_sections.remove(&section);
            }
        }

        let mesh_limit = MESH_RADIUS * MESH_RADIUS;
        let outside: Vec<SectionPos> = self
            .visuals
            .keys()
            .copied()
            .filter(|pos| pos.distance_sq_to_chunk(self.center) > mesh_limit)
            .collect();
        for section in outside {
            if let Some(visual) = self.visuals.remove(&section) {
                if let Some(entity) = visual.opaque {
                    commands.entity(entity).despawn();
                }
                if let Some(entity) = visual.water {
                    commands.entity(entity).despawn();
                }
            }
            self.dirty_sections.remove(&section);
        }
        self.dirty_sections
            .retain(|pos| pos.distance_sq_to_chunk(self.center) <= mesh_limit);
        self.meshed_sections
            .retain(|pos| pos.distance_sq_to_chunk(self.center) <= mesh_limit);
    }

    /// Immediately make a chunk and its eight neighbours available. Used when
    /// respawning so the player never falls through unloaded terrain.
    pub fn ensure_loaded_around(&mut self, pos: BlockPos) {
        let center = pos.chunk();
        self.generate_region(center, 1);
        self.set_center(center);
    }
}

/// Drive streaming from the player's current chunk.
pub fn update_streaming(
    mut commands: Commands,
    mut streaming: ResMut<Streaming>,
    player: Res<PlayerState>,
    screen: Res<GameScreen>,
    assets: Res<BlockAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let center = BlockPos::from_f32(player.feet.x, 0.0, player.feet.z).chunk();
    streaming.set_center(center);

    if *screen == GameScreen::Title {
        streaming.generate_batch(5);
        streaming.mesh_batch(10, &mut commands, &mut meshes, &assets);
    } else if *screen == GameScreen::Playing {
        streaming.generate_batch(2);
        streaming.mesh_batch(4, &mut commands, &mut meshes, &assets);
    } else {
        // Pause: finish a little background work so resuming is smooth.
        streaming.generate_batch(1);
        streaming.mesh_batch(2, &mut commands, &mut meshes, &assets);
    }

    streaming.queue_visible_sections();
    streaming.unload_distant(&mut commands);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_loads_the_spawn_region() {
        let streaming = Streaming::new(7, HashMap::new(), [8.5, 60.0, 8.5]);
        assert!(streaming.world.is_loaded(streaming.center));
        assert!(streaming.world.chunk_count() >= 9);
        assert!(streaming.pending_count() > 0);
    }

    #[test]
    fn dirty_marking_crosses_chunk_boundaries() {
        let mut streaming = Streaming::new(7, HashMap::new(), [8.5, 60.0, 8.5]);
        streaming.generate_region(ChunkPos::new(0, 0), 3);
        let section = SectionPos::new(0, 3, 0);
        assert!(streaming.world.is_loaded(section.chunk()));
        streaming.mark_block_dirty(BlockPos::new(0, 60, 5));
        assert!(streaming.dirty_sections.contains(&section));
        assert!(
            streaming
                .dirty_sections
                .contains(&SectionPos::new(-1, 3, 0))
        );
    }

    #[test]
    fn buried_sections_are_not_queued_after_meshing() {
        let mut streaming = Streaming::new(7, HashMap::new(), [8.5, 60.0, 8.5]);
        streaming.generate_region(streaming.center, 2);
        let section = streaming
            .world
            .chunk(streaming.center)
            .and_then(|chunk| {
                chunk
                    .non_empty_sections()
                    .next()
                    .map(|y| SectionPos::from_chunk(streaming.center, y as i32))
            })
            .expect("the spawn chunk should contain terrain");

        streaming.dirty_sections.clear();
        streaming.meshed_sections.insert(section);
        streaming.queue_visible_sections();
        assert!(
            !streaming.dirty_sections.contains(&section),
            "a section that was already meshed must not be rebuilt forever"
        );
    }

    #[test]
    fn streaming_preserves_edits() {
        let mut edits = HashMap::new();
        let pos = BlockPos::new(4, 61, 6);
        edits.insert(pos, Block::Brick);
        let streaming = Streaming::new(3, edits, [8.5, 60.0, 8.5]);
        assert_eq!(streaming.world.get_block(pos), Block::Brick);
    }
}
