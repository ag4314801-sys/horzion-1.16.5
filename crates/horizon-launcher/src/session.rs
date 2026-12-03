use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use horizon_protocol::{
    HorizonClient, PlayS2CPacket, PlayerPositionAndRotationPacket,
};
use uuid::Uuid;

#[derive(Debug)]
pub enum SessionEvent {
    Connected { uuid: Uuid, username: String },
    Packet(PlayS2CPacket),
    Disconnected(String),
}

#[derive(Debug)]
pub enum SessionCommand {
    SendPosition(PlayerPositionAndRotationPacket),
    Disconnect,
}

/// Manages a live Protocol 754 connection on a dedicated background Tokio runtime thread.
pub struct NetworkSession {
    pub rx: Receiver<SessionEvent>,
    pub tx: Sender<SessionCommand>,
}

impl NetworkSession {
    pub fn connect_offline(host: String, port: u16, username: String) -> Self {
        let (ev_tx, ev_rx) = mpsc::channel::<SessionEvent>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<SessionCommand>();

        thread::Builder::new()
            .name("horizon-net".to_owned())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = ev_tx.send(SessionEvent::Disconnected(format!(
                            "failed to start async runtime: {err}"
                        )));
                        return;
                    }
                };

                rt.block_on(async move {
                    let (mut client, success) =
                        match HorizonClient::connect_offline(&host, port, &username).await {
                            Ok(pair) => pair,
                            Err(err) => {
                                let _ = ev_tx.send(SessionEvent::Disconnected(err.to_string()));
                                return;
                            }
                        };

                    let _ = ev_tx.send(SessionEvent::Connected {
                        uuid: success.uuid,
                        username: success.username,
                    });

                    loop {
                        // Drain outbound commands from the 20-TPS physics loop
                        while let Ok(cmd) = cmd_rx.try_recv() {
                            match cmd {
                                SessionCommand::SendPosition(pkt) => {
                                    if let Err(err) = client.send_position_and_rotation(&pkt).await {
                                        let _ = ev_tx.send(SessionEvent::Disconnected(err.to_string()));
                                        return;
                                    }
                                }
                                SessionCommand::Disconnect => return,
                            }
                        }

                        // Poll next inbound packet with a short timeout so outbound commands flush promptly
                        match tokio::time::timeout(
                            std::time::Duration::from_millis(10),
                            client.recv_play(),
                        )
                        .await
                        {
                            Ok(Ok(pkt)) => {
                                // Auto-reply to KeepAlive (0x1F) and Teleport (0x34) immediately
                                match &pkt {
                                    PlayS2CPacket::KeepAlive(ka) => {
                                        if let Err(err) = client.send_keep_alive(ka.id).await {
                                            let _ = ev_tx
                                                .send(SessionEvent::Disconnected(err.to_string()));
                                            return;
                                        }
                                    }
                                    PlayS2CPacket::PlayerPositionAndLook(pos) => {
                                        if let Err(err) =
                                            client.send_teleport_confirm(pos.teleport_id).await
                                        {
                                            let _ = ev_tx
                                                .send(SessionEvent::Disconnected(err.to_string()));
                                            return;
                                        }
                                    }
                                    PlayS2CPacket::Disconnect(reason) => {
                                        let _ = ev_tx.send(SessionEvent::Disconnected(reason.clone()));
                                        return;
                                    }
                                    _ => {}
                                }
                                if ev_tx.send(SessionEvent::Packet(pkt)).is_err() {
                                    return;
                                }
                            }
                            Ok(Err(err)) => {
                                let _ = ev_tx.send(SessionEvent::Disconnected(err.to_string()));
                                return;
                            }
                            Err(_) => {
                                // Timeout elapsed; loop back to flush outbound movement packets
                            }
                        }
                    }
                });
            })
            .expect("failed to spawn horizon-net thread");

        Self {
            rx: ev_rx,
            tx: cmd_tx,
        }
    }

    pub fn send_position(&self, pkt: PlayerPositionAndRotationPacket) {
        let _ = self.tx.send(SessionCommand::SendPosition(pkt));
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(SessionCommand::Disconnect);
    }
}
