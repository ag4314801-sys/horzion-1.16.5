use std::io::{Cursor, Read, Write};

use md5::{Digest, Md5};
use uuid::Uuid;

use crate::varint::{read_varint, write_varint};
use crate::ProtocolError;

/// Generates the exact vanilla 1.16.5 Offline Mode UUID v3 for `OfflinePlayer:<username>`.
pub fn offline_player_uuid(username: &str) -> Uuid {
    let mut hasher = Md5::new();
    hasher.update(b"OfflinePlayer:");
    hasher.update(username.as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();

    // RFC 4122 Version 3 (MD5 name-based) & Variant 1 (DCE 1.1), matching Java UUID.nameUUIDFromBytes.
    bytes[6] = (bytes[6] & 0x0F) | 0x30;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    Uuid::from_bytes(bytes)
}

/// 1.16.5 packed block position: `((x & 0x3FFFFFF) << 38) | ((z & 0x3FFFFFF) << 12) | (y & 0xFFF)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn pack(self) -> i64 {
        (((self.x as i64) & 0x3FF_FFFF) << 38)
            | (((self.z as i64) & 0x3FF_FFFF) << 12)
            | ((self.y as i64) & 0xFFF)
    }

    pub const fn unpack(val: i64) -> Self {
        let x = (val >> 38) as i32;
        let y = ((val << 52) >> 52) as i32;
        let z = ((val << 26) >> 38) as i32;
        Self { x, y, z }
    }
}

pub fn read_bool<R: Read>(r: &mut R) -> Result<bool, ProtocolError> {
    Ok(read_u8(r)? != 0)
}

pub fn write_bool<W: Write>(w: &mut W, v: bool) -> Result<(), ProtocolError> {
    w.write_all(&[u8::from(v)])?;
    Ok(())
}

pub fn read_u8<R: Read>(r: &mut R) -> Result<u8, ProtocolError> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

pub fn read_i8<R: Read>(r: &mut R) -> Result<i8, ProtocolError> {
    Ok(read_u8(r)? as i8)
}

pub fn read_u16<R: Read>(r: &mut R) -> Result<u16, ProtocolError> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_be_bytes(b))
}

pub fn read_i16<R: Read>(r: &mut R) -> Result<i16, ProtocolError> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(i16::from_be_bytes(b))
}

pub fn read_i32<R: Read>(r: &mut R) -> Result<i32, ProtocolError> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(i32::from_be_bytes(b))
}

pub fn read_i64<R: Read>(r: &mut R) -> Result<i64, ProtocolError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(i64::from_be_bytes(b))
}

pub fn read_u64<R: Read>(r: &mut R) -> Result<u64, ProtocolError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_be_bytes(b))
}

pub fn read_f32<R: Read>(r: &mut R) -> Result<f32, ProtocolError> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(f32::from_be_bytes(b))
}

pub fn read_f64<R: Read>(r: &mut R) -> Result<f64, ProtocolError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(f64::from_be_bytes(b))
}

pub fn read_uuid<R: Read>(r: &mut R) -> Result<Uuid, ProtocolError> {
    let mut b = [0u8; 16];
    r.read_exact(&mut b)?;
    Ok(Uuid::from_bytes(b))
}

pub fn write_uuid<W: Write>(w: &mut W, uuid: Uuid) -> Result<(), ProtocolError> {
    w.write_all(uuid.as_bytes())?;
    Ok(())
}

pub fn read_string<R: Read>(r: &mut R, max_bytes: usize) -> Result<String, ProtocolError> {
    let len = read_varint(r)?;
    if len < 0 || (len as usize) > max_bytes {
        return Err(ProtocolError::StringTooLong(len.max(0) as usize, max_bytes));
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(String::from_utf8(buf)?)
}

pub fn write_string<W: Write>(w: &mut W, s: &str) -> Result<(), ProtocolError> {
    write_varint(w, s.len() as i32)?;
    w.write_all(s.as_bytes())?;
    Ok(())
}

pub fn read_byte_array<R: Read>(r: &mut R) -> Result<Vec<u8>, ProtocolError> {
    let len = read_varint(r)?;
    if len < 0 {
        return Err(ProtocolError::UnexpectedEof);
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn write_byte_array<W: Write>(w: &mut W, data: &[u8]) -> Result<(), ProtocolError> {
    write_varint(w, data.len() as i32)?;
    w.write_all(data)?;
    Ok(())
}

/// Reads a single named root NBT compound (1.16.5 format: `0x0A`, 2-byte name len, name, payload...)
/// and returns its exact raw bytes so it can be forwarded or parsed lazily.
pub fn read_nbt_compound_bytes(cursor: &mut Cursor<&[u8]>) -> Result<Vec<u8>, ProtocolError> {
    let start = cursor.position() as usize;
    let tag_type = read_u8(cursor)?;
    if tag_type == 0 {
        return Ok(vec![0]);
    }
    if tag_type != 10 {
        return Err(ProtocolError::InvalidNbtTag(tag_type));
    }
    // Root tag name (u16 length + UTF-8 bytes)
    let name_len = read_u16(cursor)? as usize;
    skip_bytes(cursor, name_len)?;
    skip_nbt_payload(cursor, 10)?;

    let end = cursor.position() as usize;
    Ok(cursor.get_ref()[start..end].to_vec())
}

/// Minimal empty named root NBT compound (`TAG_Compound` + empty name `""` + `TAG_End`).
pub const EMPTY_NBT_COMPOUND: &[u8] = &[0x0A, 0x00, 0x00, 0x00];

fn skip_bytes(cursor: &mut Cursor<&[u8]>, len: usize) -> Result<(), ProtocolError> {
    let next = (cursor.position() as usize)
        .checked_add(len)
        .ok_or(ProtocolError::UnexpectedEof)?;
    if next > cursor.get_ref().len() {
        return Err(ProtocolError::UnexpectedEof);
    }
    cursor.set_position(next as u64);
    Ok(())
}

fn skip_nbt_payload(cursor: &mut Cursor<&[u8]>, tag_type: u8) -> Result<(), ProtocolError> {
    match tag_type {
        0 => Ok(()),
        1 => skip_bytes(cursor, 1),
        2 => skip_bytes(cursor, 2),
        3 => skip_bytes(cursor, 4),
        4 => skip_bytes(cursor, 8),
        5 => skip_bytes(cursor, 4),
        6 => skip_bytes(cursor, 8),
        7 => {
            let len = read_i32(cursor)?.max(0) as usize;
            skip_bytes(cursor, len)
        }
        8 => {
            let len = read_u16(cursor)? as usize;
            skip_bytes(cursor, len)
        }
        9 => {
            let elem_type = read_u8(cursor)?;
            let len = read_i32(cursor)?.max(0) as usize;
            for _ in 0..len {
                skip_nbt_payload(cursor, elem_type)?;
            }
            Ok(())
        }
        10 => loop {
            let child_type = read_u8(cursor)?;
            if child_type == 0 {
                return Ok(());
            }
            let name_len = read_u16(cursor)? as usize;
            skip_bytes(cursor, name_len)?;
            skip_nbt_payload(cursor, child_type)?;
        },
        11 => {
            let len = read_i32(cursor)?.max(0) as usize;
            skip_bytes(cursor, len.saturating_mul(4))
        }
        12 => {
            let len = read_i32(cursor)?.max(0) as usize;
            skip_bytes(cursor, len.saturating_mul(8))
        }
        other => Err(ProtocolError::InvalidNbtTag(other)),
    }
}
