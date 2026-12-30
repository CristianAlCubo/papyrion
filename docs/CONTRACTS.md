# PAPYRION — Canonical Data Models, IPC Commands, HTTP API & SQLite Schema

This document is the **single source of truth** for all contracts crossing Rust crates, Tauri IPC, Axum HTTP, and TypeScript packages. Implementer agents MUST match field names, types, and casing (`camelCase` in JSON) verbatim.

---

## 1. Core Domain Contracts (`crates/core` ↔ `packages/shared`)

All JSON payloads use `#[serde(rename_all = "camelCase")]`. All timestamps are UTC ISO-8601 strings (`chrono::DateTime<Utc>`). All project-relative paths are POSIX `/` strings without leading slash.

### 1.1 Projects & File Tree

```ts
export type ProjectMode = 'local' | 'remote';

export interface ProjectSummary {
  id: string;                 // UUIDv7
  name: string;
  mode: ProjectMode;
  rootPath: string;           // Local filesystem path (working copy for remote)
  remoteUrl?: string;         // Present when mode === 'remote'
  remoteProjectId?: string;
  lastOpenedAt?: string;
  createdAt: string;
}

export interface ProjectConfig {
  schemaVersion: number;      // 1
  id: string;
  name: string;
  createdAt: string;
  assetsDir: string;          // default "Assets"
  boardsDir: string;          // default "Boards"
  defaultStatus: string;      // default "draft"
  versionHistory: {
    autoIntervalSeconds: number;      // default 300
    maxAutoSnapshotsPerDoc: number;   // default 30
    maxStorageBytesPerProject: number;// default 104857600 (100 MB)
  };
}

export type FileKind = 'folder' | 'markdown' | 'excalidraw' | 'image' | 'video' | 'audio' | 'other';

export interface FileNode {
  name: string;
  path: string;               // normalized relative POSIX path
  kind: FileKind;
  sizeBytes?: number;
  modifiedAt?: string;
  children?: FileNode[];      // present when kind === 'folder'
}
```

### 1.2 Documents & Frontmatter Metadata

```ts
export type FrontmatterValue =
  | null
  | boolean
  | number
  | string
  | FrontmatterValue[]
  | { [key: string]: FrontmatterValue };

export interface DocumentMetadata {
  id?: string;
  title?: string;
  description?: string;
  created?: string;
  updated?: string;
  tags: string[];
  status?: string;
  /** Preserves ordered custom/unknown fields as [key, value] tuples for lossless UI display */
  customFields: Array<[string, FrontmatterValue]>;
  /** Present if existing YAML frontmatter could not be parsed */
  parseError?: string;
}

export interface DocumentPayload {
  projectId: string;
  path: string;
  rawContent: string;
  bodyContent: string;
  metadata: DocumentMetadata;
  sha256: string;
  modifiedAt: string;
  sizeBytes: number;
}

export interface FrontmatterPatch {
  /** Key-value updates applied in place (or appended if new) */
  set: Array<[string, FrontmatterValue]>;
  /** Keys explicitly removed by the user */
  remove: string[];
}

export interface SaveDocumentResult {
  path: string;
  sha256: string;
  modifiedAt: string;
  sizeBytes: number;
  autoSnapshotCreated: boolean;
}
```

### 1.3 Recovery & Version History

```ts
export type RecoveryReason = 'unsaved_journal' | 'interrupted_write';

export interface RecoveryEntry {
  id: string;                 // hash key identifying the journal
  projectId: string;
  docPath: string;
  reason: RecoveryReason;
  baseSha256?: string;
  recoveredSha256: string;
  diskSha256?: string;
  updatedAt: string;
  recoveredContent: string;
  diskContent?: string;
  corrupted: boolean;
}

export type RecoveryResolution = 'restore_recovered' | 'keep_disk' | 'save_as_copy';

export type SnapshotKind = 'checkpoint' | 'auto_interval' | 'pre_restore' | 'recovery';

export interface VersionSnapshot {
  id: string;                 // UUIDv7
  docPath: string;
  kind: SnapshotKind;
  label?: string;
  contentSha256: string;
  byteSize: number;
  createdAt: string;
}
```

### 1.4 References, Backlinks & Search

