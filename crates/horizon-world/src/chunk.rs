use std::io::Cursor;

use horizon_protocol::{ChunkDataPacket, UpdateLightPacket};
use horizon_registry::{BiomeId, BlockStateId};

use crate::light::NibbleArray;
use crate::section::ChunkSection;
use crate::WorldError;

/// Number of vertical 16x16x16 block sections in 1.16.5 (`Y = 0..255`).
pub const CHUNK_SECTIONS: usize = 16;

/// Number of vertical light layers in 1.16.5 (`section -1` through `section 16`).
pub const LIGHT_LAYERS: usize = 18;

/// Number of 4x4x4 biome cells per chunk column in 1.16.5 (`4 * 64 * 4 = 1024`).
pub const BIOME_ARRAY_LEN: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    pub const fn from_block(bx: i32, bz: i32) -> Self {
        Self {
            x: bx >> 4,
            z: bz >> 4,
        }
    }
}

/// Complete 1.16.5 chunk column (`Y = 0..255`, 16 sections, 18 light layers, 1024 biomes).
#[derive(Debug, Clone)]
pub struct Chunk {
    pub pos: ChunkPos,
    sections: [Option<Box<ChunkSection>>; CHUNK_SECTIONS],
    /// Indexed `0..18`, where index `section_y + 1` maps `section_y in -1..=16`.
    sky_light: [Option<NibbleArray>; LIGHT_LAYERS],
    block_light: [Option<NibbleArray>; LIGHT_LAYERS],
    /// 1024-int 4x4x4 biome array.
    biomes: Box<[BiomeId; BIOME_ARRAY_LEN]>,
}

impl Chunk {
    pub fn empty(pos: ChunkPos) -> Self {
        Self {
            pos,
            sections: std::array::from_fn(|_| None),
            sky_light: std::array::from_fn(|_| None),
            block_light: std::array::from_fn(|_| None),
            biomes: Box::new([BiomeId(1); BIOME_ARRAY_LEN]), // default plains
        }
    }

    /// Applies a 1.16.5 `ChunkDataPacket (0x20)` to this chunk column.
    pub fn apply_chunk_data(&mut self, pkt: &ChunkDataPacket) -> Result<(), WorldError> {
        if pkt.full_chunk {
            if let Some(ref biomes) = pkt.biomes {
                if biomes.len() != BIOME_ARRAY_LEN {
                    return Err(WorldError::InvalidBiomeArrayLength(biomes.len()));
                }
                for (dst, &src) in self.biomes.iter_mut().zip(biomes.iter()) {
                    *dst = BiomeId(src as u16);
                }
            }
        }

        let mut cur = Cursor::new(pkt.data.as_slice());
        let mask = pkt.primary_bit_mask as u32;
        for section_y in 0..CHUNK_SECTIONS {
            if (mask & (1 << section_y)) != 0 {
                let sec = ChunkSection::decode(&mut cur)?;
                self.sections[section_y] = Some(Box::new(sec));
            } else if pkt.full_chunk {
                self.sections[section_y] = None;
            }
        }

        Ok(())
    }

    /// Applies a 1.16.5 `UpdateLightPacket (0x23)` to this chunk column's 18 light layers.
    pub fn apply_update_light(&mut self, pkt: &UpdateLightPacket) {
        let mut sky_iter = pkt.sky_light_arrays.iter();
        for layer in 0..LIGHT_LAYERS {
            let bit = 1u32 << layer;
            if (pkt.sky_light_mask as u32 & bit) != 0 {
                if let Some(&bytes) = sky_iter.next() {
                    self.sky_light[layer] = Some(NibbleArray::from_bytes(bytes));
                }
            } else if (pkt.empty_sky_light_mask as u32 & bit) != 0 {
                self.sky_light[layer] = Some(NibbleArray::filled(0));
            }
        }

        let mut block_iter = pkt.block_light_arrays.iter();
        for layer in 0..LIGHT_LAYERS {
            let bit = 1u32 << layer;
            if (pkt.block_light_mask as u32 & bit) != 0 {
                if let Some(&bytes) = block_iter.next() {
                    self.block_light[layer] = Some(NibbleArray::from_bytes(bytes));
                }
            } else if (pkt.empty_block_light_mask as u32 & bit) != 0 {
                self.block_light[layer] = Some(NibbleArray::filled(0));
            }
        }
    }

    #[inline]
    pub fn get_block(&self, x: usize, y: usize, z: usize) -> BlockStateId {
        if y >= 256 {
            return BlockStateId(0);
        }
        match &self.sections[y >> 4] {
            Some(sec) => sec.get_block(x & 15, y & 15, z & 15),
            None => BlockStateId(0),
        }
    }

    pub fn set_block(&mut self, x: usize, y: usize, z: usize, state: BlockStateId) {
        if y >= 256 {
            return;
        }
        let sec = self.sections[y >> 4].get_or_insert_with(|| Box::new(ChunkSection::empty()));
        sec.set_block(x & 15, y & 15, z & 15, state);
    }

    /// Reads 1.16.5 4x4x4 biome cell at chunk-local `(x, y, z)`.
    #[inline]
    pub fn get_biome(&self, x: usize, y: usize, z: usize) -> BiomeId {
        let bx = (x >> 2) & 3;
        let bz = (z >> 2) & 3;
        let by = (y.min(255) >> 2) & 63;
        self.biomes[(by << 4) | (bz << 2) | bx]
    }

    /// Reads skylight (`0..=15`) at chunk-local `(x, y, z)` (`y in 0..256`).
    #[inline]
    pub fn get_sky_light(&self, x: usize, y: usize, z: usize) -> u8 {
        if y >= 256 {
            return 15;
        }
        let layer = (y >> 4) + 1;
        self.sky_light[layer]
            .as_ref()
            .map(|arr| arr.get(x & 15, y & 15, z & 15))
            .unwrap_or(0)
    }

    /// Reads blocklight (`0..=15`) at chunk-local `(x, y, z)` (`y in 0..256`).
    #[inline]
    pub fn get_block_light(&self, x: usize, y: usize, z: usize) -> u8 {
        if y >= 256 {
            return 0;
        }
        let layer = (y >> 4) + 1;
        self.block_light[layer]
            .as_ref()
            .map(|arr| arr.get(x & 15, y & 15, z & 15))
            .unwrap_or(0)
    }

    pub fn section(&self, section_y: usize) -> Option<&ChunkSection> {
        self.sections.get(section_y).and_then(|s| s.as_deref())
    }
}
