use std::io::{Cursor, Read, Write};

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use aes::Aes128;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::varint::{read_varint, varint_len, write_varint};
use crate::ProtocolError;

/// Vanilla 1.16.5 maximum compressed/uncompressed packet frame size (2 MiB).
pub const MAX_PACKET_SIZE: usize = 2 * 1024 * 1024;

type Aes128Cfb8Enc = cfb8::Encryptor<Aes128>;
type Aes128Cfb8Dec = cfb8::Decryptor<Aes128>;

/// Stateful Protocol 754 packet framer supporting Zlib compression and AES-128/CFB8 encryption.
pub struct PacketFramer {
    compression_threshold: Option<usize>,
    encryptor: Option<Aes128Cfb8Enc>,
    decryptor: Option<Aes128Cfb8Dec>,
}

impl Default for PacketFramer {
    fn default() -> Self {
        Self::new()
    }
}

impl PacketFramer {
    pub fn new() -> Self {
        Self {
            compression_threshold: None,
            encryptor: None,
            decryptor: None,
        }
    }

    /// Sets Zlib compression threshold (`< 0` disables compression).
    pub fn set_compression_threshold(&mut self, threshold: i32) {
        if threshold < 0 {
            self.compression_threshold = None;
        } else {
            self.compression_threshold = Some(threshold as usize);
        }
    }

    pub fn compression_threshold(&self) -> Option<usize> {
        self.compression_threshold
    }

    /// Enables AES-128/CFB8 stream encryption using the 16-byte shared secret as both key and IV.
    pub fn enable_encryption(&mut self, shared_secret: &[u8]) -> Result<(), ProtocolError> {
        if shared_secret.len() != 16 {
            return Err(ProtocolError::InvalidKeyLength);
        }
        let enc = Aes128Cfb8Enc::new_from_slices(shared_secret, shared_secret)
            .map_err(|_| ProtocolError::InvalidKeyLength)?;
        let dec = Aes128Cfb8Dec::new_from_slices(shared_secret, shared_secret)
            .map_err(|_| ProtocolError::InvalidKeyLength)?;
        self.encryptor = Some(enc);
        self.decryptor = Some(dec);
        Ok(())
    }

    /// Encodes a `(packet_id, payload)` pair into a framed wire buffer (applying compression and encryption).
    pub fn encode_frame(&mut self, packet_id: i32, payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
        let mut inner = Vec::with_capacity(varint_len(packet_id) + payload.len());
        write_varint(&mut inner, packet_id)?;
        inner.extend_from_slice(payload);

        let body = match self.compression_threshold {
            None => inner,
            Some(threshold) => {
                if inner.len() >= threshold {
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                    encoder.write_all(&inner)?;
                    let compressed = encoder.finish()?;

                    let mut framed =
                        Vec::with_capacity(varint_len(inner.len() as i32) + compressed.len());
                    write_varint(&mut framed, inner.len() as i32)?;
                    framed.extend_from_slice(&compressed);
                    framed
                } else {
                    let mut framed = Vec::with_capacity(1 + inner.len());
                    write_varint(&mut framed, 0)?;
                    framed.extend_from_slice(&inner);
                    framed
                }
            }
        };

        let mut out = Vec::with_capacity(varint_len(body.len() as i32) + body.len());
        write_varint(&mut out, body.len() as i32)?;
        out.extend_from_slice(&body);

        if let Some(enc) = self.encryptor.as_mut() {
            for chunk in out.chunks_exact_mut(1) {
                enc.encrypt_block_mut(GenericArray::from_mut_slice(chunk));
            }
        }

        Ok(out)
    }

    /// Writes a framed packet directly to an async stream.
    pub async fn write_packet<W: AsyncWrite + Unpin>(
        &mut self,
        writer: &mut W,
        packet_id: i32,
        payload: &[u8],
    ) -> Result<(), ProtocolError> {
        let frame = self.encode_frame(packet_id, payload)?;
        writer.write_all(&frame).await?;
        writer.flush().await?;
        Ok(())
    }

    /// Reads and decodes the next `(packet_id, payload)` from an async stream.
    pub async fn read_packet<R: AsyncRead + Unpin>(
        &mut self,
        reader: &mut R,
    ) -> Result<(i32, Vec<u8>), ProtocolError> {
        let packet_len = self.read_encrypted_varint(reader).await?;
        if packet_len < 0 || (packet_len as usize) > MAX_PACKET_SIZE {
            return Err(ProtocolError::PacketTooLarge(
                packet_len.max(0) as usize,
                MAX_PACKET_SIZE,
            ));
        }

        let mut frame = vec![0u8; packet_len as usize];
        reader.read_exact(&mut frame).await?;
        if let Some(dec) = self.decryptor.as_mut() {
            for chunk in frame.chunks_exact_mut(1) {
                dec.decrypt_block_mut(GenericArray::from_mut_slice(chunk));
            }
        }

        let raw = match self.compression_threshold {
            None => frame,
            Some(_) => {
                let mut cur = Cursor::new(frame.as_slice());
                let data_len = read_varint(&mut cur)?;
                let pos = cur.position() as usize;
                let rest = &frame[pos..];

                if data_len == 0 {
                    rest.to_vec()
                } else {
                    let expected = data_len as usize;
                    if expected > MAX_PACKET_SIZE {
                        return Err(ProtocolError::PacketTooLarge(expected, MAX_PACKET_SIZE));
                    }
                    let mut decoder = ZlibDecoder::new(rest);
                    let mut decompressed = Vec::with_capacity(expected);
                    decoder.read_to_end(&mut decompressed)?;
                    if decompressed.len() != expected {
                        return Err(ProtocolError::DecompressedSizeMismatch {
                            expected,
                            actual: decompressed.len(),
                        });
                    }
                    decompressed
                }
            }
        };

        let mut cur = Cursor::new(raw.as_slice());
        let packet_id = read_varint(&mut cur)?;
        let pos = cur.position() as usize;
        Ok((packet_id, raw[pos..].to_vec()))
    }

    async fn read_encrypted_varint<R: AsyncRead + Unpin>(
        &mut self,
        reader: &mut R,
    ) -> Result<i32, ProtocolError> {
        let mut value: u32 = 0;
        let mut position = 0u32;
        let mut byte = [0u8; 1];

        loop {
            reader.read_exact(&mut byte).await?;
            if let Some(dec) = self.decryptor.as_mut() {
                dec.decrypt_block_mut(GenericArray::from_mut_slice(&mut byte));
            }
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
}
