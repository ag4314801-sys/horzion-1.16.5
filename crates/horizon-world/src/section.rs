use std::io::{Cursor, Write};

use horizon_protocol::codec::{read_i16, read_u8, read_u64};
use horizon_protocol::varint::{read_varint, write_varint};
use horizon_registry::BlockStateId;

use crate::WorldError;

/// Number of blocks in a 16x16x16 chunk section.
pub const SECTION_VOLUME: usize = 4096;

/// Paletted 16x16x16 block container matching Minecraft 1.16.5 (non-spanning 64-bit longs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSection {
    non_air_count: u16,
    bits_per_block: u8,
    /// `Some(palette)` for indirect palettes (4..=8 bpb); `None` for direct/global palette (>=9 bpb).
    palette: Option<Vec<BlockStateId>>,
    /// Packed 64-bit entries where values NEVER span across `u64` boundaries (1.16+ format).
    data: Vec<u64>,
}

impl ChunkSection {
    /// Creates an empty all-air section with minimal memory footprint.
    pub fn empty() -> Self {
        let bits = 4u8;
        let values_per_long = 64 / bits as usize;
        let long_count = SECTION_VOLUME.div_ceil(values_per_long);
        Self {
            non_air_count: 0,
            bits_per_block: bits,
            palette: Some(vec![BlockStateId(0)]),
            data: vec![0u64; long_count],
        }
    }

    #[inline]
    pub fn block_index(x: usize, y: usize, z: usize) -> usize {
        ((y & 15) << 8) | ((z & 15) << 4) | (x & 15)
    }

    #[inline]
    pub fn non_air_count(&self) -> u16 {
        self.non_air_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.non_air_count == 0
    }

    /// Reads a blockstate at section-local `(x, y, z)` in `0..16`.
    #[inline]
    pub fn get_block(&self, x: usize, y: usize, z: usize) -> BlockStateId {
        if self.data.is_empty() {
            return BlockStateId(0);
        }
        let bits = self.bits_per_block as usize;
        let values_per_long = 64 / bits;
        let idx = Self::block_index(x, y, z);
        let long_idx = idx / values_per_long;
        let bit_offset = (idx % values_per_long) * bits;
        let mask = (1u64 << bits) - 1;
        let raw = ((self.data[long_idx] >> bit_offset) & mask) as usize;

        match &self.palette {
            Some(pal) => pal.get(raw).copied().unwrap_or(BlockStateId(0)),
            None => BlockStateId(raw as u16),
        }
    }

    /// Sets a blockstate at section-local `(x, y, z)` in `0..16`, growing palette/bit-width as needed.
    pub fn set_block(&mut self, x: usize, y: usize, z: usize, state: BlockStateId) {
        let prev = self.get_block(x, y, z);
        if prev == state {
            return;
        }
        if prev.0 == 0 && state.0 != 0 {
            self.non_air_count = self.non_air_count.saturating_add(1);
        } else if prev.0 != 0 && state.0 == 0 {
            self.non_air_count = self.non_air_count.saturating_sub(1);
        }

        let entry_val = self.ensure_palette_index(state);
        let bits = self.bits_per_block as usize;
        let values_per_long = 64 / bits;
        let idx = Self::block_index(x, y, z);
        let long_idx = idx / values_per_long;
        let bit_offset = (idx % values_per_long) * bits;
        let mask = (1u64 << bits) - 1;

        self.data[long_idx] = (self.data[long_idx] & !(mask << bit_offset))
            | (((entry_val as u64) & mask) << bit_offset);
    }

    fn ensure_palette_index(&mut self, state: BlockStateId) -> usize {
        if let Some(ref mut pal) = self.palette {
            if let Some(pos) = pal.iter().position(|&s| s == state) {
                return pos;
            }
            let new_idx = pal.len();
            pal.push(state);
            let max_entries = 1usize << self.bits_per_block;
            if new_idx >= max_entries {
                if self.bits_per_block < 8 {
                    self.repack(self.bits_per_block + 1, false);
                } else {
                    self.repack(15, true);
                    return state.0 as usize;
                }
            }
            new_idx
        } else {
            state.0 as usize
        }
    }

    fn repack(&mut self, new_bits: u8, to_direct: bool) {
        let mut unpacked = [BlockStateId(0); SECTION_VOLUME];
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    unpacked[Self::block_index(x, y, z)] = self.get_block(x, y, z);
                }
            }
        }

        let values_per_long = 64 / new_bits as usize;
        let long_count = SECTION_VOLUME.div_ceil(values_per_long);
        let mut new_data = vec![0u64; long_count];
        let mask = (1u64 << new_bits) - 1;

        if to_direct {
            self.palette = None;
            for (idx, state) in unpacked.iter().enumerate() {
                let long_idx = idx / values_per_long;
                let bit_offset = (idx % values_per_long) * (new_bits as usize);
                new_data[long_idx] |= ((state.0 as u64) & mask) << bit_offset;
            }
        } else {
            let pal = self.palette.as_ref().unwrap();
            for (idx, state) in unpacked.iter().enumerate() {
                let pal_idx = pal.iter().position(|&s| s == *state).unwrap_or(0) as u64;
                let long_idx = idx / values_per_long;
                let bit_offset = (idx % values_per_long) * (new_bits as usize);
                new_data[long_idx] |= (pal_idx & mask) << bit_offset;
            }
        }

        self.bits_per_block = new_bits;
        self.data = new_data;
    }

    /// Decodes a single 1.16.5 chunk section from a `ChunkDataPacket::data` cursor.
    pub fn decode(cursor: &mut Cursor<&[u8]>) -> Result<Self, WorldError> {
        let non_air_count = read_i16(cursor)?.max(0) as u16;
        let raw_bpb = read_u8(cursor)?;

        let (bits_per_block, palette) = if raw_bpb <= 8 {
            let effective_bits = raw_bpb.max(4);
            let palette_len = read_varint(cursor)?.max(0) as usize;
            let mut pal = Vec::with_capacity(palette_len);
            for _ in 0..palette_len {
                pal.push(BlockStateId(read_varint(cursor)? as u16));
            }
            (effective_bits, Some(pal))
        } else {
            // Direct (global) palette in 1.16.5 uses ceil(log2(17111)) = 15 bits (or raw_bpb).
            (raw_bpb.clamp(9, 15), None)
        };

        let data_len = read_varint(cursor)?.max(0) as usize;
        let values_per_long = 64 / bits_per_block as usize;
        let expected_longs = SECTION_VOLUME.div_ceil(values_per_long);
        if data_len < expected_longs {
            return Err(WorldError::InvalidSectionDataLength {
                expected: expected_longs,
                actual: data_len,
            });
        }

        let mut data = Vec::with_capacity(data_len);
        for _ in 0..data_len {
            data.push(read_u64(cursor)?);
        }

        Ok(Self {
            non_air_count,
            bits_per_block,
            palette,
            data,
        })
    }

    /// Encodes this section in exact 1.16.5 wire format (useful for tests and local loopback).
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), WorldError> {
        out.write_all(&(self.non_air_count as i16).to_be_bytes())?;
        out.write_all(&[self.bits_per_block])?;
        if let Some(ref pal) = self.palette {
            write_varint(out, pal.len() as i32)?;
            for &state in pal {
                write_varint(out, state.0 as i32)?;
            }
        }
        write_varint(out, self.data.len() as i32)?;
        for &word in &self.data {
            out.write_all(&word.to_be_bytes())?;
        }
        Ok(())
    }
}
