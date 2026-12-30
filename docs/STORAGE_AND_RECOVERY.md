# PAPYRION — Storage, Autosave, Crash Recovery, Version History & YAML Engine

This document specifies the exact persistence algorithms and on-disk formats implementing `REQ-04`, `REQ-10`, `REQ-14`, `REQ-15`, and Acceptance Criteria `AC-01`, `AC-02`, `AC-03`, `AC-04`, `AC-10`.

---

## 1. Project On-Disk Layout

```text
<ProjectRoot>/
├── .gitignore                        # Generated default (user-editable, Git-tracked)
├── .papyrion/
│   ├── config.json                   # Portable project config (Git-tracked)
│   ├── cache/
│   │   └── index.sqlite              # Disposable FTS5 + metadata + link cache (gitignored)
│   ├── recovery/
│   │   └── <path_sha256>.journal.json # Crash recovery journals (gitignored)
│   ├── versions/
│   │   └── <path_sha256>/
│   │       ├── index.json            # Snapshot metadata list (gitignored)
│   │       └── blobs/
│   │           └── <content_sha256>.zst # Deduplicated compressed snapshots (gitignored)
│   ├── sync/
│   │   ├── state.json                # Last-synced manifest & server binding (gitignored)
│   │   └── pending/                  # Interrupted chunked transfer state (gitignored)
│   └── logs/                         # Optional local project diagnostics (gitignored)
├── Assets/
│   ├── Images/
│   ├── Videos/
│   ├── Audio/
│   └── Attachments/
├── Boards/
│   └── *.excalidraw
└── **/*.md                           # Standard Markdown files with YAML Frontmatter
```

### `.papyrion/config.json` Schema (v1)

```json
{
  "schemaVersion": 1,
  "id": "0194b8c0-7a12-7c41-9f31-8a1e5d3a0001",
  "name": "My Project",
  "createdAt": "2026-12-18T12:00:00Z",
  "assetsDir": "Assets",
  "boardsDir": "Boards",
  "defaultStatus": "draft",
  "versionHistory": {
    "autoIntervalSeconds": 300,
    "maxAutoSnapshotsPerDoc": 30,
    "maxStorageBytesPerProject": 104857600
  }
}
```

### Default `.gitignore` Template (`REQ-10`)

Generated automatically on project creation (never overwrites an existing `.gitignore`):

```gitignore
# Papyrion internal caches & runtime state (never commit)
.papyrion/cache/
.papyrion/recovery/
.papyrion/versions/
.papyrion/sync/
.papyrion/logs/
*.papyrion.tmp
*.papyrion.partial

# OS artifacts
.DS_Store
Thumbs.db
desktop.ini
*~
```

> **Note:** `.papyrion/config.json`, all `.md` files, all `.excalidraw` boards, and `Assets/**` remain **tracked** by Git.

---

## 2. Atomic File Write Protocol (`crates/storage/src/atomic.rs`)

Every write to a user document (`.md`), board (`.excalidraw`), config, journal, or index JSON MUST use `atomic_write_bytes(target_path, bytes)`:

1. Validate `target_path` resides inside `project_root` via `resolve_safe_path`.
2. Ensure parent directory exists (`fs::create_dir_all`).
3. Create a sibling temporary file in the **same directory** (same filesystem/mount):
   `{parent}/.{filename}.{random_hex}.papyrion.tmp`
   with `OpenOptions::new().write(true).create_new(true)`.
4. Write all `bytes` (`write_all`) and compute `sha256` of written bytes.
5. Call `file.sync_all()` (`fsync`) to flush file contents and metadata to stable storage.
6. Drop/close the file handle.
7. Atomically replace target: `fs::rename(tmp_path, target_path)`.
   - On Windows, if rename fails due to existing target lock/antivirus, retry with short backoff (3 retries, 25ms/50ms/100ms) before returning `DomainError::Io`. Never delete the original before the temp file is flushed!
8. On Unix, open parent directory and call `dir.sync_all()` to persist the directory entry.
9. If any step before step 7 fails, attempt best-effort removal of `tmp_path` and return an error. **The previous valid file at `target_path` MUST remain completely untouched (`AC-10`).**

### Optimistic Concurrency Check

