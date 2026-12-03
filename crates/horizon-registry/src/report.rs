use std::collections::BTreeMap;
use serde::Deserialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("failed to read vanilla report file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse vanilla report JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("missing required registry `{0}` in registries.json")]
    MissingRegistry(&'static str),
}

/// Root schema of vanilla 1.16.5 `reports/blocks.json`.
pub type BlocksReport = BTreeMap<String, BlockReportEntry>;

#[derive(Debug, Clone, Deserialize)]
pub struct BlockReportEntry {
    #[serde(default)]
    pub properties: BTreeMap<String, Vec<String>>,
    pub states: Vec<BlockStateReportEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BlockStateReportEntry {
    pub id: u16,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

/// Root schema of vanilla 1.16.5 `reports/registries.json`.
pub type RegistriesReport = BTreeMap<String, RegistryReportSection>;

#[derive(Debug, Clone, Deserialize)]
pub struct RegistryReportSection {
    #[serde(default)]
    pub default: Option<String>,
    pub protocol_id: u32,
    pub entries: BTreeMap<String, RegistryProtocolEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegistryProtocolEntry {
    pub protocol_id: u16,
}

pub fn parse_blocks_report(json: &str) -> Result<BlocksReport, RegistryError> {
    Ok(serde_json::from_str(json)?)
}

pub fn parse_registries_report(json: &str) -> Result<RegistriesReport, RegistryError> {
    Ok(serde_json::from_str(json)?)
}
