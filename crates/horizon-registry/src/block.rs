use crate::ids::{BlockId, BlockStateId};

/// Axis-aligned bounding box in block-local coordinates `[min_x, min_y, min_z, max_x, max_y, max_z]`.
pub type LocalAabb = [f32; 6];

/// Static collision geometry for a blockstate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollisionShape {
    Empty,
    FullCube,
    SlabBottom,
    SlabTop,
    SoulSand,
    HoneyBlock,
    Custom(&'static [LocalAabb]),
}

impl CollisionShape {
    pub const FULL_CUBE_BOX: [LocalAabb; 1] = [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
    pub const SLAB_BOTTOM_BOX: [LocalAabb; 1] = [[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]];
    pub const SLAB_TOP_BOX: [LocalAabb; 1] = [[0.0, 0.5, 0.0, 1.0, 1.0, 1.0]];
    /// Vanilla 1.16.5 soul sand collision shape: Y = 0..14/16 (0.875).
    pub const SOUL_SAND_BOX: [LocalAabb; 1] = [[0.0, 0.0, 0.0, 1.0, 0.875, 1.0]];
    /// Vanilla 1.16.5 honey block collision shape: inset by 1/16 on X/Z, 15/16 tall.
    pub const HONEY_BLOCK_BOX: [LocalAabb; 1] = [[0.0625, 0.0, 0.0625, 0.9375, 0.9375, 0.9375]];

    #[inline]
    pub const fn boxes(self) -> &'static [LocalAabb] {
        match self {
            Self::Empty => &[],
            Self::FullCube => &Self::FULL_CUBE_BOX,
            Self::SlabBottom => &Self::SLAB_BOTTOM_BOX,
            Self::SlabTop => &Self::SLAB_TOP_BOX,
            Self::SoulSand => &Self::SOUL_SAND_BOX,
            Self::HoneyBlock => &Self::HONEY_BLOCK_BOX,
            Self::Custom(boxes) => boxes,
        }
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// Static physics and rendering properties for a 1.16.5 block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockPhysics {
    /// Vanilla default is `0.6`. Ice/packed_ice/frosted_ice = `0.98`, blue_ice = `0.989`, slime_block = `0.8`.
    pub slipperiness: f32,
    /// Vanilla default is `1.0`. Soul sand & honey block = `0.4`.
    pub speed_factor: f32,
    /// Vanilla default is `1.0`. Honey block = `0.5`.
    pub jump_factor: f32,
    pub light_emission: u8,
    pub light_opacity: u8,
    pub is_air: bool,
    pub is_solid: bool,
    pub is_liquid: bool,
    pub is_climbable: bool,
    pub collision_shape: CollisionShape,
}

impl BlockPhysics {
    pub const DEFAULT_SOLID: Self = Self {
        slipperiness: 0.6,
        speed_factor: 1.0,
        jump_factor: 1.0,
        light_emission: 0,
        light_opacity: 15,
        is_air: false,
        is_solid: true,
        is_liquid: false,
        is_climbable: false,
        collision_shape: CollisionShape::FullCube,
    };

    pub const AIR: Self = Self {
        slipperiness: 0.6,
        speed_factor: 1.0,
        jump_factor: 1.0,
        light_emission: 0,
        light_opacity: 0,
        is_air: true,
        is_solid: false,
        is_liquid: false,
        is_climbable: false,
        collision_shape: CollisionShape::Empty,
    };

    /// Derive exact 1.16.5 physics overrides from a namespaced block ID.
    pub fn for_block_name(name: &str) -> Self {
        match name {
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Self::AIR,
            "minecraft:water" => Self {
                light_opacity: 1,
                is_solid: false,
                is_liquid: true,
                collision_shape: CollisionShape::Empty,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:lava" => Self {
                light_emission: 15,
                light_opacity: 15,
                is_solid: false,
                is_liquid: true,
                collision_shape: CollisionShape::Empty,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:ice" | "minecraft:packed_ice" | "minecraft:frosted_ice" => Self {
                slipperiness: 0.98,
                light_opacity: 1,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:blue_ice" => Self {
                slipperiness: 0.989,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:slime_block" => Self {
                slipperiness: 0.8,
                light_opacity: 0,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:soul_sand" => Self {
                speed_factor: 0.4,
                collision_shape: CollisionShape::SoulSand,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:honey_block" => Self {
                speed_factor: 0.4,
                jump_factor: 0.5,
                light_opacity: 0,
                collision_shape: CollisionShape::HoneyBlock,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:ladder"
            | "minecraft:vine"
            | "minecraft:scaffolding"
            | "minecraft:weeping_vines"
            | "minecraft:weeping_vines_plant"
            | "minecraft:twisting_vines"
            | "minecraft:twisting_vines_plant" => Self {
                light_opacity: 0,
                is_solid: false,
                is_climbable: true,
                collision_shape: CollisionShape::Empty,
                ..Self::DEFAULT_SOLID
            },
            "minecraft:torch" | "minecraft:wall_torch" | "minecraft:lantern" | "minecraft:glowstone" => Self {
                light_emission: 15,
                light_opacity: if name == "minecraft:glowstone" { 15 } else { 0 },
                is_solid: name == "minecraft:glowstone",
                collision_shape: if name == "minecraft:glowstone" {
                    CollisionShape::FullCube
                } else {
                    CollisionShape::Empty
                },
                ..Self::DEFAULT_SOLID
            },
            _ if name.ends_with("_slab") => Self {
                light_opacity: 0,
                collision_shape: CollisionShape::SlabBottom,
                ..Self::DEFAULT_SOLID
            },
            _ => Self::DEFAULT_SOLID,
        }
    }
}

/// Metadata for a registered 1.16.5 block type.
#[derive(Debug, Clone)]
pub struct BlockEntry {
    pub id: BlockId,
    pub name: String,
    pub default_state: BlockStateId,
    pub physics: BlockPhysics,
}

/// Metadata for an individual 1.16.5 blockstate in the global palette.
#[derive(Debug, Clone)]
pub struct BlockStateEntry {
    pub id: BlockStateId,
    pub block_id: BlockId,
    pub block_name: String,
    pub properties: Vec<(String, String)>,
    pub physics: BlockPhysics,
}