`write_document(path, content, expected_sha256: Option<&str>)`:
- If `expected_sha256` is `Some(expected)` and the file currently exists on disk:
  - Compute SHA-256 of current file on disk.
  - If `disk_sha256 != expected`, **ABORT** and return `DomainError::Conflict { path, expected_sha256, actual_sha256 }`.
  - Never silently overwrite external edits!

### Incomplete / Interrupted Write Detection

On project open and document open, scan for leftover `*.papyrion.tmp` or `*.papyrion.partial` files:
- Any leftover `.papyrion.tmp` file indicates a crash during a write operation.
- Do NOT blindly delete it if it contains non-empty valid UTF-8 content that differs from the target file: surface it as a `RecoveryEntry` with `reason = "interrupted_write"` so the user can inspect or discard it via the Recovery UI!
- Empty (0-byte) or binary-corrupted `.tmp` files are moved to `.papyrion/recovery/corrupt/` and logged via `tracing::warn!`.

---

## 3. Autosave State Machine (`REQ-14`, `AC-01`, `AC-08`)

Implemented as a pure state machine in `packages/shared/src/autosave.ts` and orchestrated by `useDocumentStore`:

### States

| State | UI Label | Accent Token | Meaning |
| --- | --- | --- | --- |
| `saved` | `Saved` | `--color-accent-sage` | In-memory buffer equals last persisted file on disk |
| `unsaved` | `Unsaved Changes` | `--color-accent-copper` | Buffer modified; debounce timer active |
| `saving` | `Saving...` | `--color-accent-slate` | Atomic write IPC in flight |
| `error` | `Save Error` | `--color-danger` | Last write failed; changes still safe in memory + recovery journal; Retry button shown |

### Timing Rules

- **Immediate dirty feedback**: On the very first keystroke or metadata change, transition `saved -> unsaved` synchronously (0ms UI delay).
- **Autosave debounce**: `1000ms` after the last edit.
- **Autosave max-wait**: `5000ms` during continuous uninterrupted typing (guarantees writes happen even if the user types nonstop for minutes).
- **Recovery journal heartbeat**: Write `.papyrion/recovery/<hash>.journal.json` `300ms` after edit begins and at most once every `2000ms` while `unsaved` or `error`.
- **Save completion**:
  - When `write_document` returns `{ sha256, modifiedAt }`:
    - If buffer has NOT changed further while IPC was in flight: transition `saving -> saved`, update `savedContent` and `savedSha256`, delete the corresponding recovery journal (`clear_recovery_journal`).
    - If buffer DID change while IPC was in flight: update `savedSha256`, remain in `unsaved`, and immediately schedule next debounced save!
- **Save failure**:
  - Transition `saving -> error`, preserve `lastError`, **KEEP recovery journal intact**, keep unsaved content in memory, show explicit `Save Error` badge + `Retry Save` button.
- **Mandatory Flush Triggers**:
  1. Navigating to another document or board (`await flushActiveDocument()` BEFORE unloading current document).
  2. Switching projects.
  3. Triggering an export or sync.
  4. Closing the desktop window: Tauri `on_window_event(WindowEvent::CloseRequested)` prevents immediate close -> emits `papyrion://flush-before-close` to frontend -> frontend flushes pending save (timeout 3000ms; if save fails, writes recovery journal and prompts user) -> invokes `confirm_app_close`.

### Consistent Attachment & Reference Persistence

When inserting a multimedia attachment:
1. First persist the binary asset into `Assets/{Images,Videos,Audio,Attachments}/` via atomic write.
2. Only AFTER the asset write returns its confirmed relative path does the editor insert the Markdown link and trigger document autosave.
3. This guarantees a saved Markdown document never references a half-written or non-existent asset.

---

## 4. Crash Recovery System (`crates/storage/src/recovery.rs`, `AC-02`)

### Journal File Format

Path: `.papyrion/recovery/<sha256(rel_path)>.journal.json`

```json
{
  "schemaVersion": 1,
  "projectId": "0194b8c0-7a12-7c41-9f31-8a1e5d3a0001",
  "docPath": "Notes/Architecture.md",
  "baseSha256": "e3b0c44298fc1c149afbf4c8996fb924...",
  "contentSha256": "9f86d081884c7d659a2feaa0c55ad015...",
  "updatedAt": "2026-12-18T14:22:11.402Z",
  "reason": "unsaved_journal",
  "content": "---\ntitle: Architecture\n---\n\nUnsaved edits..."
}
```

