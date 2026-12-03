use std::io::{Cursor, Read, Write};

use uuid::Uuid;

use crate::codec::*;
use crate::varint::{read_varint, write_varint};
use crate::ProtocolError;

/// Exact 1.16.5 (Protocol 754) packet IDs.
pub mod packet_id {
    // Handshaking (State 0)
    pub const C2S_HANDSHAKE: i32 = 0x00;

    // Login (State 2)
    pub const C2S_LOGIN_START: i32 = 0x00;
    pub const S2C_LOGIN_DISCONNECT: i32 = 0x00;
    pub const S2C_LOGIN_SUCCESS: i32 = 0x02;
    pub const S2C_SET_COMPRESSION: i32 = 0x03;

    // Play (State 3) - Clientbound (S2C)
    pub const S2C_BLOCK_CHANGE: i32 = 0x0B;
    pub const S2C_CHAT_MESSAGE: i32 = 0x0E;
    pub const S2C_PLUGIN_MESSAGE: i32 = 0x17;
    pub const S2C_PLAY_DISCONNECT: i32 = 0x19;
    pub const S2C_UNLOAD_CHUNK: i32 = 0x1C;
    pub const S2C_KEEP_ALIVE: i32 = 0x1F;
    pub const S2C_CHUNK_DATA: i32 = 0x20;
    pub const S2C_UPDATE_LIGHT: i32 = 0x23;
    pub const S2C_JOIN_GAME: i32 = 0x24;
    pub const S2C_PLAYER_POSITION_AND_LOOK: i32 = 0x34;

    // Play (State 3) - Serverbound (C2S)
    pub const C2S_TELEPORT_CONFIRM: i32 = 0x00;
    pub const C2S_CHAT_MESSAGE: i32 = 0x03;
    pub const C2S_PLUGIN_MESSAGE: i32 = 0x0B;
    pub const C2S_KEEP_ALIVE: i32 = 0x10;
    pub const C2S_PLAYER_POSITION: i32 = 0x12;
    pub const C2S_PLAYER_POSITION_AND_ROTATION: i32 = 0x13;
    pub const C2S_PLAYER_ROTATION: i32 = 0x14;
    pub const C2S_PLAYER_MOVEMENT: i32 = 0x15;
}

/// Handshake C2S (`0x00`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakePacket {
    pub protocol_version: i32,
    pub server_address: String,
    pub server_port: u16,
    pub next_state: i32,
}

impl HandshakePacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_varint(&mut buf, self.protocol_version)?;
        write_string(&mut buf, &self.server_address)?;
        buf.write_all(&self.server_port.to_be_bytes())?;
        write_varint(&mut buf, self.next_state)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            protocol_version: read_varint(&mut cur)?,
            server_address: read_string(&mut cur, 255)?,
            server_port: read_u16(&mut cur)?,
            next_state: read_varint(&mut cur)?,
        })
    }
}

/// Login Start C2S (`0x00`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginStartPacket {
    pub username: String,
}

impl LoginStartPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_string(&mut buf, &self.username)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            username: read_string(&mut cur, 16)?,
        })
    }
}

/// Login Set Compression S2C (`0x03`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetCompressionPacket {
    pub threshold: i32,
}

impl SetCompressionPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_varint(&mut buf, self.threshold)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            threshold: read_varint(&mut cur)?,
        })
    }
}

/// Login Success S2C (`0x02`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSuccessPacket {
    pub uuid: Uuid,
    pub username: String,
}

impl LoginSuccessPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_uuid(&mut buf, self.uuid)?;
        write_string(&mut buf, &self.username)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            uuid: read_uuid(&mut cur)?,
            username: read_string(&mut cur, 16)?,
        })
    }
}

/// Play Join Game S2C (`0x24`) — exact 1.16.5 (Protocol 754) layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinGamePacket {
    pub entity_id: i32,
    pub is_hardcore: bool,
    pub gamemode: u8,
    pub previous_gamemode: i8,
    pub world_names: Vec<String>,
    pub dimension_codec_nbt: Vec<u8>,
    pub dimension_nbt: Vec<u8>,
    pub world_name: String,
    pub hashed_seed: i64,
    pub max_players: i32,
    pub view_distance: i32,
    pub reduced_debug_info: bool,
    pub enable_respawn_screen: bool,
    pub is_debug: bool,
    pub is_flat: bool,
}

