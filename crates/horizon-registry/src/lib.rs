pub mod block;
pub mod ids;
pub mod report;
mod generated;

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

pub use block::{BlockEntry, BlockPhysics, BlockStateEntry, CollisionShape, LocalAabb};
pub use ids::{
    BiomeId, BlockId, BlockStateId, EntityTypeId, ItemId, SoundEventId, DATA_VERSION, MC_VERSION,
    PROTOCOL_VERSION,
};
pub use report::{RegistryError, parse_blocks_report, parse_registries_report};

/// Unified 1.16.5 (Protocol 754) registry providing O(1) ID and name lookups.
#[derive(Debug, Clone)]
pub struct Registry {
    blocks: HashMap<BlockId, BlockEntry>,
    block_by_name: HashMap<String, BlockId>,
    block_states: HashMap<BlockStateId, BlockStateEntry>,
    items: HashMap<ItemId, String>,
    item_by_name: HashMap<String, ItemId>,
    entities: HashMap<EntityTypeId, String>,
    entity_by_name: HashMap<String, EntityTypeId>,
    biomes: HashMap<BiomeId, String>,
    biome_by_name: HashMap<String, BiomeId>,
    sounds: HashMap<SoundEventId, String>,
    sound_by_name: HashMap<String, SoundEventId>,
}

static GLOBAL_REGISTRY: OnceLock<Registry> = OnceLock::new();