### Integrity & Detection Rules

1. Every journal is written via `atomic_write_bytes`.
2. On reading a journal, compute `sha256(entry.content)` and compare with `entry.contentSha256`:
   - If mismatch or malformed JSON -> mark entry as `corrupted = true` (do not crash app; report in diagnostics).
3. On project open (`scan_recovery_entries`) or document open:
   - Compare journal's `contentSha256` against the current on-disk document's SHA-256.
   - If `journal.contentSha256 == disk_sha256` -> journal is stale/redundant; delete it cleanly.
   - If `journal.contentSha256 != disk_sha256` -> surface a `RecoveryEntry` to the UI!
4. **Never silently discard recoverable content (`REQ-14`).**

### Recovery Actions (UI -> Rust IPC `resolve_recovery`)

When recoverable versions exist, the Recovery UI displays a side-by-side diff (Disk Version vs Recovered Snapshot, with timestamps and line diff) and offers 3 explicit choices:

1. **`restore_recovered`**:
   - First creates a `pre_restore` version snapshot of the current disk file (if it exists).
   - Atomically writes the recovered content to `docPath`.
   - Deletes the recovery journal.
2. **`keep_disk`**:
   - Archives the discarded journal into version history with `kind = "recovery"` (so even an accidental click is recoverable!) and deletes the active journal file.
3. **`save_as_copy`**:
   - Atomically writes the recovered content to `<stem>.recovered-<YYYYMMDD-HHMMSS>.md` in the same folder.
   - Leaves original disk file intact and deletes the active journal file.

---

## 5. Local Version History (`crates/storage/src/versions.rs`, `AC-03`)

### Storage Layout

```text
.papyrion/versions/<sha256(rel_path)>/
├── index.json
└── blobs/
    └── <content_sha256>.zst     # Zstd compressed (level 3) raw document bytes
```

### Snapshot Kinds (Explicit Distinction)

```rust
pub enum SnapshotKind {
    Checkpoint,    // User-triggered intentional version ("Save Checkpoint" + optional label)
    AutoInterval,  // Automatic periodic snapshot (default every 5 min when content changed)
    PreRestore,    // Automatic safety snapshot created immediately before restoring another version
    Recovery,      // Archived crash-recovery snapshot
}
```

### `index.json` Entry Schema

```json
{
  "schemaVersion": 1,
  "docPath": "Notes/Architecture.md",
  "snapshots": [
    {
      "id": "0194b8e2-11ab-7b30-8201-c11200000001",
      "kind": "checkpoint",
      "label": "Before rewriting sync section",
      "contentSha256": "a1b2c3...",
      "byteSize": 4820,
      "createdAt": "2026-12-18T14:30:00Z"
    }
  ]
}
```

### Deduplication & Storage Hygiene

- **Content deduplication**: Before creating an `AutoInterval` snapshot, compare `content_sha256` with the latest snapshot's `contentSha256`. If identical, skip (zero redundant writes!).
- **Shared blobs**: If multiple snapshot entries share the same `contentSha256`, only one `.zst` blob exists on disk.
- **Interval throttling**: `AutoInterval` runs only during document save if `(now - last_auto_snapshot_at) >= config.versionHistory.autoIntervalSeconds` (default `300s`).
- **Retention pruning**:
  - Keep ALL `Checkpoint` snapshots indefinitely (never auto-pruned!).
  - Keep at most `maxAutoSnapshotsPerDoc` (default `30`) `AutoInterval` snapshots per document (prune oldest first, then garbage-collect unreferenced `.zst` blobs).
  - Keep `PreRestore` and `Recovery` snapshots up to 20 per document.
- **Non-Destructive Restore (`restore_version(doc_path, snapshot_id)`)**:
  1. Read current file on disk.
  2. Save current file as a new snapshot with `kind = SnapshotKind::PreRestore`, `label = Some("Auto-saved before restoring version <timestamp>")`.
  3. Decompress target snapshot blob and verify its SHA-256 matches `snapshot.contentSha256`.
  4. Atomically write restored bytes to `doc_path`.
  5. Re-index the document and return the restored `Document`.

