# Phase 03 — Local Storage, Atomic Writes, Recovery, Versions & SQLite Cache (`crates/storage`)

## Goal & Traceability
Implement the complete local persistence engine in `crates/storage` (`papyrion-storage`): unified `StorageBackend` trait, symlink-safe path confinement, atomic file writes with optimistic concurrency, crash recovery journals, Zstd-deduplicated local version history, disposable SQLite FTS5 + metadata + link index, multimedia asset importer, and app-level project registry & settings store.

- **Requirements:** `REQ-04`, `REQ-08`, `REQ-10`, `REQ-14`, `REQ-15`
- **Acceptance Criteria Covered:** `AC-01`, `AC-02`, `AC-03`, `AC-10`
- **Prerequisites:** Phase 02 complete

---

## Exact Files to Create

- `crates/storage/Cargo.toml`
  - Internal deps: `papyrion-core`, `papyrion-markdown`
  - External deps: `tokio` (full/fs/rt/sync), `async-trait`, `rusqlite` (features: `bundled`, `vtab`), `zstd`, `sha2`, `hex`, `rand`, `walkdir`, `mime_guess`, `directories`, `chrono`, `uuid`, `serde`, `serde_json`, `tracing`
- `crates/storage/src/lib.rs`
- `crates/storage/src/atomic.rs` — `atomic_write_bytes`, `sha256_bytes`, `sha256_file`
- `crates/storage/src/backend.rs` — `#[async_trait] pub trait StorageBackend`
- `crates/storage/src/local.rs` — `LocalStorageBackend` (project init, tree listing, doc/board/binary CRUD, rename/move with reference rewriting, safe path confinement)
- `crates/storage/src/recovery.rs` — `RecoveryManager` (journal write/clear, `.papyrion.tmp` interrupted-write scanner, checksum validation, non-destructive `resolve_recovery`)
- `crates/storage/src/versions.rs` — `VersionManager` (`.zst` content-addressed blobs, `Checkpoint`/`AutoInterval`/`PreRestore`/`Recovery`, pruning, non-destructive `restore_version`)
- `crates/storage/src/index.rs` — `ProjectIndex` (disposable SQLite FTS5 + metadata + tags + properties + links/backlinks/broken links + full rebuild from disk)
- `crates/storage/src/assets.rs` — `import_asset` into `Assets/{Images,Videos,Audio,Attachments}/` with collision-safe naming & relative Markdown path computation
- `crates/storage/src/registry.rs` — App-level `projects.json` registry stored in OS config/data dir
- `crates/storage/src/settings_store.rs` — App-level `settings.json` store for `AppSettings` & `ReadingPreferences`
- Tests:
  - `crates/storage/tests/atomic_and_security.rs`
  - `crates/storage/tests/recovery_and_versions.rs`
  - `crates/storage/tests/index_and_search.rs`

---

## Key Implementation Rules & Edge Cases

### 1. Atomic Write & Path Confinement (`atomic.rs`, `local.rs`)
- Follow `docs/STORAGE_AND_RECOVERY.md §2` verbatim.
- `resolve_safe_path(root: &Path, rel: &RelPath)`:
  - Canonicalize `root`.
  - Walk existing ancestors of `root.join(rel)` and verify `canonical_ancestor.starts_with(&canonical_root)`.
  - Reject any symlink whose target escapes `canonical_root` with `DomainError::PathOutsideProject`.
- `write_document(path, content, expected_sha256)`:
  - Check optimistic lock (`expected_sha256`); return `DomainError::Conflict` on mismatch without touching disk (`AC-10`).
  - Write atomically; trigger `VersionManager::maybe_create_auto_snapshot`; update `ProjectIndex::upsert_document`.
- `create_project(root_path, name)`:
  - Creates `.papyrion/config.json`, `Assets/Images`, `Assets/Videos`, `Assets/Audio`, `Assets/Attachments`, `Boards`, `Notes`, and writes `.gitignore` ONLY if `.gitignore` does not already exist.
  - Initializes `.papyrion/cache/index.sqlite`.

