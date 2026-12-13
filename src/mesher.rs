//! Chunk-section meshing: visible faces only, with atlas UVs and per-face
//! vertex shading. Opaque and water geometry are emitted as separate meshes so
//! water can use a transparent material.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::Mesh;

use crate::block::{ATLAS_COLS, ATLAS_ROWS, Block, Face, TILE_SIZE};
use crate::chunk::{BlockPos, SECTION_SIZE, SectionPos};
use crate::voxel_world::VoxelWorld;

#[derive(Default)]
pub struct SectionMesh {
    pub opaque: Option<Mesh>,
    pub water: Option<Mesh>,
    pub opaque_quads: usize,
    pub water_quads: usize,
}

impl SectionMesh {
    pub fn is_empty(&self) -> bool {
        self.opaque.is_none() && self.water.is_none()
    }

    pub fn quad_count(&self) -> usize {
        self.opaque_quads + self.water_quads
    }
}

#[derive(Default)]
struct MeshData {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
    quads: usize,
}

impl MeshData {
    fn push_quad(&mut self, local: [f32; 3], face: Face, tile: u16, shade: [f32; 4]) {
        let face_index = face.index();
        let normal = FACE_NORMALS[face_index];
        let base = self.positions.len() as u32;
        let (u0, v0, u1, v1) = tile_uv(tile);

        for corner in 0..4 {
            let offset = FACE_CORNERS[face_index][corner];
            self.positions.push([
                local[0] + offset[0],
                local[1] + offset[1],
                local[2] + offset[2],
            ]);
            self.normals.push(normal);
            let uv = FACE_UVS[face_index][corner];
            self.uvs
                .push([u0 + (u1 - u0) * uv[0], v0 + (v1 - v0) * uv[1]]);
            self.colors.push(shade);
        }

        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        self.quads += 1;
    }

    fn into_mesh(self) -> Option<Mesh> {
        if self.positions.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        if mesh
            .try_insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .is_err()
        {
            return None;
        }
        if mesh
            .try_insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .is_err()
        {
            return None;
        }
        if mesh
            .try_insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .is_err()
        {
            return None;
        }
        if mesh
            .try_insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .is_err()
        {
            return None;
        }
        mesh.insert_indices(Indices::U32(self.indices));
        Some(mesh)
    }
}

/// Build one section's render meshes. The returned vertex positions are local
/// to the section origin; the caller places the entity at that origin.
pub fn build_section_mesh(world: &VoxelWorld, pos: SectionPos) -> SectionMesh {
    if !pos.in_height() {
        return SectionMesh::default();
    }
    let [origin_x, origin_y, origin_z] = pos.origin();
    let mut opaque = MeshData::default();
    let mut water = MeshData::default();

    for local_y in 0..SECTION_SIZE {
        for local_z in 0..SECTION_SIZE {
            for local_x in 0..SECTION_SIZE {
                let block_pos = BlockPos::new(
                    origin_x + local_x as i32,
                    origin_y + local_y as i32,
                    origin_z + local_z as i32,
                );
                let block = world.get_block(block_pos);
                if block.is_air() {
                    continue;
                }

                let local = [local_x as f32, local_y as f32, local_z as f32];

                for face in Face::ALL {
                    let normal = face.normal();
                    let neighbor =
                        world.get_block(block_pos.offset(normal[0], normal[1], normal[2]));

                    if block == Block::Water {
                        // Water surfaces are only drawn against air. Adjacent
                        // water and solid blocks need no faces.
                        if !neighbor.is_air() {
                            continue;
                        }
                        water.push_quad(local, face, block.tile_for_face(face), FACE_SHADE_WATER);
                    } else {
                        // A face is visible unless the neighbour is opaque.
                        // Air and water do not occlude.
                        if neighbor.is_opaque() {
                            continue;
                        }
                        // Do not emit the unviewable world floor.
                        if block_pos.y == 0 && face == Face::NegY {
                            continue;
                        }
                        opaque.push_quad(local, face, block.tile_for_face(face), face_shade(face));
                    }
                }
            }
        }
    }

    SectionMesh {
        opaque_quads: opaque.quads,
        water_quads: water.quads,
        opaque: opaque.into_mesh(),
        water: water.into_mesh(),
    }
}