```ts
export interface InternalLinkRef {
  rawText: string;            // e.g. "[[Notes/Arch|Architecture]]"
  targetPath?: string;        // resolved relative path (undefined if broken)
  targetId?: string;          // stable frontmatter id if referenced via id:
  heading?: string;           // optional #heading anchor
  alias?: string;
  line: number;               // 1-based line number
  isEmbed: boolean;           // true for ![[...]]
  isBroken: boolean;
}

export interface BacklinkEntry {
  sourcePath: string;
  sourceTitle: string;
  line: number;
  excerpt: string;
}

export interface BrokenLinkEntry {
  sourcePath: string;
  sourceTitle: string;
  rawText: string;
  line: number;
}

export interface SearchFilter {
  projectIds?: string[];      // empty/undefined = active project; ['*'] = all registered projects
  tags?: string[];
  status?: string;
  customProperty?: { key: string; value: string };
  updatedAfter?: string;
  updatedBefore?: string;
}

export interface SearchQuery {
  text: string;
  filter?: SearchFilter;
  limit?: number;             // default 50
}

export interface SearchHit {
  projectId: string;
  projectName: string;
  path: string;
  title: string;
  excerpt: string;            // snippet with match markers
  tags: string[];
  status?: string;
  score: number;
  matchedIn: Array<'title' | 'filename' | 'content' | 'metadata'>;
}
```

### 1.5 Export Contracts

```ts
export type ExportFormat = 'markdown' | 'html' | 'pdf' | 'project_zip';
export type PaperSize = 'A4' | 'A5' | 'Letter' | 'Legal';
export type PageOrientation = 'portrait' | 'landscape';

export interface PdfLayoutOptions {
  paperSize: PaperSize;
  orientation: PageOrientation;
  marginTopMm: number;        // default 20
  marginRightMm: number;      // default 20
  marginBottomMm: number;     // default 20
  marginLeftMm: number;       // default 20
  includeHeaderFooter: boolean;
}

export interface HtmlExportOptions {
  selfContained: boolean;     // true = inline CSS + base64 assets; false = asset-linked folder
  includeToc: boolean;
}

export interface MarkdownExportOptions {
  bundleAssets: boolean;      // copy referenced local assets & rewrite relative links
  convertWikilinks: boolean;  // convert [[Note]] to standard relative [Note](./Note.md)
}

export interface ProjectZipOptions {
  includeGitFolder: boolean;  // default false
  includeVersionHistory: boolean; // default false
}

export interface ExportRequest {
  projectId: string;
  docPath?: string;           // required for markdown/html/pdf; omitted for project_zip
  format: ExportFormat;
  outputPath: string;         // user-selected destination path
  pdf?: PdfLayoutOptions;
  html?: HtmlExportOptions;
  markdown?: MarkdownExportOptions;
  projectZip?: ProjectZipOptions;
}

export interface ExportResult {
  outputPath: string;
  format: ExportFormat;
  bytesWritten: number;
  warnings: string[];
  fallbackPrintHtmlPath?: string; // populated if headless PDF engine unavailable on host
}
```

### 1.6 Preferences & Theme Settings

```ts
export type ThemeMode = 'dark' | 'light';

export interface ReadingPreferences {
  fontFamily: 'source-serif-4' | 'ibm-plex-sans' | 'ibm-plex-mono';
  fontSizePx: number;         // 14..24, default 17
  contentWidthPx: number;     // 560..1100, default 740
  lineHeight: number;         // 1.3..2.1, default 1.7
  paragraphSpacingEm: number; // 0.6..2.0, default 1.15
  codeTheme: 'editorial-dark' | 'editorial-light' | 'match-ui';
  codeFontSizePx: number;     // 12..18, default 14
}

export interface AppSettings {
  theme: ThemeMode;
  reading: ReadingPreferences;
  autosaveDebounceMs: number; // default 1000
  lastActiveProjectId?: string;
  sidebarWidthPx: number;     // default 250
  inspectorWidthPx: number;   // default 290
  chromiumPath?: string;      // optional override for PDF export
}
```

### 1.7 Unified Error Envelope (`crates/api/src/error.rs`)

```ts
export type ErrorCode =
  | 'VALIDATION_ERROR'
  | 'PATH_OUTSIDE_PROJECT'
  | 'NOT_FOUND'
  | 'ALREADY_EXISTS'
  | 'CONFLICT'
  | 'INVALID_FRONTMATTER'
  | 'UNAUTHORIZED'
  | 'FORBIDDEN'
  | 'STORAGE_IO_ERROR'
  | 'EXPORT_ERROR'
  | 'SYNC_ERROR'
  | 'INTERNAL_ERROR';

export interface ApiError {
  code: ErrorCode;
  message: string;
  details?: Record<string, unknown>;
  retryable: boolean;
}
```

---

## 2. Tauri v2 IPC Command Catalog (`apps/desktop/src-tauri/src/commands/`)

Every command returns `Result<T, ApiError>`.

