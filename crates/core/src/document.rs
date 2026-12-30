use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::path::RelPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Folder,
    Markdown,
    Excalidraw,
    Image,
    Video,
    Audio,
    Other,
}

impl FileKind {
    pub fn from_extension(ext: Option<&str>) -> Self {
        match ext.map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("md") | Some("markdown") => FileKind::Markdown,
            Some("excalidraw") => FileKind::Excalidraw,
            Some("png") | Some("jpg") | Some("jpeg") | Some("gif") | Some("webp") | Some("svg")
            | Some("bmp") | Some("avif") => FileKind::Image,
            Some("mp4") | Some("webm") | Some("mov") | Some("mkv") | Some("avi") => FileKind::Video,
            Some("mp3") | Some("wav") | Some("ogg") | Some("flac") | Some("m4a") | Some("aac") => {
                FileKind::Audio
            }
            _ => FileKind::Other,
        }
    }

    pub fn from_path(path: &RelPath) -> Self {
        if path.as_str() == "Assets/Images" || path.as_str().starts_with("Assets/Images/") {
            return if path.extension().is_some() {
                FileKind::Image
            } else {
                FileKind::Folder
            };
        }
        if path.as_str() == "Assets/Videos" || path.as_str().starts_with("Assets/Videos/") {
            return if path.extension().is_some() {
                FileKind::Video
            } else {
                FileKind::Folder
            };
        }
        if path.as_str() == "Assets/Audio" || path.as_str().starts_with("Assets/Audio/") {
            return if path.extension().is_some() {
                FileKind::Audio
            } else {
                FileKind::Folder
            };
        }
        FileKind::from_extension(path.extension())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub kind: FileKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<FileNode>>,
}

/// Lossless representation of arbitrary YAML frontmatter values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FrontmatterValue {
    Null,
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Array(Vec<FrontmatterValue>),
    Object(IndexMap<String, FrontmatterValue>),
}

impl FrontmatterValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            FrontmatterValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            FrontmatterValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Renders a scalar value as a string for filtering/metadata display.
    pub fn to_display_string(&self) -> String {
        match self {
            FrontmatterValue::Null => "null".to_string(),
            FrontmatterValue::Bool(b) => b.to_string(),
            FrontmatterValue::Integer(i) => i.to_string(),
            FrontmatterValue::Float(f) => f.to_string(),
            FrontmatterValue::String(s) => s.clone(),
            FrontmatterValue::Array(items) => items
                .iter()
                .map(|v| v.to_display_string())
                .collect::<Vec<_>>()
                .join(", "),
            FrontmatterValue::Object(map) => serde_json::to_string(map).unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default)]
    pub custom_fields: Vec<(String, FrontmatterValue)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_error: Option<String>,
}

impl DocumentMetadata {
    /// Whether the metadata has an unparsed/unknown or empty title.
    pub fn display_title(&self, fallback_stem: &str) -> String {
        match self.title.as_deref() {
            Some(t) if !t.trim().is_empty() => t.to_string(),
            _ => fallback_stem.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPayload {
    pub project_id: String,
    pub path: String,
    pub raw_content: String,
    pub body_content: String,
    pub metadata: DocumentMetadata,
    pub sha256: String,
    pub modified_at: DateTime<Utc>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontmatterPatch {
    #[serde(default)]
    pub set: Vec<(String, FrontmatterValue)>,
    #[serde(default)]
    pub remove: Vec<String>,
}

impl FrontmatterPatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(mut self, key: impl Into<String>, value: FrontmatterValue) -> Self {
        self.set.push((key.into(), value));
        self
    }

    pub fn remove(mut self, key: impl Into<String>) -> Self {
        self.remove.push(key.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDocumentResult {
    pub path: String,
    pub sha256: String,
    pub modified_at: DateTime<Utc>,
    pub size_bytes: u64,
    pub auto_snapshot_created: bool,
}
