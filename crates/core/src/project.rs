use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectMode {
    #[default]
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub mode: ProjectMode,
    pub root_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_opened_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionHistoryConfig {
    pub auto_interval_seconds: u64,
    pub max_auto_snapshots_per_doc: u32,
    pub max_storage_bytes_per_project: u64,
}

impl Default for VersionHistoryConfig {
    fn default() -> Self {
        Self {
            auto_interval_seconds: 300,
            max_auto_snapshots_per_doc: 30,
            max_storage_bytes_per_project: 104_857_600,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfig {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub assets_dir: String,
    pub boards_dir: String,
    pub default_status: String,
    pub version_history: VersionHistoryConfig,
}

impl ProjectConfig {
    pub fn new(id: impl Into<String>, name: impl Into<String>, created_at: DateTime<Utc>) -> Self {
        Self {
            schema_version: 1,
            id: id.into(),
            name: name.into(),
            created_at,
            assets_dir: "Assets".to_string(),
            boards_dir: "Boards".to_string(),
            default_status: "draft".to_string(),
            version_history: VersionHistoryConfig::default(),
        }
    }
}
