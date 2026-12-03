use std::io::Cursor;

use horizon_registry::PROTOCOL_VERSION;
use tokio::net::TcpStream;

use crate::codec::read_string;
use crate::framing::PacketFramer;
use crate::packets::*;
use crate::{ConnectionState, ProtocolError};

/// Headless Protocol 754 client connection managing Handshake -> Login -> Play transitions.
pub struct HorizonClient {
    stream: TcpStream,
    framer: PacketFramer,
    state: ConnectionState,
}

impl HorizonClient {
    /// Connects to a 1.16.5 server and completes Handshake -> Offline Login -> Play transition.
    pub async fn connect_offline(
        host: &str,
        port: u16,
        username: &str,
    ) -> Result<(Self, LoginSuccessPacket), ProtocolError> {
        let stream = TcpStream::connect((host, port)).await?;
        stream.set_nodelay(true)?;

        let mut client = Self {
            stream,
            framer: PacketFramer::new(),
            state: ConnectionState::Handshaking,
        };

        // 1. Handshake (State 0 -> Next State 2 = Login)
        let handshake = HandshakePacket {
            protocol_version: PROTOCOL_VERSION,
            server_address: host.to_owned(),
            server_port: port,
            next_state: ConnectionState::Login as i32,
        };
        client
            .send_raw(packet_id::C2S_HANDSHAKE, &handshake.encode()?)
            .await?;
        client.state = ConnectionState::Login;

        // 2. Login Start (0x00)
        let login_start = LoginStartPacket {
            username: username.to_owned(),
        };
        client
            .send_raw(packet_id::C2S_LOGIN_START, &login_start.encode()?)
            .await?;

        // 3. Read Login S2C packets until Login Success (0x02)
        loop {
            let (id, payload) = client.framer.read_packet(&mut client.stream).await?;
            match id {
                packet_id::S2C_SET_COMPRESSION => {
                    let pkt = SetCompressionPacket::decode(&payload)?;
                    client.framer.set_compression_threshold(pkt.threshold);
                }
                packet_id::S2C_LOGIN_SUCCESS => {
                    let success = LoginSuccessPacket::decode(&payload)?;
                    client.state = ConnectionState::Play;
                    return Ok((client, success));
                }
                packet_id::S2C_LOGIN_DISCONNECT => {
                    let mut cur = Cursor::new(payload.as_slice());
                    let reason = read_string(&mut cur, 262_144)?;
                    return Err(ProtocolError::Disconnected(reason));
                }
                other => {
                    return Err(ProtocolError::UnexpectedPacket {
                        state: client.state,
                        id: other,
                    });
                }
            }
        }
    }

    pub fn state(&self) -> ConnectionState {
        self.state
    }

    pub async fn send_raw(&mut self, packet_id: i32, payload: &[u8]) -> Result<(), ProtocolError> {
        self.framer
            .write_packet(&mut self.stream, packet_id, payload)
            .await
    }

    /// Reads the next Play S2C packet.
    pub async fn recv_play(&mut self) -> Result<PlayS2CPacket, ProtocolError> {
        let (id, payload) = self.framer.read_packet(&mut self.stream).await?;
        PlayS2CPacket::decode(id, payload)
    }

    /// Sends C2S Keep Alive (`0x10`) in response to S2C Keep Alive (`0x1F`).
    pub async fn send_keep_alive(&mut self, id: i64) -> Result<(), ProtocolError> {
        let pkt = KeepAlivePacket { id };
        self.send_raw(packet_id::C2S_KEEP_ALIVE, &pkt.encode()).await
    }

    /// Sends C2S Teleport Confirm (`0x00`) in response to S2C Player Position And Look (`0x34`).
    pub async fn send_teleport_confirm(&mut self, teleport_id: i32) -> Result<(), ProtocolError> {
        let pkt = TeleportConfirmPacket { teleport_id };
        self.send_raw(packet_id::C2S_TELEPORT_CONFIRM, &pkt.encode()?)
            .await
    }

    /// Sends C2S Player Position And Rotation (`0x13`).
    pub async fn send_position_and_rotation(
        &mut self,
        pkt: &PlayerPositionAndRotationPacket,
    ) -> Result<(), ProtocolError> {
        self.send_raw(packet_id::C2S_PLAYER_POSITION_AND_ROTATION, &pkt.encode()?)
            .await
    }
}