impl JoinGamePacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        buf.write_all(&self.entity_id.to_be_bytes())?;
        write_bool(&mut buf, self.is_hardcore)?;
        buf.write_all(&[self.gamemode])?;
        buf.write_all(&[self.previous_gamemode as u8])?;
        write_varint(&mut buf, self.world_names.len() as i32)?;
        for name in &self.world_names {
            write_string(&mut buf, name)?;
        }
        buf.write_all(&self.dimension_codec_nbt)?;
        buf.write_all(&self.dimension_nbt)?;
        write_string(&mut buf, &self.world_name)?;
        buf.write_all(&self.hashed_seed.to_be_bytes())?;
        write_varint(&mut buf, self.max_players)?;
        write_varint(&mut buf, self.view_distance)?;
        write_bool(&mut buf, self.reduced_debug_info)?;
        write_bool(&mut buf, self.enable_respawn_screen)?;
        write_bool(&mut buf, self.is_debug)?;
        write_bool(&mut buf, self.is_flat)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        let entity_id = read_i32(&mut cur)?;
        let is_hardcore = read_bool(&mut cur)?;
        let gamemode = read_u8(&mut cur)?;
        let previous_gamemode = read_i8(&mut cur)?;
        let world_count = read_varint(&mut cur)?.max(0) as usize;
        let mut world_names = Vec::with_capacity(world_count);
        for _ in 0..world_count {
            world_names.push(read_string(&mut cur, 32767)?);
        }
        let dimension_codec_nbt = read_nbt_compound_bytes(&mut cur)?;
        let dimension_nbt = read_nbt_compound_bytes(&mut cur)?;
        let world_name = read_string(&mut cur, 32767)?;
        let hashed_seed = read_i64(&mut cur)?;
        let max_players = read_varint(&mut cur)?;
        let view_distance = read_varint(&mut cur)?;
        let reduced_debug_info = read_bool(&mut cur)?;
        let enable_respawn_screen = read_bool(&mut cur)?;
        let is_debug = read_bool(&mut cur)?;
        let is_flat = read_bool(&mut cur)?;

        Ok(Self {
            entity_id,
            is_hardcore,
            gamemode,
            previous_gamemode,
            world_names,
            dimension_codec_nbt,
            dimension_nbt,
            world_name,
            hashed_seed,
            max_players,
            view_distance,
            reduced_debug_info,
            enable_respawn_screen,
            is_debug,
            is_flat,
        })
    }
}

/// Play Chunk Data S2C (`0x20`) — exact 1.16.5 (Protocol 754) layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkDataPacket {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub full_chunk: bool,
    pub primary_bit_mask: i32,
    pub heightmaps_nbt: Vec<u8>,
    /// Present only when `full_chunk == true`; always 1024 entries in 1.16.5.
    pub biomes: Option<Vec<i32>>,
    pub data: Vec<u8>,
    pub block_entities_nbt: Vec<Vec<u8>>,
}

impl ChunkDataPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        buf.write_all(&self.chunk_x.to_be_bytes())?;
        buf.write_all(&self.chunk_z.to_be_bytes())?;
        write_bool(&mut buf, self.full_chunk)?;
        write_varint(&mut buf, self.primary_bit_mask)?;
        buf.write_all(&self.heightmaps_nbt)?;
        if self.full_chunk {
            let biomes = self.biomes.as_deref().unwrap_or(&[]);
            write_varint(&mut buf, biomes.len() as i32)?;
            for &b in biomes {
                write_varint(&mut buf, b)?;
            }
        }
        write_byte_array(&mut buf, &self.data)?;
        write_varint(&mut buf, self.block_entities_nbt.len() as i32)?;
        for nbt in &self.block_entities_nbt {
            buf.write_all(nbt)?;
        }
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        let chunk_x = read_i32(&mut cur)?;
        let chunk_z = read_i32(&mut cur)?;
        let full_chunk = read_bool(&mut cur)?;
        let primary_bit_mask = read_varint(&mut cur)?;
        let heightmaps_nbt = read_nbt_compound_bytes(&mut cur)?;
        let biomes = if full_chunk {
            let count = read_varint(&mut cur)?.max(0) as usize;
            let mut v = Vec::with_capacity(count);
            for _ in 0..count {
                v.push(read_varint(&mut cur)?);
            }
            Some(v)
        } else {
            None
        };
        let section_data = read_byte_array(&mut cur)?;
        let block_entity_count = read_varint(&mut cur)?.max(0) as usize;
        let mut block_entities_nbt = Vec::with_capacity(block_entity_count);
        for _ in 0..block_entity_count {
            block_entities_nbt.push(read_nbt_compound_bytes(&mut cur)?);
        }

        Ok(Self {
            chunk_x,
            chunk_z,
            full_chunk,
            primary_bit_mask,
            heightmaps_nbt,
            biomes,
            data: section_data,
            block_entities_nbt,
        })
    }
}

