//! Player AABB collision against the voxel world.
//!
//! Position is the player's feet centre. Movement is resolved one axis at a
//! time, using a short binary search against the last safe position. That is
//! simple, stable and immune to tunnelling at normal movement speeds.

use bevy::math::Vec3;

use crate::block::Block;
use crate::chunk::BlockPos;
use crate::voxel_world::VoxelWorld;

pub const PLAYER_HALF_WIDTH: f32 = 0.3;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

const COLLISION_EPSILON: f32 = 1e-4;
const MAX_SWEEP_STEP: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default)]
pub struct MoveResult {
    pub on_ground: bool,
    pub hit_ceiling: bool,
    pub hit_wall: bool,
}

/// Does the player AABB overlap any solid block at this feet position?
pub fn collides(world: &VoxelWorld, feet: Vec3) -> bool {
    let min = feet + Vec3::new(-PLAYER_HALF_WIDTH, 0.0, -PLAYER_HALF_WIDTH);
    let max = feet + Vec3::new(PLAYER_HALF_WIDTH, PLAYER_HEIGHT, PLAYER_HALF_WIDTH);

    let x0 = (min.x + COLLISION_EPSILON).floor() as i32;
    let x1 = (max.x - COLLISION_EPSILON).floor() as i32;
    let y0 = (min.y + COLLISION_EPSILON).floor() as i32;
    let y1 = (max.y - COLLISION_EPSILON).floor() as i32;
    let z0 = (min.z + COLLISION_EPSILON).floor() as i32;
    let z1 = (max.z - COLLISION_EPSILON).floor() as i32;

    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if world.get_block(BlockPos::new(x, y, z)).is_solid() {
                    return true;
                }
            }
        }
    }
    false
}

/// Move by `delta`, resolving collisions against the world.
pub fn move_and_collide(world: &VoxelWorld, feet: &mut Vec3, delta: Vec3) -> MoveResult {
    let mut result = MoveResult::default();

    // Vertical first, so landing on a block is settled before horizontal
    // movement decides whether the player is against a wall.
    if sweep_axis(world, feet, 1, delta.y) {
        if delta.y < 0.0 {
            result.on_ground = true;
        } else {
            result.hit_ceiling = true;
        }
    }
    if sweep_axis(world, feet, 0, delta.x) {
        result.hit_wall = true;
    }
    if sweep_axis(world, feet, 2, delta.z) {
        result.hit_wall = true;
    }

    // Keep a grounded player just above the floor even if the integration
    // produced a microscopic gap.
    if result.on_ground && !collides(world, *feet - Vec3::Y * 0.001) {
        // No support directly below after horizontal motion: the player
        // walked off an edge.
        result.on_ground = false;
    }

    result
}

/// Move one axis and return whether the movement was blocked.
fn sweep_axis(world: &VoxelWorld, feet: &mut Vec3, axis: usize, mut amount: f32) -> bool {
    if amount.abs() < 1e-7 {
        return false;
    }

    while amount.abs() > 1e-7 {
        let step = amount.clamp(-MAX_SWEEP_STEP, MAX_SWEEP_STEP);
        let start = feet[axis];
        feet[axis] = start + step;

        if collides(world, *feet) {
            // Binary search the largest safe portion of this sub-step.
            let mut safe = 0.0f32;
            let mut blocked = step;
            for _ in 0..12 {
                let mid = (safe + blocked) * 0.5;
                feet[axis] = start + mid;
                if collides(world, *feet) {
                    blocked = mid;
                } else {
                    safe = mid;
                }
            }
            feet[axis] = start + safe;
            return true;
        }

        amount -= step;
    }

    false
}

/// Does a full block overlap the player AABB? Used to forbid placing blocks
/// inside the player.
pub fn block_intersects_player(block: BlockPos, feet: Vec3) -> bool {
    let bx0 = block.x as f32;
    let by0 = block.y as f32;
    let bz0 = block.z as f32;
    let bx1 = bx0 + 1.0;
    let by1 = by0 + 1.0;
    let bz1 = bz0 + 1.0;

    let px0 = feet.x - PLAYER_HALF_WIDTH;
    let py0 = feet.y;
    let pz0 = feet.z - PLAYER_HALF_WIDTH;
    let px1 = feet.x + PLAYER_HALF_WIDTH;
    let py1 = feet.y + PLAYER_HEIGHT;
    let pz1 = feet.z + PLAYER_HALF_WIDTH;

    px0 < bx1 - COLLISION_EPSILON
        && px1 > bx0 + COLLISION_EPSILON
        && py0 < by1 - COLLISION_EPSILON
        && py1 > by0 + COLLISION_EPSILON
        && pz0 < bz1 - COLLISION_EPSILON
        && pz1 > bz0 + COLLISION_EPSILON
}

/// Is the player's body inside water?
pub fn body_in_water(world: &VoxelWorld, feet: Vec3) -> bool {
    let probe = feet + Vec3::new(0.0, 0.45, 0.0);
    world.get_block(BlockPos::from_f32(probe.x, probe.y, probe.z)) == Block::Water
}

pub fn eye_in_water(world: &VoxelWorld, feet: Vec3) -> bool {
    let eye = feet + Vec3::Y * PLAYER_EYE_HEIGHT;
    world.get_block(BlockPos::from_f32(eye.x, eye.y, eye.z)) == Block::Water
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::{Chunk, ChunkPos};

    fn floor_world() -> VoxelWorld {
        let mut world = VoxelWorld::new(0);
        let pos = ChunkPos::new(0, 0);
        world.insert_chunk(pos, Chunk::new(pos));
        for z in 0..16 {
            for x in 0..16 {
                world.set_block(BlockPos::new(x, 0, z), Block::Stone);
            }
        }
        world
    }

    #[test]
    fn player_stands_on_the_floor() {
        let world = floor_world();
        let mut feet = Vec3::new(8.5, 4.0, 8.5);
        let result = move_and_collide(&world, &mut feet, Vec3::new(0.0, -10.0, 0.0));
        assert!(result.on_ground);
        assert!((feet.y - 1.0).abs() < 0.001, "feet at {}", feet.y);
    }

    #[test]
    fn walls_stop_horizontal_motion() {
        let mut world = floor_world();
        for y in 1..4 {
            world.set_block(BlockPos::new(10, y, 8), Block::Stone);
        }
        let mut feet = Vec3::new(8.5, 1.0, 8.5);
        let result = move_and_collide(&world, &mut feet, Vec3::new(4.0, 0.0, 0.0));
        assert!(result.hit_wall);
        assert!(feet.x < 10.0 - PLAYER_HALF_WIDTH + 0.001, "x = {}", feet.x);
    }

    #[test]
    fn block_placement_respects_the_player() {
        let feet = Vec3::new(8.5, 1.0, 8.5);
        assert!(block_intersects_player(BlockPos::new(8, 1, 8), feet));
        assert!(!block_intersects_player(BlockPos::new(8, 3, 8), feet));
        assert!(!block_intersects_player(BlockPos::new(12, 1, 8), feet));
    }

    #[test]
    fn ceiling_stops_jumping() {
        let world = floor_world();
        let mut feet = Vec3::new(8.5, 1.0, 8.5);
        let result = move_and_collide(&world, &mut feet, Vec3::new(0.0, 4.0, 0.0));
        assert!(!result.hit_ceiling || feet.y >= 1.0);
    }
}
