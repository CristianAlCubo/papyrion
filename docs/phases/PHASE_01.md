# Phase 01 — Monorepo Bootstrap, Tooling & Shared Core

## Goal & Traceability
Establish the compilable, strictly typed Rust + pnpm TypeScript monorepo foundation and implement `crates/core` (zero-I/O domain models, path-traversal guard, errors, default Git template) and `packages/shared` (mirrored TypeScript types, POSIX path helpers, pure autosave state machine).

- **Requirements:** `REQ-03`, `REQ-10`, `REQ-12`, `REQ-13`
- **Prerequisites:** None (starting phase)

---

## Exact Files to Create

### Root Workspace Files
1. `Cargo.toml` — Rust workspace root (`resolver = "2"`, `edition = "2021"`, shared workspace dependencies: `serde`, `serde_json`, `thiserror`, `chrono`, `uuid`, `sha2`, `hex`, `tracing`, `tokio`, `async-trait`, `tempfile`, `indexmap`).
2. `package.json` — Root pnpm scripts (`dev`, `build`, `test`, `typecheck`, `lint`).
3. `pnpm-workspace.yaml` — `packages: ["apps/*", "packages/*"]`.
4. `tsconfig.base.json` — Strict TypeScript compiler options (`strict: true`, `noUncheckedIndexedAccess: true`, `exactOptionalPropertyTypes: false`, `moduleResolution: "bundler"`, `target: "ES2022"`).
5. `.gitignore` — Excludes `target/`, `node_modules/`, `dist/`, `.vite/`, `*.log`, `.DS_Store`, `.env`.
6. `.editorconfig` — UTF-8, LF line endings, 2-space indent for TS/JSON/CSS, 4-space indent for Rust.

### `crates/core` (`papyrion-core`)
- `crates/core/Cargo.toml` (dependencies ONLY: `serde`, `serde_json`, `thiserror`, `chrono`, `uuid`, `indexmap` — **NO filesystem, NO tokio, NO network crates!**)
- `crates/core/src/lib.rs`
- `crates/core/src/error.rs` — `DomainError` + `ErrorCode` enum matching `docs/CONTRACTS.md §1.7`
- `crates/core/src/path.rs` — `RelPath` newtype with strict normalization & validation
- `crates/core/src/project.rs` — `ProjectMode`, `ProjectSummary`, `ProjectConfig`, `VersionHistoryConfig`
- `crates/core/src/document.rs` — `FileKind`, `FileNode`, `FrontmatterValue`, `DocumentMetadata`, `DocumentPayload`, `FrontmatterPatch`, `SaveDocumentResult`
- `crates/core/src/recovery.rs` — `RecoveryReason`, `RecoveryEntry`, `RecoveryResolution`, `SnapshotKind`, `VersionSnapshot`
- `crates/core/src/links.rs` — `InternalLinkRef`, `BacklinkEntry`, `BrokenLinkEntry`
- `crates/core/src/search.rs` — `SearchFilter`, `SearchQuery`, `SearchHit`, `SearchMatchField`
- `crates/core/src/export.rs` — `ExportFormat`, `PaperSize`, `PageOrientation`, `PdfLayoutOptions`, `HtmlExportOptions`, `MarkdownExportOptions`, `ProjectZipOptions`, `ExportRequest`, `ExportResult`
- `crates/core/src/sync.rs` — `FileManifestEntry`, `SyncManifest`, `SyncAction`, `SyncConflictKind`, `SyncConflict`, `SyncRunSummary`, `SyncStatusPayload`
- `crates/core/src/settings.rs` — `ThemeMode`, `ReadingFontFamily`, `CodeBlockTheme`, `ReadingPreferences`, `AppSettings` (with `Default` impl matching `docs/CONTRACTS.md §1.6`)
- `crates/core/src/git.rs` — `DEFAULT_PROJECT_GITIGNORE: &str` matching `docs/STORAGE_AND_RECOVERY.md §1`