### 2. Recovery Manager (`recovery.rs`)
- Follow `docs/STORAGE_AND_RECOVERY.md §4` verbatim.
- `scan_recovery_entries()` MUST detect BOTH:
  1. Valid `.papyrion/recovery/*.journal.json` entries whose `contentSha256 != current_disk_sha256`.
  2. Leftover `*.papyrion.tmp` / `*.papyrion.partial` files anywhere in the project (reason: `interrupted_write`).
- Corrupt journals (invalid JSON or SHA-256 mismatch) MUST NOT crash `scan_recovery_entries()` — return `corrupted: true` and log with `tracing::warn!`.
- `resolve_recovery`:
  - `restore_recovered`: snapshot disk file as `PreRestore` -> atomic write recovered content -> delete journal.
  - `keep_disk`: archive recovered content into version history as `SnapshotKind::Recovery` -> delete journal.
  - `save_as_copy`: atomic write to `<stem>.recovered-<timestamp>.md` -> delete journal.

### 3. Version Manager (`versions.rs`)
- Follow `docs/STORAGE_AND_RECOVERY.md §5` verbatim.
- Compress blobs with `zstd::encode_all(..., 3)`.
- Deduplicate by SHA-256.
- Pruning NEVER deletes `SnapshotKind::Checkpoint` entries!
- `restore_version` ALWAYS snapshots the current disk content as `SnapshotKind::PreRestore` BEFORE overwriting disk, and verifies restored blob SHA-256 before writing.

### 4. Disposable SQLite FTS5 Index (`index.rs`)
- Implement the exact DDL in `docs/CONTRACTS.md §4`.
- Deleting `.papyrion/cache/index.sqlite` and re-opening `LocalStorageBackend` MUST automatically rebuild the entire index (documents, tags, custom properties, FTS5, links, backlinks, broken links) from `.md` files on disk.
- Support filtering `SearchQuery` by:
  - Full-text query (`documents_fts MATCH ...`, safely escaping FTS5 special chars so user input like `"C++"` or `"a:b"` never causes SQLite syntax errors!)
  - `tags` (all specified tags must match)
  - `status`
  - `customProperty` (`prop_key` + `prop_value`)
  - `updatedAfter` / `updatedBefore`
- Support multi-project search by fanning out across requested `LocalStorageBackend` instances and merging hits sorted by score descending.

---

## Mandatory Automated Tests

1. **`atomic_and_security.rs`**:
   - Atomic write preserves previous file if failure occurs; optimistic lock mismatch returns `DomainError::Conflict` and preserves disk file (`AC-10`).
   - Symlink pointing outside project root is rejected with `DomainError::PathOutsideProject`.
   - `rename_or_move` updates incoming links across referencing notes and updates SQLite index.
2. **`recovery_and_versions.rs`**:
   - Simulated crash: write recovery journal -> reopen project -> `scan_recovery_entries` finds it -> test all 3 resolutions (`restore_recovered`, `keep_disk`, `save_as_copy`) (`AC-02`).
   - Simulated interrupted write: drop a `*.papyrion.tmp` sibling -> `scan_recovery_entries` surfaces it with `reason == InterruptedWrite`.
   - Version history: create auto snapshot + manual checkpoint -> verify deduplication on identical content -> prune auto snapshots while confirming checkpoints survive -> `restore_version` restores old content AND creates `PreRestore` snapshot preserving previous current version (`AC-03`).
3. **`index_and_search.rs`**:
   - Index 20 notes with YAML tags, status, custom fields, valid links, and broken links.
   - Verify full-text search, tag/status/custom-property filtering, backlinks, and broken link detection.
   - **Delete `index.sqlite`**, reopen project, verify full rebuild returns identical search & backlink results (`ADR-001`).
   - Verify special characters in search input (`C++`, `foo-bar`, `"quotes"`, `a*b:c`) do not crash FTS5.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Definition of Done
- `crates/storage` added to root `Cargo.toml`.
- All persistence, recovery, version history, security, and FTS5 tests pass.
- `docs/PROGRESS.md` Phase 03 tasks marked `[x]`.
