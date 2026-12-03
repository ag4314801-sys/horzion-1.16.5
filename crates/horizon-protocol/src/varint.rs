use std::io::{Read, Write};
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::ProtocolError;

/// Maximum encoded byte length of a Minecraft VarInt (`i32`).
pub const MAX_VARINT_LEN: usize = 5;

/// Maximum encoded byte length of a Minecraft VarLong (`i64`).
pub const MAX_VARLONG_LEN: usize = 10;

pub fn read_varint<R: Read>(reader: &mut R) -> Result<i32, ProtocolError> {
    let mut value: u32 = 0;
    let mut position = 0u32;
    let mut byte = [0u8; 1];

    loop {
        reader.read_exact(&mut byte)?;
        let b = byte[0];
        value |= ((b & 0x7F) as u32) << position;

        if (b & 0x80) == 0 {
            return Ok(value as i32);
        }

        position += 7;
        if position >= 32 {
            return Err(ProtocolError::VarIntTooLong);
        }
    }
}

pub async fn read_varint_async<R: AsyncRead + Unpin>(reader: &mut R) -> Result<i32, ProtocolError> {
    let mut value: u32 = 0;
    let mut position = 0u32;

    loop {
        let b = reader.read_u8().await?;
        value |= ((b & 0x7F) as u32) << position;

        if (b & 0x80) == 0 {
            return Ok(value as i32);
        }

        position += 7;
        if position >= 32 {
            return Err(ProtocolError::VarIntTooLong);
        }
    }
}

pub fn write_varint<W: Write>(writer: &mut W, value: i32) -> Result<usize, ProtocolError> {
    let mut v = value as u32;
    let mut written = 0;
    loop {
        let mut temp = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            temp |= 0x80;
        }
        writer.write_all(&[temp])?;
        written += 1;
        if v == 0 {
            return Ok(written);
        }
    }
}

pub fn varint_len(value: i32) -> usize {
    let mut v = value as u32;
    let mut len = 1;
    while v >= 0x80 {
        v >>= 7;
        len += 1;
    }
    len
}

pub fn read_varlong<R: Read>(reader: &mut R) -> Result<i64, ProtocolError> {
    let mut value: u64 = 0;
    let mut position = 0u32;
    let mut byte = [0u8; 1];

    loop {
        reader.read_exact(&mut byte)?;
        let b = byte[0];
        value |= ((b & 0x7F) as u64) << position;

        if (b & 0x80) == 0 {
            return Ok(value as i64);
        }

        position += 7;
        if position >= 64 {
            return Err(ProtocolError::VarLongTooLong);
        }
    }
}

pub fn write_varlong<W: Write>(writer: &mut W, value: i64) -> Result<usize, ProtocolError> {
    let mut v = value as u64;
    let mut written = 0;
    loop {
        let mut temp = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            temp |= 0x80;
        }
        writer.write_all(&[temp])?;
        written += 1;
        if v == 0 {
            return Ok(written);
        }
    }
}