impl Registry {
    /// Returns the process-wide shared registry initialized from build-time tables.
    pub fn global() -> &'static Self {
        GLOBAL_REGISTRY.get_or_init(Self::builtin)
    }

    /// True if this binary was compiled with full vanilla `1.16.5` data reports.
    pub const fn has_full_vanilla_reports() -> bool {
        generated::USING_FULL_VANILLA_REPORTS
    }

    /// Constructs a registry from the tables emitted by `build.rs`.
    pub fn builtin() -> Self {
        let mut reg = Self::empty();

        for &(id, name, default_state) in generated::BUILTIN_BLOCKS {
            let block_id = BlockId(id);
            let physics = BlockPhysics::for_block_name(name);
            reg.block_by_name.insert(name.to_owned(), block_id);
            reg.blocks.insert(
                block_id,
                BlockEntry {
                    id: block_id,
                    name: name.to_owned(),
                    default_state: BlockStateId(default_state),
                    physics,
                },
            );
        }

        for &(state_id, block_id, block_name, props) in generated::BUILTIN_BLOCK_STATES {
            let mut physics = BlockPhysics::for_block_name(block_name);
            apply_state_property_overrides(&mut physics, props);
            let properties = props
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            reg.block_states.insert(
                BlockStateId(state_id),
                BlockStateEntry {
                    id: BlockStateId(state_id),
                    block_id: BlockId(block_id),
                    block_name: block_name.to_owned(),
                    properties,
                    physics,
                },
            );
        }

        for &(id, name) in generated::BUILTIN_ITEMS {
            reg.items.insert(ItemId(id), name.to_owned());
            reg.item_by_name.insert(name.to_owned(), ItemId(id));
        }

        for &(id, name) in generated::BUILTIN_ENTITY_TYPES {
            reg.entities.insert(EntityTypeId(id), name.to_owned());
            reg.entity_by_name.insert(name.to_owned(), EntityTypeId(id));
        }

        for &(id, name) in generated::BUILTIN_BIOMES {
            reg.biomes.insert(BiomeId(id), name.to_owned());
            reg.biome_by_name.insert(name.to_owned(), BiomeId(id));
        }

        for &(id, name) in generated::BUILTIN_SOUND_EVENTS {
            reg.sounds.insert(SoundEventId(id), name.to_owned());
            reg.sound_by_name.insert(name.to_owned(), SoundEventId(id));
        }

        reg
    }

    /// Loads a full registry at runtime from vanilla `1.16.5` `blocks.json` and `registries.json`.
    pub fn from_vanilla_report_files(
        blocks_path: impl AsRef<Path>,
        registries_path: impl AsRef<Path>,
    ) -> Result<Self, RegistryError> {
        let blocks_json = std::fs::read_to_string(blocks_path)?;
        let registries_json = std::fs::read_to_string(registries_path)?;
        Self::from_vanilla_report_json(&blocks_json, &registries_json)
    }

    /// Parses vanilla `1.16.5` JSON reports directly from strings.
    pub fn from_vanilla_report_json(
        blocks_json: &str,
        registries_json: &str,
    ) -> Result<Self, RegistryError> {
        let blocks_report = parse_blocks_report(blocks_json)?;
        let registries_report = parse_registries_report(registries_json)?;

        let block_section = registries_report
            .get("minecraft:block")
            .ok_or(RegistryError::MissingRegistry("minecraft:block"))?;

        let mut reg = Self::empty();

        for (name, block_entry) in blocks_report {
            let block_id = BlockId(
                block_section
                    .entries
                    .get(&name)
                    .map(|e| e.protocol_id)
                    .unwrap_or(0),
            );
            let default_state = block_entry
                .states
                .iter()
                .find(|s| s.default)
                .or_else(|| block_entry.states.first())
                .map(|s| BlockStateId(s.id))
                .unwrap_or(BlockStateId(0));

            let base_physics = BlockPhysics::for_block_name(&name);
            reg.block_by_name.insert(name.clone(), block_id);
            reg.blocks.insert(
                block_id,
                BlockEntry {
                    id: block_id,
                    name: name.clone(),
                    default_state,
                    physics: base_physics,
                },
            );

            for st in block_entry.states {
                let mut state_physics = base_physics;
                let props_ref: Vec<(&str, &str)> = st
                    .properties
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                apply_state_property_overrides(&mut state_physics, &props_ref);

                let properties = st.properties.into_iter().collect();
                reg.block_states.insert(
                    BlockStateId(st.id),
                    BlockStateEntry {
                        id: BlockStateId(st.id),
                        block_id,
                        block_name: name.clone(),
                        properties,
                        physics: state_physics,
                    },
                );
            }
        }

        if let Some(sec) = registries_report.get("minecraft:item") {
            for (name, entry) in &sec.entries {
                let id = ItemId(entry.protocol_id);
                reg.items.insert(id, name.clone());
                reg.item_by_name.insert(name.clone(), id);
            }
        }

        if let Some(sec) = registries_report.get("minecraft:entity_type") {
            for (name, entry) in &sec.entries {
                let id = EntityTypeId(entry.protocol_id);
                reg.entities.insert(id, name.clone());
                reg.entity_by_name.insert(name.clone(), id);
            }
        }

        if let Some(sec) = registries_report.get("minecraft:sound_event") {
            for (name, entry) in &sec.entries {
                let id = SoundEventId(entry.protocol_id);
                reg.sounds.insert(id, name.clone());
                reg.sound_by_name.insert(name.clone(), id);
            }
        }

        for &(id, name) in generated::BUILTIN_BIOMES {
            reg.biomes.insert(BiomeId(id), name.to_owned());
            reg.biome_by_name.insert(name.to_owned(), BiomeId(id));
        }

        Ok(reg)
    }

    fn empty() -> Self {
        Self {
            blocks: HashMap::new(),
            block_by_name: HashMap::new(),
            block_states: HashMap::new(),
            items: HashMap::new(),
            item_by_name: HashMap::new(),
            entities: HashMap::new(),
            entity_by_name: HashMap::new(),
            biomes: HashMap::new(),
            biome_by_name: HashMap::new(),
            sounds: HashMap::new(),
            sound_by_name: HashMap::new(),
        }
    }

    #[inline]
    pub fn block(&self, id: BlockId) -> Option<&BlockEntry> {
        self.blocks.get(&id)
    }

    #[inline]
    pub fn block_by_name(&self, name: &str) -> Option<&BlockEntry> {
        self.block_by_name.get(name).and_then(|id| self.blocks.get(id))
    }

    #[inline]
    pub fn block_state(&self, id: BlockStateId) -> Option<&BlockStateEntry> {
        self.block_states.get(&id)
    }

    /// Fast physics lookup for hot tick-loop collision queries; defaults to air if unknown.
    #[inline]
    pub fn block_state_physics(&self, id: BlockStateId) -> BlockPhysics {
        self.block_states
            .get(&id)
            .map(|s| s.physics)
            .unwrap_or(BlockPhysics::AIR)
    }

    #[inline]
    pub fn item_name(&self, id: ItemId) -> Option<&str> {
        self.items.get(&id).map(String::as_str)
    }

    #[inline]
    pub fn item_by_name(&self, name: &str) -> Option<ItemId> {
        self.item_by_name.get(name).copied()
    }

    #[inline]
    pub fn entity_name(&self, id: EntityTypeId) -> Option<&str> {
        self.entities.get(&id).map(String::as_str)
    }

    #[inline]
    pub fn biome_name(&self, id: BiomeId) -> Option<&str> {
        self.biomes.get(&id).map(String::as_str)
    }

    #[inline]
    pub fn sound_name(&self, id: SoundEventId) -> Option<&str> {
        self.sounds.get(&id).map(String::as_str)
    }
}

