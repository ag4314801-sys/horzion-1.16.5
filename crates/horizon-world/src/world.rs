use std::collections::HashMap;

use horizon_protocol::{BlockChangePacket, ChunkDataPacket, UnloadChunkPacket, UpdateLightPacket};
use horizon_registry::{BiomeId, BlockStateId};

use crate::chunk::{Chunk, ChunkPos};
use crate::WorldError;

/// Compact world store holding loaded 1.16.5 chunk columns.
#[derive(Debug, Default)]
pub struct World {
    chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    pub fn new() -> Self {
        Self {
            chunks: HashMap::new(),
        }
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn chunk(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }

    pub fn apply_chunk_data(&mut self, pkt: &ChunkDataPacket) -> Result<(), WorldError> {
        let pos = ChunkPos::new(pkt.chunk_x, pkt.chunk_z);
        let chunk = self
            .chunks
            .entry(pos)
            .or_insert_with(|| Chunk::empty(pos));
        chunk.apply_chunk_data(pkt)
    }

    pub fn apply_update_light(&mut self, pkt: &UpdateLightPacket) {
        let pos = ChunkPos::new(pkt.chunk_x, pkt.chunk_z);
        let chunk = self
            .chunks
            .entry(pos)
            .or_insert_with(|| Chunk::empty(pos));
        chunk.apply_update_light(pkt);
    }

    pub fn unload_chunk(&mut self, pkt: &UnloadChunkPacket) {
        self.chunks.remove(&ChunkPos::new(pkt.chunk_x, pkt.chunk_z));
    }

    pub fn apply_block_change(&mut self, pkt: &BlockChangePacket) {
        if pkt.pos.y < 0 || pkt.pos.y >= 256 {
            return;
        }
        let cpos = ChunkPos::from_block(pkt.pos.x, pkt.pos.z);
        if let Some(chunk) = self.chunks.get_mut(&cpos) {
            chunk.set_block(
                (pkt.pos.x & 15) as usize,
                pkt.pos.y as usize,
                (pkt.pos.z & 15) as usize,
                BlockStateId(pkt.block_state_id as u16),
            );
        }
    }

    #[inline]
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> BlockStateId {
        if !(0..256).contains(&y) {
            return BlockStateId(0);
        }
        let cpos = ChunkPos::from_block(x, z);
        self.chunks
            .get(&cpos)
            .map(|c| c.get_block((x & 15) as usize, y as usize, (z & 15) as usize))
            .unwrap_or(BlockStateId(0))
    }

    #[inline]
    pub fn get_biome(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let cpos = ChunkPos::from_block(x, z);
        self.chunks
            .get(&cpos)
            .map(|c| c.get_biome((x & 15) as usize, y.clamp(0, 255) as usize, (z & 15) as usize))
            .unwrap_or(BiomeId(1))
    }

    #[inline]
    pub fn get_sky_light(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return 0;
        }
        if y >= 256 {
            return 15;
        }
        let cpos = ChunkPos::from_block(x, z);
        self.chunks
            .get(&cpos)
            .map(|c| c.get_sky_light((x & 15) as usize, y as usize, (z & 15) as usize))
            .unwrap_or(0)
    }

    #[inline]
    pub fn get_block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        if !(0..256).contains(&y) {
            return 0;
        }
        let cpos = ChunkPos::from_block(x, z);
        self.chunks
            .get(&cpos)
            .map(|c| c.get_block_light((x & 15) as usize, y as usize, (z & 15) as usize))
            .unwrap_or(0)
    }
}
