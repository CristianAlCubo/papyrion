# PAPYRION — System Architecture

## 1. Architectural Overview

Papyrion uses a **Rust-core, local-first monorepo architecture** where every critical domain operation (filesystem persistence, YAML round-tripping, Markdown link parsing/rewriting, crash recovery, version snapshots, FTS5 indexing, document/project export, and file-level synchronization) is implemented once in shared Rust crates and exposed through two thin hosts:

1. **Desktop Host (`apps/desktop`)**: Tauri 2 native shell wrapping the React/Vite UI and calling Rust crates directly via typed IPC commands (plus an optional `RemoteStorageBackend` HTTP client when working with remote projects).
2. **Server Host (`apps/server`)**: Lightweight async Axum HTTP server wrapping the same Rust crates to provide centralized remote storage, authentication, and multi-client synchronization.

```text
┌────────────────────────────────────────────────────────────────────────────┐
│                        apps/desktop (React + Vite)                         │
│  ┌──────────────┐  ┌───────────────────┐  ┌─────────────────────────────┐  │
│  │ packages/ui  │  │ Document Store    │  │ Editor (CM6) / Reader /     │  │
│  │ Ink & Copper │  │ Autosave Machine  │  │ Split View / Excalidraw     │  │
│  └──────┬───────┘  └─────────┬─────────┘  └──────────────┬──────────────┘  │
│         └────────────────────┼───────────────────────────┘                 │
│                              ▼                                             │
│                    TransportClient (TS)                                    │
│                 ┌────────────┴────────────┐                                │
│         Tauri IPC invoke()          HTTP fetch() (optional web/remote)     │
└─────────────────┼─────────────────────────┼────────────────────────────────┘
                  ▼                         ▼
┌─────────────────────────────────┐  ┌───────────────────────────────────────┐
│   apps/desktop/src-tauri        │  │   apps/server (Axum HTTP + SQLite)    │
│   Thin IPC Command Handlers     │  │   Auth Middleware + REST Routes       │
│   Asset Protocol + Close Hook   │  │   Multi-client Project Locks          │
└────────────────┬────────────────┘  └──────────────────┬────────────────────┘
                 └──────────────────┬───────────────────┘
                                    ▼
┌────────────────────────────────────────────────────────────────────────────┐
│                        Shared Rust Workspace Crates                        │
│                                                                            │
│  ┌────────────────┐  ┌─────────────────┐  ┌─────────────────────────────┐  │
│  │ papyrion-sync  │  │ papyrion-export │  │       papyrion-api          │  │
│  │ 3-way diff,    │  │ MD, HTML, PDF,  │  │ Shared HTTP/IPC DTOs &      │  │
│  │ chunked xfer   │  │ Project ZIP     │  │ Error Envelopes             │  │
│  └───────┬────────┘  └────────┬────────┘  └──────────────┬──────────────┘  │
│          └────────────────────┼──────────────────────────┘                 │
│                               ▼                                            │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │                        papyrion-storage                              │  │
│  │  StorageBackend Trait | LocalFS | Atomic Writes | Recovery Journals  │  │
│  │  Version History | Disposable SQLite FTS5 Index | Git .gitignore     │  │
│  └─────────────────────────────────┬────────────────────────────────────┘  │
│                                    ▼                                       │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │                       papyrion-markdown                              │  │
│  │  Round-Trip YAML Frontmatter | MD AST | Links/Embeds | Link Rewriter │  │
│  └─────────────────────────────────┬────────────────────────────────────┘  │
│                                    ▼                                       │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │                         papyrion-core                                │  │
│  │  Domain Models | RelPath Security Guard | Typed IDs | Domain Errors  │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
└────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Exact Monorepo Directory Structure

```text
papyrion/
├── Cargo.toml                         # Rust workspace root (resolver = "2")
├── Cargo.lock
├── package.json                       # Root pnpm scripts & devDependencies
├── pnpm-workspace.yaml                # apps/*, packages/*
├── tsconfig.base.json                 # Shared strict TS compiler options
├── .gitignore                         # Repo-level gitignore
├── .editorconfig                      # Unified formatting rules
├── AGENTS.md                          # Agent operating manual
├── README.md
│
├── crates/
│   ├── core/                          # papyrion-core (pure, zero filesystem/network I/O)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── error.rs               # DomainError enum + ErrorCode
│   │       ├── path.rs                # RelPath validated POSIX relative path type
│   │       ├── project.rs             # ProjectConfig, ProjectSummary, ProjectMode
│   │       ├── document.rs            # Document, DocumentMetadata, FrontmatterMap, FileNode
│   │       ├── recovery.rs            # RecoveryEntry, RecoveryStatus, VersionSnapshot, SnapshotKind
│   │       ├── links.rs               # LinkTarget, InternalReference, BacklinkEntry, BrokenLink
│   │       ├── search.rs              # SearchQuery, SearchFilter, SearchHit
│   │       ├── export.rs              # ExportFormat, PdfLayoutOptions, ExportRequest, ExportResult
│   │       ├── sync.rs                # FileManifestEntry, SyncManifest, SyncDiff, SyncConflict
│   │       ├── settings.rs            # AppSettings, ReadingPreferences, ThemeMode
│   │       └── git.rs                 # Default .gitignore template generator
│   │
│   ├── markdown/                      # papyrion-markdown
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── frontmatter.rs         # Lossless/round-trip YAML frontmatter parser & serializer
│   │       ├── parser.rs              # pulldown-cmark + wikilink/embed/math/asset extractor
│   │       ├── links.rs               # Link extraction, resolution, and rename/move rewriter
│   │       └── html.rs                # Server/export-side Markdown->HTML renderer (for exports)
│   │
│   ├── storage/                       # papyrion-storage
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── backend.rs             # Async StorageBackend trait
│   │       ├── atomic.rs              # Atomic write (temp -> fsync -> rename) + SHA-256
│   │       ├── local.rs               # LocalStorageBackend (FS + path confinement)
│   │       ├── recovery.rs            # Crash recovery journal store (.papyrion/recovery/)
│   │       ├── versions.rs            # Local version history (.papyrion/versions/)
│   │       ├── index.rs               # Disposable SQLite FTS5 + metadata + link index
│   │       ├── assets.rs              # Asset import, MIME validation, portable relative paths
│   │       ├── registry.rs            # App-level registry of known local & remote projects
│   │       └── settings_store.rs      # Persistent AppSettings & ReadingPreferences store
│   │
│   ├── export/                        # papyrion-export
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── markdown_export.rs     # Portable Markdown + asset bundler
│   │       ├── html_export.rs         # Self-contained & asset-linked HTML generator
│   │       ├── pdf_export.rs          # PdfEngine trait + Chromium headless driver + @page CSS
│   │       ├── excalidraw_svg.rs      # Excalidraw JSON -> clean SVG snapshot fallback for exports
│   │       └── zip_export.rs          # Complete portable project ZIP archiver
│   │
│   ├── sync/                          # papyrion-sync
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── manifest.rs            # Project filesystem scanner -> SyncManifest
│   │       ├── diff.rs                # 3-way diff & 9-case conflict matrix
│   │       ├── state.rs               # Local .papyrion/sync/state.json persistence
│   │       ├── client.rs              # HTTP sync client (pull/push/chunked upload + retry)
│   │       └── conflict.rs            # Non-destructive conflict resolution strategies
│   │
│   └── api/                           # papyrion-api
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── error.rs               # ApiError HTTP/IPC envelope
│           ├── auth.rs                # Login, Token, User DTOs
│           ├── project.rs             # Project & File CRUD DTOs
│           └── sync.rs                # Manifest, Push/Pull, Chunked Upload DTOs
│
├── apps/
│   ├── server/                        # papyrion-server (Axum)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── config.rs              # Env/TOML server configuration
│   │       ├── state.rs               # AppState (SQLite pool, root data dir, per-project locks)
│   │       ├── db.rs                  # Server SQLite migrations (users, tokens, projects, revisions)
│   │       ├── auth.rs                # Argon2id + Bearer token middleware
│   │       └── routes/
│   │           ├── mod.rs
│   │           ├── health.rs
│   │           ├── auth.rs
│   │           ├── projects.rs
│   │           ├── files.rs
│   │           ├── assets.rs
│   │           └── sync.rs
│   │
│   └── desktop/                       # @papyrion/desktop
│       ├── package.json
│       ├── tsconfig.json
│       ├── vite.config.ts
│       ├── index.html
│       ├── src/
│       │   ├── main.tsx
│       │   ├── App.tsx
│       │   ├── lib/
│       │   │   ├── transport.ts       # Typed Tauri IPC / HTTP client abstraction
│       │   │   ├── shortcuts.ts       # Global keyboard shortcut manager
│       │   │   └── markdownRender.ts  # Frontend Reader pipeline (remark/rehype + KaTeX + Shiki)
│       │   ├── stores/
│       │   │   ├── useWorkspaceStore.ts
│       │   │   ├── useDocumentStore.ts    # Single source of truth for Edit/Read/Split + Autosave
│       │   │   ├── useSearchStore.ts
│       │   │   ├── usePreferencesStore.ts # Global theme + independent ReadingPreferences
│       │   │   └── useSyncStore.ts
│       │   └── features/
│       │       ├── layout/            # AppShell, Sidebar, TopBar, InspectorDrawer
│       │       ├── projects/          # ProjectSelector, CreateProjectModal, RemoteConnectModal
│       │       ├── explorer/          # FileTree, ContextMenu, Rename/Move dialogs
│       │       ├── editor/            # CodeMirrorEditor, FormattingToolbar, WikilinkAutocomplete
│       │       ├── reader/            # MarkdownReader, MediaPlayer, VideoEmbed, SplitPane
│       │       ├── properties/        # FrontmatterEditor, TagInput, CustomPropertyRow
│       │       ├── recovery/          # RecoveryModal, DiffViewer
│       │       ├── versions/          # VersionHistoryDrawer, VersionPreviewModal
│       │       ├── whiteboard/        # ExcalidrawView, EmbeddedBoardCard
│       │       ├── references/        # BacklinksPanel, BrokenLinksList
│       │       ├── search/            # QuickSearchModal, MetadataFilterBar
│       │       ├── export/            # ExportModal (MD/HTML/PDF/ZIP)
│       │       ├── sync/              # SyncStatusBar, ConflictResolutionModal
│       │       └── settings/          # SettingsModal, ReadingPreferencesPanel
│       └── src-tauri/
│           ├── Cargo.toml
│           ├── tauri.conf.json
│           ├── capabilities/default.json
│           └── src/
│               ├── main.rs
│               ├── lib.rs             # Tauri builder, state setup, asset protocol, close hook
│               ├── state.rs           # DesktopState (active backends, settings, sync manager)
│               └── commands/
│                   ├── mod.rs
│                   ├── projects.rs
│                   ├── documents.rs
│                   ├── recovery.rs
│                   ├── versions.rs
│                   ├── assets.rs
│                   ├── search.rs
│                   ├── export.rs
│                   ├── sync.rs
│                   └── settings.rs
│
├── packages/
│   ├── shared/                        # @papyrion/shared
│   │   ├── package.json
│   │   ├── tsconfig.json
│   │   └── src/
│   │       ├── index.ts
│   │       ├── contracts.ts           # Exact TS mirrors of Rust DTOs
│   │       ├── paths.ts               # POSIX relative path helpers
│   │       └── autosave.ts            # Pure autosave state machine transitions
│   └── ui/                            # @papyrion/ui
│       ├── package.json
│       ├── tsconfig.json
│       └── src/
│           ├── index.ts
│           ├── styles/
│           │   ├── tokens.css         # Semantic Ink & Copper tokens (Dark + Light)
│           │   ├── fonts.css          # Bundled IBM Plex Sans/Mono, Source Serif 4, KaTeX
│           │   ├── reader.css         # Editorial reading typography driven by ReadingPreferences
│           │   └── base.css
│           └── components/            # Button, Input, Select, Modal, Drawer, Badge, Tabs, Toast
│
└── docs/                              # Architecture, specs, ADRs, phase runbooks
```

---

## 3. Core Architectural Mechanisms

### 3.1 Unified Storage Abstraction (`StorageBackend`)

Both local projects and remote-connected projects expose the same Rust trait (`papyrion_storage::StorageBackend`):
- `list_tree()` — returns hierarchical `FileNode` tree (excluding `.papyrion/` internal artifacts).
- `read_document(path)` — returns raw Markdown content, parsed `DocumentMetadata`, file SHA-256, and mtime.
- `write_document(path, content, expected_sha256)` — performs optimistic-concurrency atomic write and updates index.
- `read_binary(path)` / `write_binary(path, bytes)` — for `.excalidraw` and multimedia assets.
- `create_folder(path)`, `rename_or_move(from, to)`, `delete_entry(path)`.
- `search(query)` — queries the project's FTS5 + metadata index.
- `get_backlinks(path)` / `list_broken_links()`.

For **Remote Projects**, the desktop client operates in **Local-Cache + Sync mode**:
- A remote project is mirrored into a local working directory managed by `LocalStorageBackend`.
- All editing, autosave, crash recovery, search, and Excalidraw editing work **100% offline** against the local working directory.
- `papyrion-sync` synchronizes file-level changes against `apps/server` when online (on demand, on save debounce, and on periodic interval).
- This guarantees offline resilience (`REQ-09`, `REQ-14`) without duplicating any editor or storage logic!

### 3.2 Single-Source-of-Truth Document State (Frontend)

To guarantee `AC-07` and `AC-08` (Edit, Read, and Split modes always show identical content and switching modes never loses pending changes):

1. `useDocumentStore` holds the active document record in memory:
   ```ts
   interface ActiveDocumentState {
     projectId: string;
     path: string;                 // normalized relative POSIX path
     rawContent: string;           // full Markdown including YAML frontmatter
     savedContent: string;         // last confirmed persisted content
     savedSha256: string;          // SHA-256 of last confirmed save
     metadata: DocumentMetadata;   // parsed from rawContent (updated via Rust round-trip)
     bodyContent: string;          // Markdown body below frontmatter
     saveStatus: 'saved' | 'unsaved' | 'saving' | 'error';
     lastError: string | null;
     viewMode: 'edit' | 'read' | 'split';
     editorSelection: { anchor: number; head: number; scrollTop: number };
     dirtySince: number | null;
   }
   ```
2. **CodeMirror 6** reads/updates `rawContent` (or `bodyContent` synced seamlessly with frontmatter edits).
3. **Reading Mode** renders directly from `bodyContent` in `useDocumentStore` (debounced 80ms in Split View for 60fps typing on long documents, immediate on switching to Reading Mode).
4. **Property Panel** edits call Rust `update_document_frontmatter(rawContent, patch)` which returns the new round-tripped `rawContent` and marks the document dirty — immediately reflected in both Editor and Reader.
5. Switching `viewMode` between `edit`, `read`, and `split` ONLY changes CSS layout/visibility; `useDocumentStore` is NEVER reset and pending autosave timers keep running!

### 3.3 Security Model

1. **Path Traversal & Symlink Escape Defense (`crates/core/src/path.rs` + `crates/storage/src/local.rs`)**:
   - All project-relative paths are parsed into `RelPath` which rejects: leading `/`, Windows drive prefixes (`C:`), `..` segments, `.` segments, backslashes normalized to `/`, null bytes, and `.papyrion/` internal paths (unless accessed by internal subsystem APIs).
   - Before every filesystem read/write, `LocalStorageBackend::resolve_safe_path()` verifies the canonicalized existing ancestor resides inside the canonicalized `project_root`. Symlinks pointing outside `project_root` are rejected with `DomainError::PathOutsideProject`.
2. **HTML / Markdown XSS Sanitization**:
   - Reading Mode uses `rehype-sanitize` with an explicit schema allowing standard Markdown elements, KaTeX math markup, Shiki syntax spans, local `papyrion-asset://` media, and allowlisted video embed iframes (`https://www.youtube-nocookie.com/embed/...`, `https://player.vimeo.com/video/...`).
   - Raw `<script>`, `<iframe>` from unknown hosts, inline `on*` event attributes, and `javascript:`/`vbscript:` URIs are stripped.
