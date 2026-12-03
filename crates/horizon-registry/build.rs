use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize)]
struct BlockReportEntry {
    states: Vec<BlockStateReportEntry>,
}

#[derive(Deserialize)]
struct BlockStateReportEntry {
    id: u16,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    properties: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RegistrySection {
    entries: BTreeMap<String, RegistryEntry>,
}

#[derive(Deserialize)]
struct RegistryEntry {
    protocol_id: u16,
}

fn main() {
    println!("cargo:rerun-if-env-changed=HORIZON_VANILLA_REPORTS_DIR");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let dest = out_dir.join("generated_registries.rs");
    let mut out = fs::File::create(&dest).expect("failed to create generated_registries.rs");

    if let Ok(reports_dir) = env::var("HORIZON_VANILLA_REPORTS_DIR") {
        let dir = PathBuf::from(reports_dir);
        let blocks_path = dir.join("blocks.json");
        let registries_path = dir.join("registries.json");
        println!("cargo:rerun-if-changed={}", blocks_path.display());
        println!("cargo:rerun-if-changed={}", registries_path.display());

        if blocks_path.exists() && registries_path.exists() {
            emit_from_vanilla_reports(&mut out, &blocks_path, &registries_path);
            return;
        }
    }

    emit_builtin_core_subset(&mut out);
}

fn emit_from_vanilla_reports(out: &mut fs::File, blocks_path: &PathBuf, registries_path: &PathBuf) {
    let blocks_raw = fs::read_to_string(blocks_path).expect("failed to read blocks.json");
    let regs_raw = fs::read_to_string(registries_path).expect("failed to read registries.json");

    let blocks: BTreeMap<String, BlockReportEntry> =
        serde_json::from_str(&blocks_raw).expect("invalid blocks.json");
    let regs: BTreeMap<String, RegistrySection> =
        serde_json::from_str(&regs_raw).expect("invalid registries.json");

    let block_ids = &regs["minecraft:block"].entries;

    writeln!(out, "pub const USING_FULL_VANILLA_REPORTS: bool = true;").unwrap();

    // Emit blocks
    writeln!(out, "pub const BUILTIN_BLOCKS: &[(u16, &str, u16)] = &[").unwrap();
    for (name, entry) in &blocks {
        let block_id = block_ids.get(name).map(|e| e.protocol_id).unwrap_or(0);
        let default_state = entry
            .states
            .iter()
            .find(|s| s.default)
            .or_else(|| entry.states.first())
            .map(|s| s.id)
            .unwrap_or(0);
        writeln!(out, "    ({block_id}, {name:?}, {default_state}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    // Emit blockstates
    writeln!(
        out,
        "pub const BUILTIN_BLOCK_STATES: &[(u16, u16, &str, &[(&str, &str)])] = &["
    )
    .unwrap();
    for (name, entry) in &blocks {
        let block_id = block_ids.get(name).map(|e| e.protocol_id).unwrap_or(0);
        for st in &entry.states {
            write!(out, "    ({}, {}, {:?}, &[", st.id, block_id, name).unwrap();
            for (k, v) in &st.properties {
                write!(out, "({k:?}, {v:?}), ").unwrap();
            }
            writeln!(out, "]),").unwrap();
        }
    }
    writeln!(out, "];").unwrap();

    emit_simple_registry(out, "BUILTIN_ITEMS", regs.get("minecraft:item"));
    emit_simple_registry(out, "BUILTIN_ENTITY_TYPES", regs.get("minecraft:entity_type"));
    emit_simple_registry(out, "BUILTIN_SOUND_EVENTS", regs.get("minecraft:sound_event"));
    emit_builtin_biomes(out);
}

fn emit_simple_registry(out: &mut fs::File, const_name: &str, section: Option<&RegistrySection>) {
    writeln!(out, "pub const {const_name}: &[(u16, &str)] = &[").unwrap();
    if let Some(sec) = section {
        let mut pairs: Vec<(u16, &str)> = sec
            .entries
            .iter()
            .map(|(k, v)| (v.protocol_id, k.as_str()))
            .collect();
        pairs.sort_by_key(|(id, _)| *id);
        for (id, name) in pairs {
            writeln!(out, "    ({id}, {name:?}),").unwrap();
        }
    }
    writeln!(out, "];").unwrap();
}

/// Canonical 1.16.5 core subset used when `HORIZON_VANILLA_REPORTS_DIR` is unset.
fn emit_builtin_core_subset(out: &mut fs::File) {
    writeln!(out, "pub const USING_FULL_VANILLA_REPORTS: bool = false;").unwrap();

    // Exact 1.16.5 (Protocol 754) block IDs & default blockstate IDs for core physics/world blocks.
    writeln!(
        out,
        r#"
pub const BUILTIN_BLOCKS: &[(u16, &str, u16)] = &[
    (0, "minecraft:air", 0),
    (1, "minecraft:stone", 1),
    (8, "minecraft:grass_block", 9),
    (9, "minecraft:dirt", 10),
    (12, "minecraft:cobblestone", 14),
    (13, "minecraft:oak_planks", 15),
    (25, "minecraft:bedrock", 33),
    (26, "minecraft:water", 34),
    (27, "minecraft:lava", 50),
    (28, "minecraft:sand", 66),
    (166, "minecraft:ladder", 3588),
    (194, "minecraft:ice", 3901),
    (213, "minecraft:soul_sand", 4096),
    (214, "minecraft:glowstone", 4097),
    (386, "minecraft:slime_block", 7928),
    (412, "minecraft:packed_ice", 8154),
    (447, "minecraft:oak_slab", 8343),
    (616, "minecraft:blue_ice", 10200),
    (739, "minecraft:honey_block", 16002),
];

pub const BUILTIN_BLOCK_STATES: &[(u16, u16, &str, &[(&str, &str)])] = &[
    (0, 0, "minecraft:air", &[]),
    (1, 1, "minecraft:stone", &[]),
    (8, 8, "minecraft:grass_block", &[("snowy", "true")]),
    (9, 8, "minecraft:grass_block", &[("snowy", "false")]),
    (10, 9, "minecraft:dirt", &[]),
    (14, 12, "minecraft:cobblestone", &[]),
    (15, 13, "minecraft:oak_planks", &[]),
    (33, 25, "minecraft:bedrock", &[]),
    (34, 26, "minecraft:water", &[("level", "0")]),
    (50, 27, "minecraft:lava", &[("level", "0")]),
    (66, 28, "minecraft:sand", &[]),
    (3588, 166, "minecraft:ladder", &[("facing", "north"), ("waterlogged", "false")]),
    (3901, 194, "minecraft:ice", &[]),
    (4096, 213, "minecraft:soul_sand", &[]),
    (4097, 214, "minecraft:glowstone", &[]),
    (7928, 386, "minecraft:slime_block", &[]),
    (8154, 412, "minecraft:packed_ice", &[]),
    (8342, 447, "minecraft:oak_slab", &[("type", "top"), ("waterlogged", "false")]),
    (8343, 447, "minecraft:oak_slab", &[("type", "bottom"), ("waterlogged", "false")]),
    (8344, 447, "minecraft:oak_slab", &[("type", "double"), ("waterlogged", "false")]),
    (10200, 616, "minecraft:blue_ice", &[]),
    (16002, 739, "minecraft:honey_block", &[]),
];

pub const BUILTIN_ITEMS: &[(u16, &str)] = &[
    (0, "minecraft:air"),
    (1, "minecraft:stone"),
    (8, "minecraft:grass_block"),
    (9, "minecraft:dirt"),
    (14, "minecraft:cobblestone"),
    (607, "minecraft:diamond_sword"),
    (612, "minecraft:netherite_sword"),
];

pub const BUILTIN_ENTITY_TYPES: &[(u16, &str)] = &[
    (106, "minecraft:player"),
    (98, "minecraft:zombie"),
    (75, "minecraft:skeleton"),
    (13, "minecraft:creeper"),
    (37, "minecraft:item"),
];

pub const BUILTIN_SOUND_EVENTS: &[(u16, &str)] = &[
    (0, "minecraft:ambient.cave"),
    (617, "minecraft:entity.player.attack.crit"),
    (618, "minecraft:entity.player.attack.knockback"),
    (621, "minecraft:entity.player.attack.sweep"),
];
"#
    )
    .unwrap();

    emit_builtin_biomes(out);
}

fn emit_builtin_biomes(out: &mut fs::File) {
    // Exact 1.16.5 numeric biome IDs used in Chunk Data 1024-int biome arrays.
    writeln!(
        out,
        r#"
pub const BUILTIN_BIOMES: &[(u16, &str)] = &[
    (0, "minecraft:ocean"),
    (1, "minecraft:plains"),
    (2, "minecraft:desert"),
    (3, "minecraft:mountains"),
    (4, "minecraft:forest"),
    (5, "minecraft:taiga"),
    (6, "minecraft:swamp"),
    (7, "minecraft:river"),
    (8, "minecraft:nether_wastes"),
    (9, "minecraft:the_end"),
    (127, "minecraft:the_void"),
    (170, "minecraft:soul_sand_valley"),
    (171, "minecraft:crimson_forest"),
    (172, "minecraft:warped_forest"),
    (173, "minecraft:basalt_deltas"),
];
"#
    )
    .unwrap();
}