---

## 6. YAML Frontmatter Round-Trip Engine (`crates/markdown/src/frontmatter.rs`, `REQ-15`, `AC-04`)

### Core Requirement

Editing standard properties (`title`, `description`, `created`, `updated`, `tags`, `status`) or adding/editing custom fields through the GUI MUST **NEVER drop or corrupt unknown YAML properties** (nested maps, arrays, booleans, numbers, custom keys).

### Frontmatter Detection Rules

A Markdown file has YAML Frontmatter if and only if:
1. It starts with `---\n` or `---\r\n` at byte offset 0 (optionally after a UTF-8 BOM, which is normalized away cleanly).
2. A closing delimiter line `\n---\n`, `\n---\r\n`, `\n---` (at EOF), or `\n...\n` exists.
3. Everything between the delimiters is parsed as a YAML mapping (`serde_yaml::Mapping`, which preserves insertion order in `serde_yaml` / `serde_yml` via `IndexMap`-backed mapping!).

> **Important Crate Note:** Use `serde_yml` (maintained fork of `serde_yaml`) OR `yaml-rust2` + `indexmap` so key ordering is 100% deterministic and preserved across edits. Avoid `serde_json::Value` round-trips because JSON objects lose YAML key order and YAML-native date/multiline fidelity!

### Canonical Standard Fields & Types

| Field | Type | Behavior |
| --- | --- | --- |
| `id` | `Option<String>` | Optional UUIDv7 stable document ID (preserved if present; never required to open a doc) |
| `title` | `Option<String>` | Document title (UI falls back to filename stem if absent) |
| `description` | `Option<String>` | Short summary |
| `created` | `Option<String>` | `YYYY-MM-DD` (or ISO-8601); preserved verbatim if already set; auto-populated on new note creation |
| `updated` | `Option<String>` | `YYYY-MM-DD` (or ISO-8601); optionally updated on save if `updated` key exists or metadata is edited |
| `tags` | `Vec<String>` | Normalized YAML sequence of strings (also accepts comma-separated string gracefully on read, serialized as YAML list on write) |
| `status` | `Option<String>` | Suggested values: `draft`, `in-progress`, `review`, `published`, `archived`, or any custom string |
| `custom` | `IndexMap<String, FrontmatterValue>` | Every other YAML key (scalars, lists, nested maps) preserved verbatim in original key order |

### Patch Algorithm (`patch_frontmatter(raw_markdown, patch)`)

1. Split `raw_markdown` into `(Option<raw_yaml>, body, line_ending)`.
2. If `raw_yaml` exists, parse into an ordered YAML Mapping (`IndexMap<String, YamlValue>`). If `raw_yaml` is invalid YAML, return `DomainError::InvalidFrontmatter` — NEVER silently wipe the user's frontmatter!
3. Apply ONLY the fields explicitly modified in `FrontmatterPatch`:
   - `set`: updates existing key in-place (preserving its position!) or appends new key at the end.
   - `remove`: removes only keys explicitly listed in `patch.remove`.
   - All keys NOT mentioned in `patch.set` or `patch.remove` remain untouched with their exact original `YamlValue` and ordering!
4. Serialize the ordered mapping back to clean YAML between `---` delimiters using the document's original line ending (`\n` or `\r\n`), and reattach `body` verbatim (byte-for-byte identical body!).

### Mandatory Golden Round-Trip Tests (`crates/markdown/tests/frontmatter_roundtrip.rs`)

1. Document with unknown nested YAML (`author: { name: "Ada", orcid: "0000-0001" }`, `custom_score: 42`, `publish: false`, `extra_list: [a, b]`) -> edit `title` and add tag `"rust"` -> verify ALL unknown keys, types, nested maps, and body bytes remain 100% intact.
2. Document with NO frontmatter -> add `status: draft` via UI -> verify valid `---\nstatus: draft\n---\n\n` prepended without altering body.
3. Document with malformed YAML frontmatter -> read succeeds with `frontmatter_error: Some(...)` so user can fix it in Editing Mode, and GUI patch refuses to overwrite it destructively.
