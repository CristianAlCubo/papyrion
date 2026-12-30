//! Server configuration loaded from environment variables.

use std::path::PathBuf;

pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:8787";
pub const DEFAULT_DATA_DIR: &str = "./data";

/// Runtime configuration for `papyrion-server`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// Address to bind (e.g. `127.0.0.1:8787`).
    pub bind_addr: String,
    /// Root data directory; houses `server.sqlite`, `projects/`, and `uploads/`.
    pub data_dir: PathBuf,
    /// Whether `POST /api/v1/auth/register` is enabled.
    pub allow_registration: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: DEFAULT_BIND_ADDR.to_string(),
            data_dir: PathBuf::from(DEFAULT_DATA_DIR),
            allow_registration: true,
        }
    }
}

impl ServerConfig {
    /// Builds configuration from `PAPYRION_BIND_ADDR`, `PAPYRION_DATA_DIR`, and
    /// `PAPYRION_ALLOW_REGISTRATION` (defaults: `127.0.0.1:8787`, `./data`, true).
    pub fn from_env() -> Self {
        let bind_addr = std::env::var("PAPYRION_BIND_ADDR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_BIND_ADDR.to_string());

        let data_dir = std::env::var("PAPYRION_DATA_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR));

        let allow_registration = std::env::var("PAPYRION_ALLOW_REGISTRATION")
            .ok()
            .map(|v| parse_bool(&v))
            .unwrap_or(true);

        Self {
            bind_addr,
            data_dir,
            allow_registration,
        }
    }

    /// Test-friendly constructor pointing at `data_dir` with registration enabled.
    pub fn for_tests(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            bind_addr: "127.0.0.1:0".to_string(),
            data_dir: data_dir.into(),
            allow_registration: true,
        }
    }
}

fn parse_bool(raw: &str) -> bool {
    match raw.trim().to_ascii_lowercase().as_str() {
        "0" | "false" | "no" | "off" => false,
        "1" | "true" | "yes" | "on" => true,
        _ => true,
    }
}
