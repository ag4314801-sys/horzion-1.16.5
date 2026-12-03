use horizon_protocol::{ChunkDataPacket, EMPTY_NBT_COMPOUND};
use horizon_registry::BlockStateId;
use horizon_world::{ChunkSection, World, BIOME_ARRAY_LEN};

/// Builds a flat test world at `floor_y` filled with `floor_state` across chunks `(-1..=1, -1..=1)`.
pub fn build_flat_world(floor_y: usize, floor_state: BlockStateId) -> World {
    let mut world = World::new();
    let sec_y = floor_y >> 4;
    let local_y = floor_y & 15;

    let mut sec = ChunkSection::empty();
    for x in 0..16 {
        for z in 0..16 {
            sec.set_block(x, local_y, z, floor_state);
        }
    }
    let mut sec_bytes = Vec::new();
    sec.encode(&mut sec_bytes).unwrap();

    for cx in -1..=1 {
        for cz in -1..=1 {
            let pkt = ChunkDataPacket {
                chunk_x: cx,
                chunk_z: cz,
                full_chunk: true,
                primary_bit_mask: 1 << sec_y,
                heightmaps_nbt: EMPTY_NBT_COMPOUND.to_vec(),
                biomes: Some(vec![1i32; BIOME_ARRAY_LEN]),
                data: sec_bytes.clone(),
                block_entities_nbt: vec![],
            };
            world.apply_chunk_data(&pkt).unwrap();
        }
    }
    world
}