3. **Server Authentication (`apps/server`)**:
   - Passwords hashed with **Argon2id** (`argon2` crate, random per-user salt).
   - API/session tokens are 256-bit cryptographically random opaque tokens; only their SHA-256 hash is stored in SQLite (`auth_tokens` table) with expiration timestamps.
   - Constant-time comparison on token/secret checks; strict request body size limits on non-upload endpoints.
4. **Tauri 2 Capability Least Privilege**:
   - Frontend does NOT receive unrestricted `@tauri-apps/plugin-fs` arbitrary filesystem access. All file I/O flows exclusively through validated Rust Tauri commands in `src-tauri/src/commands/`.

### 3.4 Performance Strategy (Large Projects & Long Documents)

- **Large Projects (1,000–10,000 notes)**:
  - File tree uses flat/lazy-expanded virtualized rendering when directories exceed 200 entries.
  - SQLite FTS5 (`unicode61` tokenizer) serves incremental search in <15ms.
  - Incremental re-indexing compares `(mtime, size)` first and only hashes/reparses modified files.
  - File indexing runs on a background Tokio blocking task so UI never freezes.
- **Long Documents (100KB+ Markdown)**:
  - CodeMirror 6 renders only visible viewport lines natively.
  - In Split View, Reading Mode preview updates are debounced (100ms) and KaTeX/Shiki heavy blocks are memoized by content hash.
  - Autosave writes run asynchronously off the UI thread; recovery journals throttle to at most once every 2 seconds while typing.

### 3.5 Observability & Error Handling

- All Rust binaries initialize `tracing-subscriber` with structured logs (`RUST_LOG=papyrion=info`).
- Desktop writes rotating diagnostic logs into the OS app-data directory (and never into tracked project folders).
- Every IPC command and HTTP route returns a structured `ApiError { code, message, details, retryable }` so the UI can distinguish retryable network/save failures from validation errors and present actionable feedback.
