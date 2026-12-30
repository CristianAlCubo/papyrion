//! `papyrion-storage` — local filesystem backend, atomic persistence,
//! crash recovery, version history, and disposable SQLite FTS5 search index.

pub mod assets;
pub mod atomic;
pub mod backend;
pub mod index;
pub mod local;
pub mod recovery;
pub mod registry;
pub mod settings_store;
pub mod versions;

pub use assets::{
    compute_relative_markdown_link, import_asset_bytes, import_asset_from_file, AssetImportResult,
};
pub use atomic::{
    atomic_write_bytes, atomic_write_bytes_with_hash, sha256_bytes, sha256_file, AtomicWriteOutcome,
};
pub use backend::StorageBackend;
pub use index::{MetadataFacets, NoteCompletion, ProjectIndex};
pub use local::{
    BoardPayload, CreatedBoard, DocumentLinksResult, LocalStorageBackend, RebuildIndexResult,
};
pub use recovery::RecoveryManager;
pub use registry::ProjectRegistry;
pub use settings_store::SettingsStore;
pub use versions::{RetentionPolicy, VersionManager};