fn apply_state_property_overrides(physics: &mut BlockPhysics, props: &[(&str, &str)]) {
    for &(k, v) in props {
        if k == "type" {
            match v {
                "top" => physics.collision_shape = CollisionShape::SlabTop,
                "bottom" => physics.collision_shape = CollisionShape::SlabBottom,
                "double" => {
                    physics.collision_shape = CollisionShape::FullCube;
                    physics.light_opacity = 15;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_and_data_version_match_1_16_5() {
        assert_eq!(PROTOCOL_VERSION, 754);
        assert_eq!(DATA_VERSION, 2586);
        assert_eq!(MC_VERSION, "1.16.5");
    }

    #[test]
    fn builtin_physics_constants_match_vanilla() {
        let reg = Registry::global();

        let air = reg.block_state(BlockStateId(0)).expect("air state 0 must exist");
        assert_eq!(air.block_name, "minecraft:air");
        assert!(air.physics.is_air);
        assert!(air.physics.collision_shape.is_empty());

        let ice = reg.block_by_name("minecraft:ice").unwrap();
        assert!((ice.physics.slipperiness - 0.98).abs() < 1e-7);

        let blue_ice = reg.block_by_name("minecraft:blue_ice").unwrap();
        assert!((blue_ice.physics.slipperiness - 0.989).abs() < 1e-7);

        let slime = reg.block_by_name("minecraft:slime_block").unwrap();
        assert!((slime.physics.slipperiness - 0.8).abs() < 1e-7);

        let soul_sand = reg.block_by_name("minecraft:soul_sand").unwrap();
        assert!((soul_sand.physics.speed_factor - 0.4).abs() < 1e-7);
        assert_eq!(soul_sand.physics.collision_shape, CollisionShape::SoulSand);

        let honey = reg.block_by_name("minecraft:honey_block").unwrap();
        assert!((honey.physics.speed_factor - 0.4).abs() < 1e-7);
        assert!((honey.physics.jump_factor - 0.5).abs() < 1e-7);
    }

    #[test]
    fn runtime_vanilla_report_loader_parses_slab_states() {
        let blocks_json = r#"{
            "minecraft:air": {
                "states": [{ "id": 0, "default": true }]
            },
            "minecraft:oak_slab": {
                "properties": { "type": ["top", "bottom", "double"] },
                "states": [
                    { "id": 8342, "properties": { "type": "top" } },
                    { "id": 8343, "default": true, "properties": { "type": "bottom" } },
                    { "id": 8344, "properties": { "type": "double" } }
                ]
            }
        }"#;

        let registries_json = r#"{
            "minecraft:block": {
                "default": "minecraft:air",
                "protocol_id": 1,
                "entries": {
                    "minecraft:air": { "protocol_id": 0 },
                    "minecraft:oak_slab": { "protocol_id": 447 }
                }
            }
        }"#;

        let reg = Registry::from_vanilla_report_json(blocks_json, registries_json).unwrap();
        assert_eq!(
            reg.block_by_name("minecraft:oak_slab").unwrap().default_state,
            BlockStateId(8343)
        );
        assert_eq!(
            reg.block_state_physics(BlockStateId(8342)).collision_shape,
            CollisionShape::SlabTop
        );
        assert_eq!(
            reg.block_state_physics(BlockStateId(8343)).collision_shape,
            CollisionShape::SlabBottom
        );
        assert_eq!(
            reg.block_state_physics(BlockStateId(8344)).collision_shape,
            CollisionShape::FullCube
        );
    }
}
