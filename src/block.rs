//! Block definitions and texture-atlas tile mapping.
//!
//! The atlas is an 8x8 grid of 16px tiles. Tile indices are stable and are
//! shared by the chunk mesher and the hotbar UI.

pub const ATLAS_COLS: u32 = 8;
pub const ATLAS_ROWS: u32 = 8;
pub const TILE_SIZE: u32 = 16;

/// Every block kind. Explicit discriminants are part of the save format, so
/// new blocks must be appended rather than inserted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Block {
    #[default]
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Cobblestone = 4,
    Sand = 5,
    Sandstone = 6,
    Snow = 7,
    SnowyGrass = 8,
    Log = 9,
    Leaves = 10,
    Planks = 11,
    Bedrock = 12,
    Water = 13,
    CoalOre = 14,
    IronOre = 15,
    Cactus = 16,
    Brick = 17,
    Gravel = 18,
}

/// Stable atlas tile ids.
pub mod tiles {
    pub const GRASS_TOP: u16 = 0;
    pub const GRASS_SIDE: u16 = 1;
    pub const DIRT: u16 = 2;
    pub const STONE: u16 = 3;
    pub const COBBLESTONE: u16 = 4;
    pub const SAND: u16 = 5;
    pub const SANDSTONE: u16 = 6;
    pub const SNOW: u16 = 7;
    pub const SNOWY_GRASS_SIDE: u16 = 8;
    pub const LOG_SIDE: u16 = 9;
    pub const LOG_TOP: u16 = 10;
    pub const LEAVES: u16 = 11;
    pub const PLANKS: u16 = 12;
    pub const BEDROCK: u16 = 13;
    pub const WATER: u16 = 14;
    pub const COAL_ORE: u16 = 15;
    pub const IRON_ORE: u16 = 16;
    pub const CACTUS_SIDE: u16 = 17;
    pub const CACTUS_TOP: u16 = 18;
    pub const BRICK: u16 = 19;
    pub const GRAVEL: u16 = 20;
}

impl Block {
    pub const COUNT: usize = 19;

    pub const ALL: [Block; Self::COUNT] = [
        Block::Air,
        Block::Grass,
        Block::Dirt,
        Block::Stone,
        Block::Cobblestone,
        Block::Sand,
        Block::Sandstone,
        Block::Snow,
        Block::SnowyGrass,
        Block::Log,
        Block::Leaves,
        Block::Planks,
        Block::Bedrock,
        Block::Water,
        Block::CoalOre,
        Block::IronOre,
        Block::Cactus,
        Block::Brick,
        Block::Gravel,
    ];

    /// The nine blocks available in the hotbar, in slot order.
    pub const HOTBAR: [Block; 9] = [
        Block::Grass,
        Block::Dirt,
        Block::Stone,
        Block::Cobblestone,
        Block::Planks,
        Block::Log,
        Block::Leaves,
        Block::Sand,
        Block::Brick,
    ];

    #[inline]
    pub const fn is_air(self) -> bool {
        matches!(self, Block::Air)
    }

    #[inline]
    pub const fn is_liquid(self) -> bool {
        matches!(self, Block::Water)
    }

    /// Blocks that stop a player and hide the faces of neighbouring blocks.
    #[inline]
    pub const fn is_solid(self) -> bool {
        !self.is_air() && !self.is_liquid()
    }

    /// Alias with intent: opaque blocks cull adjacent faces.
    #[inline]
    pub const fn is_opaque(self) -> bool {
        self.is_solid()
    }

    /// Can the crosshair select this block?
    #[inline]
    pub const fn is_targetable(self) -> bool {
        self.is_solid()
    }

    #[inline]
    pub const fn is_breakable(self) -> bool {
        self.is_solid() && !matches!(self, Block::Bedrock)
    }

