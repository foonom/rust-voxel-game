//! Voxel ray casting with the Amanatides-Woo grid traversal algorithm.

use bevy::math::{IVec3, Vec3};

use crate::block::Block;
use crate::chunk::BlockPos;
use crate::voxel_world::VoxelWorld;

#[derive(Clone, Copy, Debug)]
pub struct BlockHit {
    pub pos: BlockPos,
    /// Face normal pointing out of the hit block, toward the ray origin.
    pub normal: IVec3,
    pub block: Block,
    pub distance: f32,
}

/// Cast a ray through the voxel grid. Water and air are ignored.
pub fn raycast(
    world: &VoxelWorld,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<BlockHit> {
    if max_distance <= 0.0 || direction.length_squared() < 1e-8 {
        return None;
    }
    let dir = direction.normalize();
    let mut cell = IVec3::new(
        origin.x.floor() as i32,
        origin.y.floor() as i32,
        origin.z.floor() as i32,
    );

    let step = IVec3::new(
        if dir.x > 0.0 {
            1
        } else if dir.x < 0.0 {
            -1
        } else {
            0
        },
        if dir.y > 0.0 {
            1
        } else if dir.y < 0.0 {
            -1
        } else {
            0
        },
        if dir.z > 0.0 {
            1
        } else if dir.z < 0.0 {
            -1
        } else {
            0
        },
    );

    let mut t_max = Vec3::splat(f32::INFINITY);
    for axis in 0..3 {
        if dir[axis] > 0.0 {
            t_max[axis] = ((cell[axis] + 1) as f32 - origin[axis]) / dir[axis];
        } else if dir[axis] < 0.0 {
            t_max[axis] = (cell[axis] as f32 - origin[axis]) / dir[axis];
        }
    }
    let t_delta = Vec3::new(
        if dir.x.abs() > 1e-8 {
            1.0 / dir.x.abs()
        } else {
            f32::INFINITY
        },
        if dir.y.abs() > 1e-8 {
            1.0 / dir.y.abs()
        } else {
            f32::INFINITY
        },
        if dir.z.abs() > 1e-8 {
            1.0 / dir.z.abs()
        } else {
            f32::INFINITY
        },
    );

    // The starting cell is intentionally skipped: the camera should never be
    // considered to be inside the block it is looking at.
    for _ in 0..256 {
        let (normal, travelled) = if t_max.x <= t_max.y && t_max.x <= t_max.z {
            cell.x += step.x;
            let travelled = t_max.x;
            t_max.x += t_delta.x;
            (IVec3::new(-step.x, 0, 0), travelled)
        } else if t_max.y <= t_max.z {
            cell.y += step.y;
            let travelled = t_max.y;
            t_max.y += t_delta.y;
            (IVec3::new(0, -step.y, 0), travelled)
        } else {
            cell.z += step.z;
            let travelled = t_max.z;
            t_max.z += t_delta.z;
            (IVec3::new(0, 0, -step.z), travelled)
        };

        if travelled > max_distance || !travelled.is_finite() {
            break;
        }

        let pos = BlockPos::new(cell.x, cell.y, cell.z);
        let block = world.get_block(pos);
        if block.is_targetable() {
            return Some(BlockHit {
                pos,
                normal,
                block,
                distance: travelled,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::{Chunk, ChunkPos};

    fn test_world() -> VoxelWorld {
        let mut world = VoxelWorld::new(0);
        let pos = ChunkPos::new(0, 0);
        world.insert_chunk(pos, Chunk::new(pos));
        world
    }

    #[test]
    fn hits_the_nearest_block() {
        let mut world = test_world();
        assert!(world.set_block(BlockPos::new(3, 0, 0), Block::Stone));
        let hit = raycast(&world, Vec3::new(0.5, 0.5, 0.5), Vec3::X, 6.0).expect("ray should hit");
        assert_eq!(hit.pos, BlockPos::new(3, 0, 0));
        assert_eq!(hit.normal, IVec3::NEG_X);
        assert!((hit.distance - 2.5).abs() < 1e-4);
    }

    #[test]
    fn ignores_water() {
        let mut world = test_world();
        assert!(world.set_block(BlockPos::new(1, 0, 0), Block::Water));
        assert!(world.set_block(BlockPos::new(2, 0, 0), Block::Stone));
        let hit = raycast(&world, Vec3::new(0.5, 0.5, 0.5), Vec3::X, 6.0)
            .expect("ray should pass through water");
        assert_eq!(hit.pos, BlockPos::new(2, 0, 0));
    }

    #[test]
    fn respects_reach() {
        let mut world = test_world();
        assert!(world.set_block(BlockPos::new(5, 0, 0), Block::Stone));
        assert!(raycast(&world, Vec3::new(0.5, 0.5, 0.5), Vec3::X, 3.0).is_none());
    }

    #[test]
    fn diagonal_rays_work() {
        let mut world = test_world();
        assert!(world.set_block(BlockPos::new(2, 2, 2), Block::Stone));
        let hit = raycast(
            &world,
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(1.0, 1.0, 1.0),
            6.0,
        )
        .expect("diagonal ray should hit");
        assert_eq!(hit.pos, BlockPos::new(2, 2, 2));
    }
}
