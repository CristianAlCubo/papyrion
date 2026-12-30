# Phase 10 — Papyrion Server & Remote API (`crates/api`, `apps/server`)

## Goal & Traceability
Implement the self-hosted async Rust server (`apps/server`) and shared HTTP/IPC protocol DTO crate (`crates/api`), providing authenticated remote project management, atomic file CRUD with optimistic concurrency (`ETag` / `If-Match`), streaming Range multimedia endpoints, server-side search, change logs, and resumable chunked uploads.

- **Requirements:** `REQ-03`, `REQ-04`, `REQ-09`
- **Prerequisites:** Phase 03 complete

---

## Exact Files to Create

### `crates/api` (`papyrion-api`)
- `crates/api/Cargo.toml` (deps: `papyrion-core`, `serde`, `serde_json`, `chrono`)
- `crates/api/src/lib.rs`
- `crates/api/src/error.rs` — `ApiError` struct (`code`, `message`, `details`, `retryable`) + `From<DomainError>` mapping + HTTP status code helper
- `crates/api/src/auth.rs` — `RegisterRequest`, `LoginRequest`, `LoginResponse`, `UserProfile`
- `crates/api/src/project.rs` — `CreateRemoteProjectRequest`, `RemoteProjectInfo`, `MoveEntryRequest`
- `crates/api/src/sync.rs` — `ServerManifestResponse`, `ChangeLogEntry`, `ChangesResponse`, `InitUploadRequest`, `InitUploadResponse`, `UploadStatusResponse`, `CommitUploadResponse`

### `apps/server` (`papyrion-server`)
- `apps/server/Cargo.toml`
  - Internal deps: `papyrion-core`, `papyrion-markdown`, `papyrion-storage`, `papyrion-api`
  - External deps: `axum`, `tokio` (full), `tower`, `tower-http` (trace, cors, limit), `rusqlite` (bundled), `argon2`, `rand`, `sha2`, `hex`, `dashmap`, `mime_guess`, `tracing`, `tracing-subscriber`, `chrono`, `uuid`, `serde`, `serde_json`, `anyhow`
- `apps/server/src/main.rs` — CLI/env startup (`PAPYRION_BIND_ADDR`, `PAPYRION_DATA_DIR`, `PAPYRION_ALLOW_REGISTRATION`), graceful shutdown on SIGINT/SIGTERM
- `apps/server/src/config.rs` — `ServerConfig` with sensible defaults (`127.0.0.1:8787`, `./data`)
- `apps/server/src/db.rs` — Server SQLite schema migrations matching `docs/SYNC_PROTOCOL.md §2` (`users`, `auth_tokens`, `projects`, `file_revisions`, `change_log`, `upload_sessions`)
- `apps/server/src/state.rs` — `ServerState` (`db`, `data_dir`, `project_locks: DashMap<String, Arc<RwLock<()>>>`, `backends: DashMap<String, Arc<LocalStorageBackend>>`)
- `apps/server/src/auth.rs` — Argon2id password hashing/verification, 256-bit opaque token generation, SHA-256 token lookup, Axum `AuthUser` extractor middleware
- `apps/server/src/routes/`:
  - `mod.rs` — `build_router(state)` (reusable in integration tests via `tower::ServiceExt::oneshot` or ephemeral TCP listener!)
  - `health.rs` — `GET /api/v1/health`
  - `auth.rs` — `POST /api/v1/auth/register`, `/login`, `/logout`
  - `projects.rs` — `GET/POST /api/v1/projects`, `GET /api/v1/projects/:id/tree`, `GET /api/v1/projects/:id/search`
  - `files.rs` — `GET/PUT/DELETE /api/v1/projects/:id/files/*path`, `POST /api/v1/projects/:id/move` (with `ETag`, `If-Match` optimistic locking -> `409 Conflict`, and HTTP `Range` support for `GET`!)
  - `sync.rs` — `GET /api/v1/projects/:id/sync/manifest`, `GET /api/v1/projects/:id/sync/changes?sinceRev=N`
  - `uploads.rs` — `POST /api/v1/projects/:id/uploads`, `GET/PUT /api/v1/projects/:id/uploads/:uploadId`, `POST /api/v1/projects/:id/uploads/:uploadId/commit`
- Tests:
  - `apps/server/tests/api_integration.rs`

---

## Key Implementation Rules & Edge Cases

1. **Zero Silent Overwrites on Concurrent Clients (`AC-10`)**:
   - Every mutating file operation (`PUT`, `DELETE`, `move`, `upload commit`) acquires the project's write lock in `project_locks`.
   - If `If-Match` header is supplied and does not match the current `sha256` on disk / `file_revisions`, return `409 Conflict` with `ApiError { code: CONFLICT, details: { expectedSha256, actualSha256 } }` without modifying disk!
   - Every successful file mutation increments `projects.current_rev`, updates `file_revisions` (or sets `deleted = 1` tombstone), and appends a row to `change_log` inside a single SQLite transaction AFTER atomic file write succeeds.
2. **Path & Ownership Authorization**:
   - Verify `projects.owner_user_id == auth_user.id` on every project route (return `403 Forbidden` or `404 Not Found` otherwise).
   - Validate every `*path` via `RelPath::parse` and reject `.papyrion/cache|recovery|versions|sync|logs` (only `.papyrion/config.json` and normal user paths allowed).
3. **Chunked Upload Safety**:
   - Store in-flight upload temp files in `<data_dir>/uploads/<uploadId>.part`.
   - Enforce exact `Content-Range: bytes start-end/total` sequential or offset writes; verify `total_bytes` cap; on `commit`, compute SHA-256 of `<uploadId>.part`, reject with `400 VALIDATION_ERROR` if hash mismatches `expectedSha256`, otherwise atomically move/copy into project path and clean up temp file.

---

## Mandatory Automated Tests (`apps/server/tests/api_integration.rs`)

1. **Auth Flow**: Register -> Login -> access protected route with Bearer token -> reject missing/invalid token with `401` -> Logout -> reject revoked token with `401`.
2. **Multi-User Isolation**: User B cannot read or write User A's project (`403`/`404`).
3. **File CRUD & Optimistic Concurrency**:
   - `PUT Notes/Hello.md` -> returns `ETag` and `rev = 1`.
   - `GET Notes/Hello.md` -> returns exact bytes and matching `ETag`.
   - `PUT` with stale `If-Match` -> returns `409 Conflict` and leaves disk content unchanged (`AC-10`).
   - `POST /move` renames file and records delete + upsert in `change_log`.
4. **Resumable Chunked Upload**:
   - Upload a 3.5 MB binary file in 1 MiB chunks; pause after chunk 2, query `GET /uploads/:id` to verify `receivedBytes == 2097152`, upload remaining chunks, `POST /commit` -> verify SHA-256 and `GET` with `Range: bytes=0-1023` returns `206 Partial Content`.
5. **Manifest & Incremental Changes**:
   - Verify `/sync/manifest` lists active files with exact hashes and `/sync/changes?sinceRev=1` returns only subsequent mutations.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Definition of Done
- `crates/api` and `apps/server` added to workspace and pass all HTTP integration tests cleanly.
- Server runs standalone against a local data directory with SQLite + standard portable project directories on disk.
- `docs/PROGRESS.md` Phase 10 tasks marked `[x]`.