fn tile_uv(tile: u16) -> (f32, f32, f32, f32) {
    let tile = tile as u32;
    let col = tile % ATLAS_COLS;
    let row = tile / ATLAS_COLS;
    debug_assert!(row < ATLAS_ROWS);
    let tile_w = TILE_SIZE as f32 / (ATLAS_COLS * TILE_SIZE) as f32;
    let tile_h = TILE_SIZE as f32 / (ATLAS_ROWS * TILE_SIZE) as f32;
    // Inset by half a texel to avoid sampling neighbouring atlas tiles.
    let inset_u = 0.5 / (ATLAS_COLS * TILE_SIZE) as f32;
    let inset_v = 0.5 / (ATLAS_ROWS * TILE_SIZE) as f32;
    (
        col as f32 * tile_w + inset_u,
        row as f32 * tile_h + inset_v,
        (col + 1) as f32 * tile_w - inset_u,
        (row + 1) as f32 * tile_h - inset_v,
    )
}

fn face_shade(face: Face) -> [f32; 4] {
    match face {
        Face::PosY => [1.0, 1.0, 1.0, 1.0],
        Face::NegY => [0.55, 0.55, 0.55, 1.0],
        Face::PosX | Face::NegX => [0.80, 0.80, 0.80, 1.0],
        Face::PosZ | Face::NegZ => [0.90, 0.90, 0.90, 1.0],
    }
}

// Corner order for each face is counter-clockwise when viewed from outside.
const FACE_CORNERS: [[[f32; 3]; 4]; 6] = [
    // -X
    [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [0.0, 1.0, 0.0],
    ],
    // +X
    [
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 1.0, 1.0],
    ],
    // -Y
    [
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
    ],
    // +Y
    [
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 0.0],
    ],
    // -Z
    [
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ],
    // +Z
    [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ],
];

const FACE_NORMALS: [[f32; 3]; 6] = [
    [-1.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, -1.0],
    [0.0, 0.0, 1.0],
];

// Texture-space corners. V grows downward, matching image coordinates.
const FACE_UVS: [[[f32; 2]; 4]; 6] = [
    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
];

const FACE_SHADE_WATER: [f32; 4] = [0.82, 0.9, 1.0, 1.0];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::{Chunk, ChunkPos};

    fn test_world() -> (VoxelWorld, SectionPos) {
        let mut world = VoxelWorld::new(0);
        let chunk_pos = ChunkPos::new(0, 0);
        world.insert_chunk(chunk_pos, Chunk::new(chunk_pos));
        (world, SectionPos::new(0, 0, 0))
    }

    #[test]
    fn single_block_has_six_faces() {
        let (mut world, section) = test_world();
        assert!(world.set_block(BlockPos::new(5, 5, 5), Block::Stone));
        let mesh = build_section_mesh(&world, section);
        assert_eq!(mesh.quad_count(), 6);
        assert!(mesh.water.is_none());
        assert!(mesh.opaque.is_some());
    }

    #[test]
    fn shared_faces_are_culled() {
        let (mut world, section) = test_world();
        assert!(world.set_block(BlockPos::new(5, 5, 5), Block::Stone));
        assert!(world.set_block(BlockPos::new(6, 5, 5), Block::Stone));
        let mesh = build_section_mesh(&world, section);
        assert_eq!(mesh.quad_count(), 10);
    }

    #[test]
    fn water_uses_a_separate_mesh() {
        let (mut world, section) = test_world();
        assert!(world.set_block(BlockPos::new(5, 5, 5), Block::Water));
        let mesh = build_section_mesh(&world, section);
        assert_eq!(mesh.opaque_quads, 0);
        assert_eq!(mesh.water_quads, 6);
        assert!(mesh.opaque.is_none());
        assert!(mesh.water.is_some());
    }

    #[test]
    fn opaque_faces_show_through_water() {
        let (mut world, section) = test_world();
        assert!(world.set_block(BlockPos::new(5, 5, 5), Block::Stone));
        assert!(world.set_block(BlockPos::new(6, 5, 5), Block::Water));
        let mesh = build_section_mesh(&world, section);
        // Stone keeps all six faces; the water block contributes its other
        // five faces against air. The shared face between the two is hidden.
        assert_eq!(mesh.opaque_quads, 6);
        assert_eq!(mesh.water_quads, 5);
    }

    #[test]
    fn atlas_uvs_stay_inside_the_image() {
        for tile in 0..(ATLAS_COLS * ATLAS_ROWS) as u16 {
            let (u0, v0, u1, v1) = tile_uv(tile);
            assert!(u0 >= 0.0 && u0 < u1 && u1 <= 1.0);
            assert!(v0 >= 0.0 && v0 < v1 && v1 <= 1.0);
        }
    }
}
