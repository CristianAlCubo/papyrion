//! `papyrion-sync` — file-level hash sync, 3-way diff, resumable chunked
//! transfers, offline resilience, and non-destructive conflict resolution.

pub mod client;
pub mod conflict;
pub mod diff;
pub mod manifest;
pub mod state;

pub use client::{manifest_entries_to_map, SyncConfig, SyncEngine};
pub use conflict::{apply_conflict_resolution, ResolutionOutcome, SyncResolutionStrategy};
pub use diff::{compute_three_way_diff, DiffDecision};
pub use manifest::{is_excluded_path, scan_local_files, scan_local_map, FileMeta, LocalFile};
pub use state::{BaseFileState, PendingUpload, SyncState, SyncStatusFile};
