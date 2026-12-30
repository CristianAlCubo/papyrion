# PAPYRION — Server & File-Level Synchronization Protocol

Implements `REQ-09`, `REQ-10` (Git separation), and `AC-10` (never silently overwrite user data).

---

## 1. Design Principles

1. **File-level, hash-addressed sync**: Synchronization tracks normalized relative POSIX paths (`RelPath`), SHA-256 content hashes, file sizes, and monotonic per-project server revisions (`serverRev: u64`).
2. **Offline-first**: Local working copies remain fully readable, editable, searchable, and autosaved without network connectivity.
3. **Zero silent overwrites**: Every concurrent edit or modify-vs-delete collision produces an explicit `SyncConflict` record.
4. **Decoupled from Git**: `.papyrion/sync/` is gitignored; sync ignores `.git/**`, `.papyrion/cache/**`, `.papyrion/recovery/**`, `.papyrion/versions/**`, `.papyrion/sync/**`, and `*.papyrion.tmp`.

---

## 2. Server Architecture (`apps/server`)

### Server SQLite Database (`<data_dir>/server.sqlite`)

```sql
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,              -- UUIDv7
    username TEXT UNIQUE NOT NULL,
    password_hash TEXT NOT NULL,      -- Argon2id PHC string
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS auth_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_sha256 TEXT UNIQUE NOT NULL,
    label TEXT,
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,              -- UUIDv7
    owner_user_id TEXT NOT NULL REFERENCES users(id),
    name TEXT NOT NULL,
    slug TEXT UNIQUE NOT NULL,
    current_rev INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS file_revisions (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    sha256 TEXT,                      -- NULL when deleted (tombstone)
    size_bytes INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (project_id, path)
);

CREATE TABLE IF NOT EXISTS change_log (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    rev INTEGER NOT NULL,
    path TEXT NOT NULL,
    action TEXT NOT NULL,             -- 'upsert' | 'delete'
    sha256 TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (project_id, rev)
);

CREATE TABLE IF NOT EXISTS upload_sessions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    total_bytes INTEGER NOT NULL,
    received_bytes INTEGER NOT NULL DEFAULT 0,
    expected_sha256 TEXT NOT NULL,
    expected_base_sha256 TEXT,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
```

- Actual project files live as standard files on server disk at `<data_dir>/projects/<project_id>/` using the **exact same `LocalStorageBackend` and atomic writes** from `crates/storage`!
- Concurrency: `AppState` holds a `DashMap<ProjectId, Arc<tokio::sync::RwLock<()>>>` so writes to the same project serialize cleanly while different projects run in parallel.

---

## 3. Local Sync State (`.papyrion/sync/state.json`)

```json
{
  "schemaVersion": 1,
  "serverUrl": "https://notes.example.com",
  "remoteProjectId": "0194b8c0-...",
  "deviceId": "desktop-linux-9a12",
  "lastSyncedRev": 42,
  "lastSyncedAt": "2026-12-18T15:00:00Z",
  "baseFiles": {
    "Notes/Architecture.md": {
      "sha256": "a1b2c3...",
      "sizeBytes": 4120,
      "rev": 41
    }
  },
  "unresolvedConflicts": []
}
```

---

## 4. Three-Way Manifest Diff & Conflict Matrix (`crates/sync/src/diff.rs`)

On every sync cycle, `papyrion-sync` computes:
- `B` = `baseFiles[path]` (hash at last successful sync; `None` if file did not exist then)
- `L` = current local filesystem scan (`None` if absent locally)
- `R` = current remote server manifest (`None` if absent or tombstoned on server)

### Exact 9-Case Decision Table

| # | Condition (`B`, `L`, `R`) | Classification | Action |
| --- | --- | --- | --- |
| 1 | `L == R` (both absent or same SHA-256) | `NoOp` | Update base manifest to `L`/`R` |
| 2 | `B == L` and `R != B` (`R` exists) | `PullUpsert` | Download `R` atomically to local; update base |
| 3 | `B == L` and `R == None` | `PullDelete` | Move local file to version snapshot (`recovery`) then delete local; update base |
| 4 | `B == R` and `L != B` (`L` exists) | `PushUpsert` | Upload `L` with `If-Match: B` (or create if `B == None`); update base |
| 5 | `B == R` and `L == None` | `PushDelete` | Send `DELETE` with `If-Match: B`; update base |
| 6 | `B == None`, `L != None`, `R != None`, `L != R` | **CONFLICT (`both_created`)** | Record `SyncConflict`; do NOT overwrite |
| 7 | `B != None`, `L != B`, `R != B`, `L != R` (both exist) | **CONFLICT (`both_modified`)** | Record `SyncConflict`; do NOT overwrite |
| 8 | `B != None`, `L != B` (`L` exists), `R == None` | **CONFLICT (`local_modified_remote_deleted`)** | Record `SyncConflict`; keep local file intact |
| 9 | `B != None`, `L == None`, `R != B` (`R` exists) | **CONFLICT (`local_deleted_remote_modified`)** | Record `SyncConflict`; download remote copy into conflict buffer |

---

## 5. Non-Destructive Conflict Resolution

Whenever a conflict occurs:
1. Download the remote version (if it exists) into `.papyrion/sync/conflicts/<conflict_id>.remote`.
2. Record a `SyncConflict` entry in `.papyrion/sync/state.json` and emit Tauri event `papyrion://sync-conflicts-changed`.
3. Never modify the user's active local file until the user chooses a resolution in `ConflictResolutionModal`:
   - **`keep_local`**: Push local version to server (overriding remote rev) and update base manifest.
   - **`keep_remote`**: Snapshot current local version as `PreRestore` in version history, atomically replace local file with remote version, and update base manifest.
   - **`keep_both`**: Keep local file at `path`; save remote version to `<stem>.conflict-<YYYYMMDD-HHMMSS>.<ext>` and push the new copy so both devices see both files.
   - **`manual`**: User edits merged Markdown in side-by-side editor -> snapshot local as `PreRestore` -> atomically save merged content -> push to server.

---

## 6. Resumable Chunked Transfers for Large Multimedia Assets

Files smaller than **2 MB** (`.md`, `.excalidraw`, small images) transfer in a single `PUT /api/v1/projects/:id/files/*path` call.

Files **>= 2 MB** (videos, large audio, high-res images) use the resumable chunked upload protocol:
1. `POST /api/v1/projects/:id/uploads` -> `{ uploadId, chunkSize: 1048576 }` (1 MiB chunks).
2. Client persists `{ uploadId, path, nextOffset, expectedSha256 }` in `.papyrion/sync/pending/<hash>.json`.
3. Client streams chunks via `PUT /api/v1/projects/:id/uploads/:uploadId` with `Content-Range: bytes <start>-<end>/<total>`.
4. If network drops mid-transfer, on reconnect client queries `GET /api/v1/projects/:id/uploads/:uploadId` to obtain `receivedBytes` and resumes from that exact offset!
5. `POST /api/v1/projects/:id/uploads/:uploadId/commit` verifies full SHA-256 on server, atomically renames temp upload to project path, increments `serverRev`, and returns new revision metadata.
6. Downloads of large files support HTTP `Range` requests to resume interrupted downloads into `.papyrion/sync/pending/<hash>.part` before verifying SHA-256 and atomically renaming into place.