### `packages/shared` (`@papyrion/shared`)
- `packages/shared/package.json` (includes `vitest` and `typescript`)
- `packages/shared/tsconfig.json`
- `packages/shared/src/index.ts`
- `packages/shared/src/contracts.ts` — Exact TypeScript mirrors of `docs/CONTRACTS.md §1`
- `packages/shared/src/paths.ts` — `normalizeRelPath`, `dirname`, `basename`, `stem`, `computeRelativeMarkdownLink`
- `packages/shared/src/autosave.ts` — Pure reducer/state machine for `saved | unsaved | saving | error` transitions (`docs/STORAGE_AND_RECOVERY.md §3`)

---

## Key Implementation Rules & Edge Cases

1. **`RelPath::parse(raw: &str)` MUST reject**:
   - Empty string or whitespace-only string (provide separate `RelPath::root()` if representing project root, or allow empty only in an explicit `FolderPath` type).
   - Leading `/` or `\`.
   - Windows drive prefixes like `C:\foo` or `c:/foo`.
   - Any segment equal to `..` or `.`.
   - Null bytes (`\0`) or control characters.
   - Trailing slashes (strip or reject consistently; canonical form has no trailing `/`).
   - Normalize `\` to `/` and collapse duplicate `/` BEFORE segment validation so `a\\..\\b` is rejected!
2. **`RelPath::is_internal_papyrion(&self) -> bool`**:
   - Returns `true` if the first segment is `.papyrion` (so public file APIs can reject user writes into `.papyrion/` while internal storage helpers can explicitly allow `.papyrion/config.json`).
3. **JSON Casing Parity**:
   - Every Rust struct and enum serialized to JSON MUST have `#[serde(rename_all = "camelCase")]` (and enum variants `#[serde(rename_all = "snake_case")]` ONLY where `docs/CONTRACTS.md` explicitly specifies snake_case like `auto_interval`, `pre_restore`, `project_zip`, `restore_recovered`, `keep_disk`, `save_as_copy`). Double-check every single enum against `docs/CONTRACTS.md`!
4. **Autosave State Machine (`packages/shared/src/autosave.ts`)**:
   - Must cleanly handle the race condition where the user edits the document *while* a `saving` IPC request is still in flight:
     - `EDIT` while `saving` sets `dirtyDuringSave = true`.
     - `SAVE_SUCCEEDED` when `dirtyDuringSave == true` transitions to `unsaved` (NOT `saved`) and signals `shouldReschedule = true`!
     - `SAVE_FAILED` transitions to `error`, preserves `lastError`, never clears dirty flag.

---

## Mandatory Automated Tests

1. `crates/core/src/path.rs` (`#[cfg(test)]`):
   - Accepts `"Notes/Arch.md"`, `"README.md"`, `"Assets/Images/a b.png"`, normalizes `"Notes\\Arch.md"` -> `"Notes/Arch.md"`.
   - Rejects `"/etc/passwd"`, `"../secret.md"`, `"Notes/../../secret.md"`, `"C:/Windows/win.ini"`, `"foo\0bar.md"`, `"./a.md"`, `""`.
   - Correctly detects `.papyrion/cache/index.sqlite` as internal.
2. `crates/core/tests/serde_contracts.rs`:
   - Round-trip JSON serialization tests verifying exact camelCase keys and enum string values for `ProjectConfig`, `DocumentMetadata`, `VersionSnapshot`, `ExportRequest`, `AppSettings`, `ApiError`.
3. `packages/shared/src/autosave.test.ts`:
   - Tests all transitions: `saved -> unsaved -> saving -> saved`, edit-during-save race (`saving -> EDIT -> SAVE_SUCCEEDED -> unsaved`), save failure (`saving -> SAVE_FAILED -> error -> RETRY -> saving -> saved`).
4. `packages/shared/src/paths.test.ts`:
   - Tests `computeRelativeMarkdownLink("Notes/Sub/A.md", "Assets/Images/pic.png")` -> `"../../Assets/Images/pic.png"`.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm install
pnpm -r typecheck
pnpm -r test
```

## Definition of Done
- All files above exist and follow `AGENTS.md`.
- Every test in `crates/core` and `packages/shared` passes.
- `docs/PROGRESS.md` Phase 01 tasks marked `[x]`.