/// Play Update Light S2C (`0x23`) — exact 1.16.5 (Protocol 754) layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLightPacket {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub trust_edges: bool,
    pub sky_light_mask: i32,
    pub block_light_mask: i32,
    pub empty_sky_light_mask: i32,
    pub empty_block_light_mask: i32,
    pub sky_light_arrays: Vec<[u8; 2048]>,
    pub block_light_arrays: Vec<[u8; 2048]>,
}

impl UpdateLightPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_varint(&mut buf, self.chunk_x)?;
        write_varint(&mut buf, self.chunk_z)?;
        write_bool(&mut buf, self.trust_edges)?;
        write_varint(&mut buf, self.sky_light_mask)?;
        write_varint(&mut buf, self.block_light_mask)?;
        write_varint(&mut buf, self.empty_sky_light_mask)?;
        write_varint(&mut buf, self.empty_block_light_mask)?;
        for arr in &self.sky_light_arrays {
            write_varint(&mut buf, 2048)?;
            buf.write_all(arr)?;
        }
        for arr in &self.block_light_arrays {
            write_varint(&mut buf, 2048)?;
            buf.write_all(arr)?;
        }
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        let chunk_x = read_varint(&mut cur)?;
        let chunk_z = read_varint(&mut cur)?;
        let trust_edges = read_bool(&mut cur)?;
        let sky_light_mask = read_varint(&mut cur)?;
        let block_light_mask = read_varint(&mut cur)?;
        let empty_sky_light_mask = read_varint(&mut cur)?;
        let empty_block_light_mask = read_varint(&mut cur)?;

        let sky_count = (sky_light_mask as u32 & 0x3_FFFF).count_ones() as usize;
        let mut sky_light_arrays = Vec::with_capacity(sky_count);
        for _ in 0..sky_count {
            let len = read_varint(&mut cur)?;
            if len != 2048 {
                return Err(ProtocolError::UnexpectedEof);
            }
            let mut arr = [0u8; 2048];
            cur.read_exact(&mut arr)?;
            sky_light_arrays.push(arr);
        }

        let block_count = (block_light_mask as u32 & 0x3_FFFF).count_ones() as usize;
        let mut block_light_arrays = Vec::with_capacity(block_count);
        for _ in 0..block_count {
            let len = read_varint(&mut cur)?;
            if len != 2048 {
                return Err(ProtocolError::UnexpectedEof);
            }
            let mut arr = [0u8; 2048];
            cur.read_exact(&mut arr)?;
            block_light_arrays.push(arr);
        }

        Ok(Self {
            chunk_x,
            chunk_z,
            trust_edges,
            sky_light_mask,
            block_light_mask,
            empty_sky_light_mask,
            empty_block_light_mask,
            sky_light_arrays,
            block_light_arrays,
        })
    }
}

/// Play Keep Alive S2C (`0x1F`) & C2S (`0x10`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepAlivePacket {
    pub id: i64,
}

impl KeepAlivePacket {
    pub fn encode(&self) -> Vec<u8> {
        self.id.to_be_bytes().to_vec()
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            id: read_i64(&mut cur)?,
        })
    }
}

/// Play Player Position And Look S2C (`0x34`)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerPositionAndLookPacket {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
    pub teleport_id: i32,
}