### Projects & Explorer
| Command | Input | Output |
| --- | --- | --- |
| `list_projects` | `{}` | `ProjectSummary[]` |
| `create_local_project` | `{ name: string, rootPath: string }` | `ProjectSummary` |
| `open_local_project` | `{ rootPath: string }` | `ProjectSummary` |
| `connect_remote_project` | `{ serverUrl: string, token: string, remoteProjectId: string, localCachePath: string }` | `ProjectSummary` |
| `remove_project_from_registry` | `{ projectId: string }` | `void` *(does NOT delete disk files)* |
| `list_project_tree` | `{ projectId: string }` | `FileNode[]` |
| `create_folder` | `{ projectId: string, path: string }` | `FileNode` |
| `create_document` | `{ projectId: string, path: string, title?: string }` | `DocumentPayload` |
| `create_note` | `{ projectId: string, folder: string, title: string }` | `DocumentPayload` (file name derived from title in snake_case; `_2`, `_3`… on collision) |
| `create_board` | `{ projectId: string, path: string }` | `{ path: string, content: string, sha256: string }` |
| `rename_or_move_entry` | `{ projectId: string, fromPath: string, toPath: string, updateReferences: boolean }` | `{ updatedReferencingFiles: string[] }` |
| `delete_entry` | `{ projectId: string, path: string }` | `void` |

### Documents, Frontmatter & Boards
| Command | Input | Output |
| --- | --- | --- |
| `read_document` | `{ projectId: string, path: string }` | `DocumentPayload` |
| `write_document` | `{ projectId: string, path: string, content: string, expectedSha256?: string }` | `SaveDocumentResult` |
| `patch_document_frontmatter` | `{ rawContent: string, patch: FrontmatterPatch }` | `{ rawContent: string, bodyContent: string, metadata: DocumentMetadata }` |
| `read_board` | `{ projectId: string, path: string }` | `{ path: string, jsonContent: string, sha256: string }` |
| `write_board` | `{ projectId: string, path: string, jsonContent: string, expectedSha256?: string }` | `SaveDocumentResult` |

### Recovery & Version History
| Command | Input | Output |
| --- | --- | --- |
| `write_recovery_journal` | `{ projectId: string, docPath: string, content: string, baseSha256?: string }` | `void` |
| `clear_recovery_journal` | `{ projectId: string, docPath: string }` | `void` |
| `scan_recovery_entries` | `{ projectId: string }` | `RecoveryEntry[]` |
| `resolve_recovery` | `{ projectId: string, entryId: string, resolution: RecoveryResolution }` | `{ resolvedPath: string }` |
| `list_versions` | `{ projectId: string, docPath: string }` | `VersionSnapshot[]` |
| `read_version_content` | `{ projectId: string, docPath: string, snapshotId: string }` | `{ snapshot: VersionSnapshot, content: string }` |
| `create_checkpoint` | `{ projectId: string, docPath: string, label?: string }` | `VersionSnapshot` |
| `restore_version` | `{ projectId: string, docPath: string, snapshotId: string }` | `DocumentPayload` |

### Assets, Links, Search, Export, Sync & Settings
| Command | Input | Output |
| --- | --- | --- |
| `import_asset` | `{ projectId: string, sourceFilePath?: string, fileName: string, bytesBase64?: string, targetDocPath: string }` | `{ assetRelPath: string, markdownRelPath: string, kind: FileKind }` |
| `get_document_links` | `{ projectId: string, docPath: string }` | `{ outgoing: InternalLinkRef[], backlinks: BacklinkEntry[] }` |
| `list_broken_links` | `{ projectId: string }` | `BrokenLinkEntry[]` |
| `list_note_completions` | `{ projectId: string, query: string }` | `Array<{ path: string, title: string, id?: string }>` |
| `search_documents` | `SearchQuery` | `SearchHit[]` |
| `list_metadata_facets` | `{ projectId: string }` | `{ tags: string[], statuses: string[], customKeys: string[] }` |
| `rebuild_project_index` | `{ projectId: string }` | `{ indexedDocs: number, durationMs: number }` |
| `export_artifact` | `ExportRequest` | `ExportResult` |
| `sync_project_now` | `{ projectId: string }` | `SyncRunSummary` |
| `get_sync_status` | `{ projectId: string }` | `SyncStatusPayload` |
| `resolve_sync_conflict` | `{ projectId: string, conflictId: string, strategy: 'keep_local' \| 'keep_remote' \| 'keep_both' \| 'manual', mergedContent?: string }` | `void` |
| `get_app_settings` | `{}` | `AppSettings` |
| `save_app_settings` | `{ settings: AppSettings }` | `AppSettings` |
| `confirm_app_close` | `{}` | `void` |

### Custom Asset Protocol (Tauri)
- `papyrion-asset://localhost/<projectId>/<encodedRelPath>`
- Serves local multimedia assets (`Images/`, `Videos/`, `Audio/`, `Attachments/`) with correct `Content-Type` and HTTP `Range` (`206 Partial Content`) support for smooth video/audio scrubbing. Strictly validates `RelPath` confinement inside the project root!

