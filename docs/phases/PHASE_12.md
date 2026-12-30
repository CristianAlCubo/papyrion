# Phase 12 — Git Compatibility, Security Hardening & MVP Acceptance Verification

## Goal & Traceability
Harden Git compatibility (`REQ-10`), run dedicated security boundary tests (`REQ-12`), verify performance on large projects and long documents (`REQ-11`), and build a dedicated **MVP Acceptance Test Suite** that proves every single one of the **10 MVP Acceptance Criteria (`AC-01` through `AC-10`)** passes automatically.

- **Requirements:** `REQ-10`, `REQ-11`, `REQ-12`, `REQ-18`
- **Acceptance Criteria Covered:** `AC-01` through `AC-10` (ALL)
- **Prerequisites:** Phases 01–11 complete

---

## Exact Files to Create

1. `crates/storage/tests/git_compatibility.rs` — Real `git` CLI integration tests (`git init`, `git status --porcelain`, `git add .`, `git commit`).
2. `crates/storage/tests/security_hardening.rs` — Path traversal fuzz matrix, symlink escape attempts, null byte/drive-letter injections, malformed UTF-8/JSON recovery resilience.
3. `crates/storage/tests/mvp_acceptance.rs` — Dedicated acceptance suite mapping 1-to-1 to `AC-01`..`AC-10` (backend/core verification) + performance smoke test (1,000 notes indexed & searched < 100ms; 150 KB note parsed & round-tripped < 50ms).
4. `apps/desktop/src/tests/mvp_acceptance_ui.test.tsx` — Frontend Vitest acceptance suite proving UI-level `AC-01`, `AC-02`, `AC-03`, `AC-04`, `AC-07`, `AC-08`, `AC-10` flows end-to-end against mocked/local transport.
5. `docs/VERIFICATION_REPORT.md` — Generated concise report listing every `AC-01`..`AC-10`, the exact automated test covering it, and pass status.

---

## Exact Test Scenarios Required

### 1. Git Compatibility Suite (`git_compatibility.rs`, `REQ-10`)
- Create a Papyrion project in a `TempDir`.
- Run `git init`, create notes, import an image into `Assets/Images/`, create an Excalidraw board in `Boards/`, trigger autosave, write a recovery journal, create a version snapshot, build SQLite `index.sqlite`, and write `.papyrion/sync/state.json`.
- Run `git status --porcelain`:
  - **Assert TRACKED / UNTRACKED-CANDIDATE**: `.gitignore`, `.papyrion/config.json`, `Notes/*.md`, `Boards/*.excalidraw`, `Assets/Images/*`.
  - **Assert IGNORED (NOT in `git status`)**: `.papyrion/cache/`, `.papyrion/recovery/`, `.papyrion/versions/`, `.papyrion/sync/`, `.papyrion/logs/`, `*.papyrion.tmp`.
- Commit with `git add -A && git commit -m "initial"`, clone repo into a second `TempDir` with `git clone`, open cloned folder in `LocalStorageBackend`:
  - **Assert**: Papyrion opens the cloned repo cleanly, rebuilds `index.sqlite` automatically, and finds all notes, metadata, backlinks, boards, and assets!

### 2. Security Hardening Suite (`security_hardening.rs`, `REQ-12`)
- Path traversal battery: `../outside.md`, `Notes/../../outside.md`, `/etc/passwd`, `C:\Windows\System32`, `Notes\..\outside.md`, `a/b/\0c.md`, `.papyrion/cache/index.sqlite` (public write rejected).
- Symlink escape: create symlink inside project pointing to a sibling `TempDir` outside project -> assert read, write, delete, rename, and asset import ALL fail with `PathOutsideProject`!
- XSS payload sanitization check across both `crates/export` (`ammonia`) and frontend `markdownRender.ts` (`rehype-sanitize`).
- Audit frontend codebase: verify zero hardcoded `#RRGGBB` colors outside `packages/ui/src/styles/tokens.css` (except intentional default Excalidraw canvas JSON constant if any).

### 3. Complete MVP Acceptance Matrix (`AC-01`..`AC-10`)

| Test Name | Criterion Verified |
| --- | --- |
| `ac01_edit_autosave_close_reopen` | Edit note -> debounced autosave -> close/reopen backend -> exact content & metadata persisted |
| `ac02_crash_recovery_after_unexpected_termination` | Unsaved edit written to journal + simulated process drop without save -> reopen -> recovery detected & restored cleanly |
| `ac03_version_history_inspect_and_non_destructive_restore` | Checkpoint + auto snapshots -> inspect older snapshot -> restore -> verify older content active AND prior current content preserved as `PreRestore` snapshot |
| `ac04_yaml_metadata_edit_preserves_unknown_properties` | Edit `title`/`tags`/`status` via `FrontmatterPatch` -> verify unknown nested YAML maps/lists/scalars & key order preserved verbatim |
| `ac05_export_document_markdown_html_pdf` | Export rich document (YAML, KaTeX, code block, table, image, Excalidraw) to Markdown bundle, HTML, and PDF |
| `ac06_export_project_zip_preserves_structure_and_assets` | Export full project to ZIP -> extract -> byte-identical files, folders, boards, assets, config, relative links |
| `ac07_reading_and_editing_modes_display_same_content` | UI test verifying editor buffer and rendered reader DOM reflect identical live content & math |
| `ac08_mode_switching_preserves_pending_changes` | UI test switching `edit -> read -> split -> edit` while dirty -> zero lost keystrokes, autosave completes |
| `ac09_exported_documents_usable_without_papyrion_server` | Verify exported HTML/MD/ZIP have zero `papyrion-asset://`, zero localhost API URLs, zero broken relative paths |
| `ac10_failed_operations_never_silently_overwrite_data` | Optimistic lock conflict, simulated write failure, and sync conflict all preserve original user data intact |

### 4. Performance Smoke Benchmarks (`REQ-11`)
- Generate 1,000 Markdown files with YAML metadata & inter-note links in a `TempDir`.
- Assert full index build completes within reasonable budget (< 5s on debug / < 1s on release) and FTS5 search query returns ranked results in < 100ms.
- Parse and round-trip a 150 KB Markdown document in < 100ms.

---

## Final Workspace Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -r typecheck
pnpm -r test
pnpm -r build
```

## Definition of Done
- Every single test in Git compatibility, security hardening, performance smoke, and `AC-01`..`AC-10` passes cleanly.
- `docs/VERIFICATION_REPORT.md` written and accurate.
- All 12 phases checked `[x]` in `docs/PROGRESS.md`.
- **Papyrion MVP is COMPLETE and ready for release!**
