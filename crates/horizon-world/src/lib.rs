pub mod chunk;
pub mod light;
pub mod section;
pub mod world;

use thiserror::Error;

pub use chunk::{Chunk, ChunkPos, BIOME_ARRAY_LEN, CHUNK_SECTIONS, LIGHT_LAYERS};
pub use light::NibbleArray;
pub use section::{ChunkSection, SECTION_VOLUME};
pub use world::World;

#[derive(Debug, Error)]
pub enum WorldError {
    #[error("protocol decode error: {0}")]
    Protocol(#[from] horizon_protocol::ProtocolError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid 1.16.5 biome array length: expected 1024, got {0}")]
    InvalidBiomeArrayLength(usize),

    #[error("invalid chunk section data array length: expected at least {expected} longs, got {actual}")]
    InvalidSectionDataLength { expected: usize, actual: usize },
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_registry::BlockStateId;
    use std::io::Cursor;

    #[test]
    fn nibble_array_read_write_preserves_adjacent_nibbles() {
        let mut arr = NibbleArray::filled(0);
        arr.set(0, 0, 0, 15);
        arr.set(1, 0, 0, 7);
        arr.set(15, 15, 15, 12);

        assert_eq!(arr.get(0, 0, 0), 15);
        assert_eq!(arr.get(1, 0, 0), 7);
        assert_eq!(arr.get(2, 0, 0), 0);
        assert_eq!(arr.get(15, 15, 15), 12);
    }

    #[test]
    fn chunk_section_1_16_5_non_spanning_roundtrip() {
        let mut sec = ChunkSection::empty();
        // Set stone (1), grass_block (9), blue_ice (10200) across u64 boundaries
        sec.set_block(0, 0, 0, BlockStateId(1));
        sec.set_block(15, 0, 0, BlockStateId(9));
        sec.set_block(3, 12, 7, BlockStateId(10200));

        let mut encoded = Vec::new();
        sec.encode(&mut encoded).unwrap();

        let mut cur = Cursor::new(encoded.as_slice());
        let decoded = ChunkSection::decode(&mut cur).unwrap();
        assert_eq!(decoded.non_air_count(), 3);
        assert_eq!(decoded.get_block(0, 0, 0), BlockStateId(1));
        assert_eq!(decoded.get_block(15, 0, 0), BlockStateId(9));
        assert_eq!(decoded.get_block(3, 12, 7), BlockStateId(10200));
        assert_eq!(decoded.get_block(1, 1, 1), BlockStateId(0));
    }
}
