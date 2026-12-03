pub mod client;
pub mod codec;
pub mod error;
pub mod framing;
pub mod packets;
pub mod varint;

pub use client::HorizonClient;
pub use codec::{offline_player_uuid, BlockPos, EMPTY_NBT_COMPOUND};
pub use error::ProtocolError;
pub use framing::PacketFramer;
pub use packets::*;

/// Protocol 754 connection states (no Configuration state in 1.16.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ConnectionState {
    Handshaking = 0,
    Status = 1,
    Login = 2,
    Play = 3,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn varint_roundtrip_matches_vanilla_vectors() {
        let cases: &[(i32, &[u8])] = &[
            (0, &[0x00]),
            (1, &[0x01]),
            (127, &[0x7F]),
            (128, &[0x80, 0x01]),
            (754, &[0xF2, 0x05]),
            (25565, &[0xDD, 0xC7, 0x01]),
            (-1, &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
            (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
        ];

        for &(val, expected) in cases {
            let mut buf = Vec::new();
            varint::write_varint(&mut buf, val).unwrap();
            assert_eq!(buf.as_slice(), expected, "encoding {val}");
            let mut cur = Cursor::new(buf.as_slice());
            assert_eq!(varint::read_varint(&mut cur).unwrap(), val, "decoding {val}");
        }
    }

    #[test]
    fn offline_uuid_v3_matches_vanilla_steve() {
        // Exact Java UUID.nameUUIDFromBytes("OfflinePlayer:Steve".getBytes(UTF_8))
        let uuid = offline_player_uuid("Steve");
        assert_eq!(uuid.to_string(), "5627dd98-e6be-3c21-b8a8-e92344183641");
    }

    #[test]
    fn block_pos_1_16_5_pack_unpack_roundtrip() {
        for pos in [
            BlockPos::new(0, 0, 0),
            BlockPos::new(12345, 64, -67890),
            BlockPos::new(-33_554_432, 255, 33_554_431),
        ] {
            let packed = pos.pack();
            assert_eq!(BlockPos::unpack(packed), pos);
        }
    }

    #[tokio::test]
    async fn framer_roundtrip_compressed_and_encrypted() {
        let mut sender = PacketFramer::new();
        let mut receiver = PacketFramer::new();
        let secret = [0x42u8; 16];

        sender.set_compression_threshold(64);
        receiver.set_compression_threshold(64);
        sender.enable_encryption(&secret).unwrap();
        receiver.enable_encryption(&secret).unwrap();

        let large_payload = vec![0xAB; 512];
        let wire = sender.encode_frame(0x20, &large_payload).unwrap();
        let mut cursor = std::io::Cursor::new(wire);
        let (id, decoded) = receiver.read_packet(&mut cursor).await.unwrap();
        assert_eq!(id, 0x20);
        assert_eq!(decoded, large_payload);
    }
}