---

## 3. Papyrion Server HTTP REST API (`apps/server`)

Base URL: `/api/v1`. All endpoints except `/health` and `/auth/login` require `Authorization: Bearer <token>`.

| Method | Endpoint | Purpose |
| --- | --- | --- |
| `GET` | `/api/v1/health` | Health & server version (`200 OK`) |
| `POST` | `/api/v1/auth/register` | Create user (admin/bootstrap mode) |
| `POST` | `/api/v1/auth/login` | Exchange credentials -> Bearer token |
| `POST` | `/api/v1/auth/logout` | Revoke current Bearer token |
| `GET` | `/api/v1/projects` | List accessible projects |
| `POST` | `/api/v1/projects` | Create/register remote project |
| `GET` | `/api/v1/projects/:id/tree` | List project file tree |
| `GET` | `/api/v1/projects/:id/files/*path` | Download file (`ETag: "<sha256>"`, supports `Range`) |
| `PUT` | `/api/v1/projects/:id/files/*path` | Atomic write (`If-Match: "<sha256>"` optional optimistic lock -> `409 Conflict` on mismatch) |
| `POST` | `/api/v1/projects/:id/move` | Rename/move file or folder `{ fromPath, toPath }` |
| `DELETE` | `/api/v1/projects/:id/files/*path` | Delete file or folder |
| `GET` | `/api/v1/projects/:id/sync/manifest` | Current server revision & full file manifest `{ serverRev, files }` |
| `GET` | `/api/v1/projects/:id/sync/changes?sinceRev=N` | Incremental change log since revision `N` |
| `POST` | `/api/v1/projects/:id/sync/batch` | Commit metadata/small-file push batch with conflict check |
| `POST` | `/api/v1/projects/:id/uploads` | Initiate chunked resumable upload `{ path, totalBytes, expectedSha256 }` -> `{ uploadId, chunkSize }` |
| `PUT` | `/api/v1/projects/:id/uploads/:uploadId` | Upload chunk (`Content-Range: bytes start-end/total`) |
| `POST` | `/api/v1/projects/:id/uploads/:uploadId/commit` | Verify SHA-256 & atomically promote to target path |
| `GET` | `/api/v1/projects/:id/search` | Server-side FTS5 + metadata search |

---

## 4. Disposable SQLite Cache Schema (`.papyrion/cache/index.sqlite`)

> **Invariant:** Deleting `.papyrion/cache/index.sqlite` MUST NOT lose any user data. On next project open, `ProjectIndex::open_or_rebuild()` recreates the schema and re-indexes every `.md` file from disk.

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
); -- stores schema_version = '1'

CREATE TABLE IF NOT EXISTS documents (
    path TEXT PRIMARY KEY,              -- normalized relative POSIX path
    doc_id TEXT,                        -- optional frontmatter `id`
    title TEXT NOT NULL,                -- frontmatter `title` or filename stem
    description TEXT,
    status TEXT,
    created_date TEXT,
    updated_date TEXT,
    sha256 TEXT NOT NULL,
    mtime_epoch INTEGER NOT NULL,
    size_bytes INTEGER NOT NULL,
    frontmatter_json TEXT NOT NULL,     -- serialized custom & standard fields for filtering
    body_text TEXT NOT NULL             -- plain markdown body for excerpting
);

CREATE INDEX IF NOT EXISTS idx_documents_doc_id ON documents(doc_id);
CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(status);

CREATE TABLE IF NOT EXISTS document_tags (
    doc_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (doc_path, tag)
);
CREATE INDEX IF NOT EXISTS idx_document_tags_tag ON document_tags(tag);

CREATE TABLE IF NOT EXISTS document_properties (
    doc_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    prop_key TEXT NOT NULL,
    prop_value TEXT NOT NULL            -- stringified scalar for fast filtering
);
CREATE INDEX IF NOT EXISTS idx_doc_props_kv ON document_properties(prop_key, prop_value);

CREATE TABLE IF NOT EXISTS document_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    raw_text TEXT NOT NULL,
    target_path TEXT,                   -- NULL if broken
    target_id TEXT,
    heading TEXT,
    alias TEXT,
    line_number INTEGER NOT NULL,
    is_embed INTEGER NOT NULL DEFAULT 0,
    is_broken INTEGER NOT NULL DEFAULT 0,
    excerpt TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_links_source ON document_links(source_path);
CREATE INDEX IF NOT EXISTS idx_links_target ON document_links(target_path);
CREATE INDEX IF NOT EXISTS idx_links_broken ON document_links(is_broken);

CREATE VIRTUAL TABLE IF NOT EXISTS documents_fts USING fts5(
    path,
    title,
    tags,
    body_text,
    tokenize = 'unicode61 remove_diacritics 2'
);
```
