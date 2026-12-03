use std::path::Path;

use serde::{Deserialize, Serialize};

pub const CONFIG_FILE_NAME: &str = "horizon-config.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMode {
    Offline,
    MicrosoftOAuth,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub username: String,
    pub auth_mode: AuthMode,
    pub servers: Vec<ServerEntry>,
    pub selected_server: usize,
    pub fov: f32,
    pub render_distance: u8,
    pub ram_cap_mb: u32,
    pub resource_pack_path: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            username: "KanishkGOAT782".to_owned(),
            auth_mode: AuthMode::Offline,
            servers: vec![
                ServerEntry {
                    name: "Localhost 1.16.5".to_owned(),
                    host: "127.0.0.1".to_owned(),
                    port: 25565,
                },
                ServerEntry {
                    name: "Cracked / Offline Server".to_owned(),
                    host: "play.example.net".to_owned(),
                    port: 25565,
                },
            ],
            selected_server: 0,
            fov: 70.0,
            render_distance: 8,
            ram_cap_mb: 768,
            resource_pack_path: String::new(),
        }
    }
}

impl LauncherConfig {
    pub fn load_or_default() -> Self {
        let path = Path::new(CONFIG_FILE_NAME);
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(CONFIG_FILE_NAME, json);
        }
    }

    pub fn active_server(&self) -> Option<&ServerEntry> {
        self.servers.get(self.selected_server)
    }
}