    #[inline]
    pub const fn is_replaceable(self) -> bool {
        matches!(self, Block::Air | Block::Water)
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Block::Air => "Air",
            Block::Grass => "Grass",
            Block::Dirt => "Dirt",
            Block::Stone => "Stone",
            Block::Cobblestone => "Cobblestone",
            Block::Sand => "Sand",
            Block::Sandstone => "Sandstone",
            Block::Snow => "Snow",
            Block::SnowyGrass => "Snowy Grass",
            Block::Log => "Oak Log",
            Block::Leaves => "Oak Leaves",
            Block::Planks => "Oak Planks",
            Block::Bedrock => "Bedrock",
            Block::Water => "Water",
            Block::CoalOre => "Coal Ore",
            Block::IronOre => "Iron Ore",
            Block::Cactus => "Cactus",
            Block::Brick => "Bricks",
            Block::Gravel => "Gravel",
        }
    }

    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Block::Air),
            1 => Some(Block::Grass),
            2 => Some(Block::Dirt),
            3 => Some(Block::Stone),
            4 => Some(Block::Cobblestone),
            5 => Some(Block::Sand),
            6 => Some(Block::Sandstone),
            7 => Some(Block::Snow),
            8 => Some(Block::SnowyGrass),
            9 => Some(Block::Log),
            10 => Some(Block::Leaves),
            11 => Some(Block::Planks),
            12 => Some(Block::Bedrock),
            13 => Some(Block::Water),
            14 => Some(Block::CoalOre),
            15 => Some(Block::IronOre),
            16 => Some(Block::Cactus),
            17 => Some(Block::Brick),
            18 => Some(Block::Gravel),
            _ => None,
        }
    }

    /// Tile shown on a particular face. Block-mesh order is used so that the
    /// same function can feed any mesher: [-X, +X, -Y, +Y, -Z, +Z].
    pub const fn tile_for_face(self, face: Face) -> u16 {
        use tiles::*;
        let top = matches!(face, Face::PosY);
        let bottom = matches!(face, Face::NegY);
        match self {
            Block::Air => STONE,
            Block::Grass => {
                if top {
                    GRASS_TOP
                } else if bottom {
                    DIRT
                } else {
                    GRASS_SIDE
                }
            }
            Block::Dirt => DIRT,
            Block::Stone => STONE,
            Block::Cobblestone => COBBLESTONE,
            Block::Sand => SAND,
            Block::Sandstone => SANDSTONE,
            Block::Snow => SNOW,
            Block::SnowyGrass => {
                if top {
                    SNOW
                } else if bottom {
                    DIRT
                } else {
                    SNOWY_GRASS_SIDE
                }
            }
            Block::Log => {
                if top || bottom {
                    LOG_TOP
                } else {
                    LOG_SIDE
                }
            }
            Block::Leaves => LEAVES,
            Block::Planks => PLANKS,
            Block::Bedrock => BEDROCK,
            Block::Water => WATER,
            Block::CoalOre => COAL_ORE,
            Block::IronOre => IRON_ORE,
            Block::Cactus => {
                if top || bottom {
                    CACTUS_TOP
                } else {
                    CACTUS_SIDE
                }
            }
            Block::Brick => BRICK,
            Block::Gravel => GRAVEL,
        }
    }

    /// Tile used for the flat hotbar icon.
    pub const fn icon_tile(self) -> u16 {
        match self {
            Block::Grass | Block::SnowyGrass => self.tile_for_face(Face::PosY),
            _ => self.tile_for_face(Face::NegZ),
        }
    }
}

/// Face order is stable: it matches block-mesh's right-handed Y-up order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Face {
    NegX = 0,
    PosX = 1,
    NegY = 2,
    PosY = 3,
    NegZ = 4,
    PosZ = 5,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::NegX,
        Face::PosX,
        Face::NegY,
        Face::PosY,
        Face::NegZ,
        Face::PosZ,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn normal(self) -> [i32; 3] {
        match self {
            Face::NegX => [-1, 0, 0],
            Face::PosX => [1, 0, 0],
            Face::NegY => [0, -1, 0],
            Face::PosY => [0, 1, 0],
            Face::NegZ => [0, 0, -1],
            Face::PosZ => [0, 0, 1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_round_trips_through_u8() {
        for block in Block::ALL {
            assert_eq!(Block::from_u8(block as u8), Some(block));
        }
    }

    #[test]
    fn hotbar_blocks_are_placeable() {
        for block in Block::HOTBAR {
            assert!(block.is_solid());
            assert!(block.is_targetable());
            assert!(block.is_breakable());
        }
    }

    #[test]
    fn tile_ids_fit_the_atlas() {
        let tile_count = ATLAS_COLS * ATLAS_ROWS;
        for block in Block::ALL {
            for face in Face::ALL {
                assert!((block.tile_for_face(face) as u32) < tile_count);
            }
        }
    }
}
