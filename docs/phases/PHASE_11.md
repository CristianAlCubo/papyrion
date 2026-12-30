# Phase 11 — File-Level Sync, Offline Resilience & Conflict Resolution (`crates/sync` + Desktop UI)

## Goal & Traceability
Implement `crates/sync` (`papyrion-sync`) — filesystem manifest scanning, exact 3-way 9-case diff & conflict detection, resumable chunked transfer client with exponential backoff, offline queue, and non-destructive conflict resolution — and integrate remote project connection, Sync Status Bar, and Conflict Resolution Modal into the Desktop app.

- **Requirements:** `REQ-04`, `REQ-09`, `REQ-10`
- **Acceptance Criteria Covered:** `AC-10`
- **Prerequisites:** Phase 08 & Phase 10 complete

---

## Exact Files to Create / Modify

### `crates/sync` (`papyrion-sync`)
- `crates/sync/Cargo.toml`
  - Internal deps: `papyrion-core`, `papyrion-storage`, `papyrion-api`
  - External deps: `tokio`, `reqwest` (features: `json`, `stream`, `rustls-tls`), `sha2`, `hex`, `walkdir`, `serde`, `serde_json`, `chrono`, `uuid`, `tracing`
- `crates/sync/src/lib.rs`
- `crates/sync/src/manifest.rs` — `scan_project_manifest(root: &Path)`: walks project skipping `.git/**`, `.papyrion/cache/**`, `.papyrion/recovery/**`, `.papyrion/versions/**`, `.papyrion/sync/**`, `.papyrion/logs/**`, `*.papyrion.tmp`, `*.papyrion.partial` (includes `.papyrion/config.json`, `.gitignore`, `.md`, `.excalidraw`, `Assets/**`)
- `crates/sync/src/diff.rs` — Pure `compute_three_way_diff(base, local, remote)` implementing ALL 9 cases of `docs/SYNC_PROTOCOL.md §4`
- `crates/sync/src/state.rs` — Atomic load/save of `.papyrion/sync/state.json` and `.papyrion/sync/pending/` resumable upload bookmarks
- `crates/sync/src/client.rs` — `SyncEngine`:
  - Authenticates with Bearer token (`Authorization: Bearer <token>`).
  - Pulls remote manifest -> computes 3-way diff -> executes safe `PullUpsert`, `PullDelete` (archiving local file as `SnapshotKind::Recovery` before delete!), `PushUpsert` (single PUT < 2 MB; chunked resumable upload >= 2 MB), `PushDelete`.
  - Records any case 6–9 collision as a `SyncConflict` and downloads remote copy to `.papyrion/sync/conflicts/<id>.remote` without touching the user's active local file!
  - Handles network/offline errors cleanly: sets status to `Offline`, preserves pending resumable upload state, never crashes or blocks local editing.
- `crates/sync/src/conflict.rs` — `resolve_conflict(strategy)`: implements `keep_local`, `keep_remote` (snapshots local as `PreRestore` first!), `keep_both` (`<stem>.conflict-<timestamp>.<ext>`), and `manual` (`mergedContent`).
- Tests:
  - `crates/sync/tests/three_way_diff.rs`
  - `crates/sync/tests/sync_end_to_end.rs` (spins up real in-process `apps/server` router on an ephemeral port and syncs TWO independent desktop client `TempDir` workspaces!)

### Desktop Integration (`apps/desktop`)
- Create `apps/desktop/src-tauri/src/commands/sync.rs`:
  - `connect_remote_project` (authenticates or validates token, creates local working copy, runs initial pull sync, registers project in `ProjectRegistry`)
  - `sync_project_now`, `get_sync_status`, `resolve_sync_conflict`
- Register commands in `src-tauri/src/lib.rs`, wire secure credential storage (OS keyring or local encrypted/0600 auth config — never store tokens inside `.papyrion/config.json` which is Git-tracked!).
- Create `apps/desktop/src/stores/useSyncStore.ts`
- Create `apps/desktop/src/features/projects/ConnectRemoteModal.tsx` (Server URL, Login or Bearer Token, Remote Project list / Create Remote Project, Local Cache Folder picker).
- Create `apps/desktop/src/features/sync/`:
  - `SyncStatusBar.tsx` — Subtle status indicator in StatusBar (`Local Only`, `Synced`, `Syncing...`, `Offline`, `N Conflict(s)` in Copper/Danger) + manual "Sync Now" button.
  - `ConflictResolutionModal.tsx` — Reuses `DiffViewer` from Phase 06 to display Local vs Remote side-by-side + 4 non-destructive resolution buttons (`Keep Local`, `Keep Remote`, `Keep Both`, `Manual Merge`).

---

## Key Implementation Rules & Edge Cases

1. **NEVER Store Auth Tokens Inside Project Folders**:
   - Project folders are portable & Git-tracked! Store remote auth tokens ONLY in the app-level OS config directory (mode `0600` on Unix) or OS keyring, keyed by `(serverUrl, projectId)`.
2. **All 9 Diff Cases Covered Deterministically**:
   - Every single row of `docs/SYNC_PROTOCOL.md §4` MUST have a dedicated unit test in `three_way_diff.rs`.
3. **Offline Resilience**:
   - Stopping the server while a remote project is open MUST allow the user to keep editing, autosaving, searching, and creating checkpoints locally without modal error spam. Restarting the server and clicking "Sync Now" (or automatic reconnect interval) cleanly syncs all offline edits!
4. **Interrupted Transfer Recovery**:
   - Simulate dropping a 3 MB upload mid-stream (after 1 chunk), re-running `sync_project_now()`, and verifying it resumes from `receivedBytes` and finishes cleanly.

---

## Mandatory Automated Tests

1. **`crates/sync/tests/three_way_diff.rs`**:
   - Explicitly tests all 9 cases in the 3-way conflict matrix (`NoOp`, `PullUpsert`, `PullDelete`, `PushUpsert`, `PushDelete`, `both_created`, `both_modified`, `local_modified_remote_deleted`, `local_deleted_remote_modified`).
2. **`crates/sync/tests/sync_end_to_end.rs`**:
   - Client A creates note + image -> syncs -> Client B syncs -> receives identical note + image.
   - Offline edit on Client A + different offline edit on Client B on the SAME note -> Client A syncs -> Client B syncs -> Client B gets `SyncConflict (both_modified)` with local file UNTOUCHED (`AC-10`).
   - Test `keep_both`, `keep_remote` (verifying `PreRestore` snapshot created!), and `keep_local` resolutions until both clients converge cleanly.
   - Test 3 MB binary asset sync using chunked resumable upload.
3. Frontend Vitest test `ConflictResolutionModal.test.tsx` verifying all 4 resolution dispatches.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -r typecheck
pnpm -r test
pnpm -r build
```

## Definition of Done
- Two desktop working copies synchronize Markdown, Excalidraw boards, and large multimedia assets through `apps/server`.
- Offline editing works seamlessly; concurrent edits produce non-destructive conflicts resolved via UI.
- `docs/PROGRESS.md` Phase 11 tasks marked `[x]`.
