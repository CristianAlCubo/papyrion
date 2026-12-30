//! `papyrion-core` — pure domain models, validated paths, and errors.
//!
//! This crate performs **zero** filesystem, network, or async I/O. It is the
//! bottom of the dependency DAG and is shared by every other crate.

pub mod document;
pub mod error;
pub mod export;
pub mod git;
pub mod links;
pub mod naming;
pub mod path;
pub mod project;
pub mod recovery;
pub mod search;
pub mod settings;
pub mod sync;

pub use document::{
    DocumentMetadata, DocumentPayload, FileKind, FileNode, FrontmatterPatch, FrontmatterValue,
    SaveDocumentResult,
};
pub use error::{ApiError, DomainError, ErrorCode};
pub use export::{
    ExportFormat, ExportRequest, ExportResult, HtmlExportOptions, MarkdownExportOptions,
    PageOrientation, PaperSize, PdfLayoutOptions, ProjectZipOptions,
};
pub use git::DEFAULT_PROJECT_GITIGNORE;
pub use links::{BacklinkEntry, BrokenLinkEntry, InternalLinkRef};
pub use naming::note_file_stem;
pub use path::RelPath;
pub use project::{ProjectConfig, ProjectMode, ProjectSummary, VersionHistoryConfig};
pub use recovery::{
    RecoveryEntry, RecoveryReason, RecoveryResolution, SnapshotKind, VersionSnapshot,
};
pub use search::{CustomPropertyFilter, MatchedField, SearchFilter, SearchHit, SearchQuery};
pub use settings::{
    AppSettings, CodeBlockTheme, Language, ReadingFontFamily, ReadingPreferences, ThemeMode,
};
pub use sync::{
    FileManifestEntry, SyncAction, SyncConflict, SyncConflictKind, SyncManifest, SyncRunSummary,
    SyncStateStatus, SyncStatusPayload,
};

/// Current UTC timestamp helper shared across crates.
pub fn now_utc() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// Generates a new UUIDv7 identifier string.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
