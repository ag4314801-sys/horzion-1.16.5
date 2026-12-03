use egui::{Color32, Context, RichText};
use horizon_protocol::offline_player_uuid;
use horizon_registry::{MC_VERSION, PROTOCOL_VERSION};

use crate::config::{AuthMode, LauncherConfig, ServerEntry};

#[derive(Debug, Default)]
pub struct LauncherUiState {
    pub new_server_name: String,
    pub new_server_host: String,
    pub new_server_port: String,
    pub status_message: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherAction {
    None,
    ConnectSelectedServer,
    EnterLocalSandbox,
    ReloadResourcePack,
}

/// Renders the native Horizon 1.16.5 launcher window inside `egui`.
pub fn draw_launcher_ui(
    ctx: &Context,
    config: &mut LauncherConfig,
    ui_state: &mut LauncherUiState,
    gpu_info: &str,
) -> LauncherAction {
    let mut action = LauncherAction::None;

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.heading(format!(
            "Horizon {MC_VERSION} — Native Rust Client (Protocol {PROTOCOL_VERSION})"
        ));
        ui.label(
            RichText::new(format!("Legacy-Safe GPU Backend: {gpu_info}"))
                .color(Color32::from_gray(170)),
        );
        ui.separator();

        ui.columns(2, |cols| {
            // Left column: Profile & Server List
            cols[0].group(|ui| {
                ui.heading("Player Profile");
                ui.horizontal(|ui| {
                    ui.label("Auth Mode:");
                    ui.selectable_value(&mut config.auth_mode, AuthMode::Offline, "Offline / Cracked");
                    ui.selectable_value(
                        &mut config.auth_mode,
                        AuthMode::MicrosoftOAuth,
                        "Microsoft OAuth",
                    );
                });

                ui.horizontal(|ui| {
                    ui.label("Username:");
                    ui.text_edit_singleline(&mut config.username);
                });

                let preview_uuid = offline_player_uuid(&config.username);
                ui.label(
                    RichText::new(format!("Offline UUID v3: {preview_uuid}"))
                        .monospace()
                        .size(11.0)
                        .color(Color32::from_rgb(130, 210, 140)),
                );
            });

            cols[0].add_space(8.0);

            cols[0].group(|ui| {
                ui.heading("1.16.5 Server List");
                let mut delete_idx: Option<usize> = None;

                for (idx, srv) in config.servers.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let selected = idx == config.selected_server;
                        let label = format!("{} ({}:{})", srv.name, srv.host, srv.port);
                        if ui.selectable_label(selected, label).clicked() {
                            config.selected_server = idx;
                        }
                        if ui.small_button("X").clicked() {
                            delete_idx = Some(idx);
                        }
                    });
                }

                if let Some(idx) = delete_idx {
                    config.servers.remove(idx);
                    if config.selected_server >= config.servers.len() && !config.servers.is_empty() {
                        config.selected_server = config.servers.len() - 1;
                    }
                }

                ui.separator();
                ui.label("Add Server:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.new_server_name)
                            .hint_text("Name")
                            .desired_width(90.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.new_server_host)
                            .hint_text("IP / Host")
                            .desired_width(120.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.new_server_port)
                            .hint_text("25565")
                            .desired_width(55.0),
                    );
                    if ui.button("Add").clicked() && !ui_state.new_server_host.trim().is_empty() {
                        let port = ui_state.new_server_port.trim().parse::<u16>().unwrap_or(25565);
                        let name = if ui_state.new_server_name.trim().is_empty() {
                            ui_state.new_server_host.trim().to_owned()
                        } else {
                            ui_state.new_server_name.trim().to_owned()
                        };
                        config.servers.push(ServerEntry {
                            name,
                            host: ui_state.new_server_host.trim().to_owned(),
                            port,
                        });
                        config.selected_server = config.servers.len() - 1;
                        ui_state.new_server_name.clear();
                        ui_state.new_server_host.clear();
                        ui_state.new_server_port.clear();
                    }
                });
            });

            // Right column: Video, Memory & Resource Pack Settings
            cols[1].group(|ui| {
                ui.heading("Graphics & Memory (Intel HD 3000 Safe)");
                ui.add(
                    egui::Slider::new(&mut config.render_distance, 2..=16)
                        .text("Render Distance (chunks)"),
                );
                ui.add(egui::Slider::new(&mut config.fov, 30.0..=110.0).text("FOV (deg)"));
                ui.add(
                    egui::Slider::new(&mut config.ram_cap_mb, 256..=800).text("RAM Target (MB)"),
                );
            });

            cols[1].add_space(8.0);

            cols[1].group(|ui| {
                ui.heading("1.16.5 Resource Pack (.zip)");
                ui.label("Optional path to a vanilla 1.16.5 resource pack .zip:");
                ui.text_edit_singleline(&mut config.resource_pack_path);
                ui.horizontal(|ui| {
                    if ui.button("Load Pack").clicked() {
                        action = LauncherAction::ReloadResourcePack;
                    }
                    if ui.button("Use Built-in Fallback").clicked() {
                        config.resource_pack_path.clear();
                        action = LauncherAction::ReloadResourcePack;
                    }
                });
            });
        });

        ui.add_space(12.0);
        ui.separator();

        ui.horizontal(|ui| {
            let connect_btn = egui::Button::new(
                RichText::new("  Connect to Selected Server  ").strong().size(15.0),
            );
            if ui.add(connect_btn).clicked() {
                config.save();
                action = LauncherAction::ConnectSelectedServer;
            }

            if ui
                .button(RichText::new("  Launch Local Flat World  ").size(14.0))
                .clicked()
            {
                config.save();
                action = LauncherAction::EnterLocalSandbox;
            }
        });

        if !ui_state.status_message.is_empty() {
            ui.add_space(6.0);
            let color = if ui_state.is_error {
                Color32::from_rgb(240, 90, 90)
            } else {
                Color32::from_rgb(130, 215, 145)
            };
            ui.label(RichText::new(&ui_state.status_message).color(color));
        }
    });

    action
}
