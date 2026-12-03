use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("VarInt exceeds maximum 5-byte length")]
    VarIntTooLong,

    #[error("VarLong exceeds maximum 10-byte length")]
    VarLongTooLong,

    #[error("packet length {0} exceeds maximum allowed ({1})")]
    PacketTooLarge(usize, usize),

    #[error("invalid UTF-8 string in packet: {0}")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),

    #[error("string length {0} exceeds maximum allowed ({1})")]
    StringTooLong(usize, usize),

    #[error("unexpected EOF while decoding packet")]
    UnexpectedEof,

    #[error("invalid NBT tag ID: {0}")]
    InvalidNbtTag(u8),

    #[error("decompressed size mismatch: expected {expected}, got {actual}")]
    DecompressedSizeMismatch { expected: usize, actual: usize },

    #[error("invalid AES-128 key length (expected 16 bytes)")]
    InvalidKeyLength,

    #[error("unexpected packet ID 0x{id:02X} in state {state:?}")]
    UnexpectedPacket {
        state: crate::ConnectionState,
        id: i32,
    },

    #[error("disconnected by server: {0}")]
    Disconnected(String),
}