impl PlayerPositionAndLookPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::with_capacity(38);
        buf.write_all(&self.x.to_be_bytes())?;
        buf.write_all(&self.y.to_be_bytes())?;
        buf.write_all(&self.z.to_be_bytes())?;
        buf.write_all(&self.yaw.to_be_bytes())?;
        buf.write_all(&self.pitch.to_be_bytes())?;
        buf.write_all(&[self.flags])?;
        write_varint(&mut buf, self.teleport_id)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            x: read_f64(&mut cur)?,
            y: read_f64(&mut cur)?,
            z: read_f64(&mut cur)?,
            yaw: read_f32(&mut cur)?,
            pitch: read_f32(&mut cur)?,
            flags: read_u8(&mut cur)?,
            teleport_id: read_varint(&mut cur)?,
        })
    }
}

/// Play Teleport Confirm C2S (`0x00`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeleportConfirmPacket {
    pub teleport_id: i32,
}

impl TeleportConfirmPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::new();
        write_varint(&mut buf, self.teleport_id)?;
        Ok(buf)
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            teleport_id: read_varint(&mut cur)?,
        })
    }
}

/// Play Unload Chunk S2C (`0x1C`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnloadChunkPacket {
    pub chunk_x: i32,
    pub chunk_z: i32,
}

impl UnloadChunkPacket {
    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        Ok(Self {
            chunk_x: read_i32(&mut cur)?,
            chunk_z: read_i32(&mut cur)?,
        })
    }
}

/// Play Block Change S2C (`0x0B`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockChangePacket {
    pub pos: BlockPos,
    pub block_state_id: i32,
}

impl BlockChangePacket {
    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        let mut cur = Cursor::new(data);
        let pos = BlockPos::unpack(read_i64(&mut cur)?);
        let block_state_id = read_varint(&mut cur)?;
        Ok(Self {
            pos,
            block_state_id,
        })
    }
}

/// Play Player Position And Rotation C2S (`0x13`)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerPositionAndRotationPacket {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl PlayerPositionAndRotationPacket {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut buf = Vec::with_capacity(33);
        buf.write_all(&self.x.to_be_bytes())?;
        buf.write_all(&self.y.to_be_bytes())?;
        buf.write_all(&self.z.to_be_bytes())?;
        buf.write_all(&self.yaw.to_be_bytes())?;
        buf.write_all(&self.pitch.to_be_bytes())?;
        write_bool(&mut buf, self.on_ground)?;
        Ok(buf)
    }
}

/// Decoded Clientbound (S2C) Play packet enum for the headless/live client event loop.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayS2CPacket {
    JoinGame(JoinGamePacket),
    ChunkData(ChunkDataPacket),
    UpdateLight(UpdateLightPacket),
    UnloadChunk(UnloadChunkPacket),
    BlockChange(BlockChangePacket),
    KeepAlive(KeepAlivePacket),
    PlayerPositionAndLook(PlayerPositionAndLookPacket),
    Disconnect(String),
    Unknown { id: i32, payload: Vec<u8> },
}

impl PlayS2CPacket {
    pub fn decode(id: i32, payload: Vec<u8>) -> Result<Self, ProtocolError> {
        match id {
            packet_id::S2C_JOIN_GAME => Ok(Self::JoinGame(JoinGamePacket::decode(&payload)?)),
            packet_id::S2C_CHUNK_DATA => Ok(Self::ChunkData(ChunkDataPacket::decode(&payload)?)),
            packet_id::S2C_UPDATE_LIGHT => Ok(Self::UpdateLight(UpdateLightPacket::decode(&payload)?)),
            packet_id::S2C_UNLOAD_CHUNK => Ok(Self::UnloadChunk(UnloadChunkPacket::decode(&payload)?)),
            packet_id::S2C_BLOCK_CHANGE => Ok(Self::BlockChange(BlockChangePacket::decode(&payload)?)),
            packet_id::S2C_KEEP_ALIVE => Ok(Self::KeepAlive(KeepAlivePacket::decode(&payload)?)),
            packet_id::S2C_PLAYER_POSITION_AND_LOOK => Ok(Self::PlayerPositionAndLook(
                PlayerPositionAndLookPacket::decode(&payload)?,
            )),
            packet_id::S2C_PLAY_DISCONNECT => {
                let mut cur = Cursor::new(payload.as_slice());
                Ok(Self::Disconnect(read_string(&mut cur, 262_144)?))
            }
            _ => Ok(Self::Unknown { id, payload }),
        }
    }
}
