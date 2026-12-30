# Phase 08 — Note References, Autocomplete, Backlinks & Project-Wide Search

## Goal & Traceability
Wire full note interconnectivity (`[[wikilinks]]` autocomplete in CodeMirror 6, direct navigation in Edit & Read modes, Backlinks & Broken Links inspector panel, automatic reference rewriting on rename/move) and fast incremental project-wide & multi-project search (`Cmd/Ctrl+K` / `Cmd/Ctrl+Shift+F`).

- **Requirements:** `REQ-07`, `REQ-08`, `REQ-15`
- **Prerequisites:** Phase 07 complete

---

## Exact Files to Create / Modify

### Rust (`apps/desktop/src-tauri`)
- Create/complete `apps/desktop/src-tauri/src/commands/links.rs`:
  - `get_document_links(projectId, docPath)` -> `{ outgoing: InternalLinkRef[], backlinks: BacklinkEntry[] }`
  - `list_broken_links(projectId)` -> `BrokenLinkEntry[]`
  - `list_note_completions(projectId, query)` -> `Array<{ path, title, id? }>`
- Complete `apps/desktop/src-tauri/src/commands/search.rs`:
  - `search_documents(query: SearchQuery)` -> supports single active project OR multi-project (`projectIds: ['*']` or specific list) via `DesktopState`.
  - `rebuild_project_index(projectId)` -> manually triggers full disk re-index (also available in Settings/Diagnostics).
- Register commands in `src-tauri/src/lib.rs` and expose on `TransportClient`.

### Frontend (`apps/desktop/src/`)
- Create `apps/desktop/src/features/editor/wikilinkCompletion.ts`:
  - CodeMirror 6 `CompletionSource` triggered when typing `[[` (or `![[` for boards/embeds).
  - Queries `transport.listNoteCompletions(projectId, typedQuery)` (debounced/cached in workspace store for instant <10ms typing feel).
  - Displays note title + relative path detail; inserts `[[NormalizedPath]]` (or `[[NormalizedPath|Title]]` if stem differs from title) and closes brackets cleanly.
  - Supports `Cmd/Ctrl+Click` on any `[[link]]` inside Editing Mode to jump straight to that note (flushing autosave first!).
- Update `apps/desktop/src/features/reader/MarkdownReader.tsx`:
  - Intercept clicks on `.papyrion-wikilink` and internal relative `.md` links -> navigate via `useDocumentStore.openDocument(projectId, resolvedPath)` (auto-flushes active note first!).
  - Visually style broken links distinctly (dashed Copper/Danger underline + tooltip `"Broken reference — click to create note"`).
- Create `apps/desktop/src/features/references/`:
  - `ReferencesPanel.tsx` (wired into Inspector Drawer `References` tab):
    - **Backlinks** section: lists every incoming note (`sourceTitle`, `sourcePath`, line number, highlighted context excerpt); clicking jumps directly to that note.
    - **Outgoing Links** section: lists resolved links + marks broken links inline.
    - **Project Broken Links** collapsible section: lists broken references across the project with one-click **"Create Missing Note"** action.
- Update `apps/desktop/src/features/explorer/EntryActionModals.tsx`:
  - On Rename / Move of a `.md` or `.excalidraw` file, default checkbox **"Update internal references across project"** to `checked = true`.
  - After rename/move completes, show toast: `"Moved note and updated references in N file(s)"`, and refresh active document & backlinks if affected!
- Create `apps/desktop/src/stores/useSearchStore.ts` & `apps/desktop/src/features/search/`:
  - `QuickSearchModal.tsx` (`Cmd/Ctrl+K` & `Cmd/Ctrl+Shift+F`):
    - Fast incremental search input (120ms debounce) querying titles, filenames, Markdown content, and YAML metadata.
    - Scope toggle: **Current Project** vs **All Projects**.
    - Filter pills: `Tag`, `Status`, `Custom Property` (populated from `list_metadata_facets`).
    - Keyboard navigation (`ArrowUp` / `ArrowDown` / `Enter` / `Escape`).
    - Result rows show title, project badge (in multi-project mode), path, status/tag badges, `matchedIn` indicators, and highlighted excerpt snippet.
    - Selecting a result switches project if needed, flushes active document, and opens target note immediately.

---

## Key Implementation Rules & Edge Cases

1. **Rename/Move Consistency**:
   - If the currently open document is modified by a cross-file link rewrite (because *another* note it links to was renamed), reload its content cleanly (after flushing any pending edits first!) so in-memory buffer and disk never diverge.
2. **Broken Link Detection**:
   - When a document is deleted, re-evaluate `document_links` in `ProjectIndex` so links pointing to the deleted path immediately flip `is_broken = 1`.
   - When a missing note is created, re-evaluate broken links so previously broken links immediately resolve to `is_broken = 0`!
3. **No Overengineered Graph View**:
   - Per `REQ-07`, keep interconnectivity focused, fast, and editorial (autocomplete, direct navigation, backlinks, broken links, rename safety) — do NOT add a heavy force-directed graph canvas.

---

## Mandatory Automated Tests

1. `crates/storage/tests/index_and_search.rs` (expand):
   - Delete referenced note -> verify `list_broken_links` immediately reports the broken reference.
   - Recreate note -> verify broken link clears and `get_backlinks` restores it.
   - Multi-project search across 2 `LocalStorageBackend` instances returns merged ranked hits from both projects.
2. Frontend Vitest tests:
   - `ReferencesPanel.test.tsx` — renders backlinks with excerpts, navigates on click, renders broken link with "Create Missing Note" action.
   - `QuickSearchModal.test.tsx` — debounced incremental search, keyboard navigation (`ArrowDown` + `Enter`), scope switching (`Current Project` vs `All Projects`), metadata tag/status filtering.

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
- `[[` wikilink autocomplete, navigation, backlinks, broken link detection, and rename-safe reference updates work end-to-end.
- Project-wide and multi-project incremental search works across titles, filenames, content, and YAML metadata.
- `docs/PROGRESS.md` Phase 08 tasks marked `[x]`.
