# Phase 06 — Recovery UI, Version History UI & YAML Properties Editor

## Goal & Traceability
Expose Papyrion's crash recovery system, local version history, and lossless YAML Frontmatter editor in the desktop UI, plus metadata-based document filtering.

- **Requirements:** `REQ-14`, `REQ-15`
- **Acceptance Criteria Covered:** `AC-02`, `AC-03`, `AC-04`
- **Prerequisites:** Phase 05 complete

---

## Exact Files to Create / Modify

### Rust (`apps/desktop/src-tauri`)
- Create `apps/desktop/src-tauri/src/commands/versions.rs`:
  - `list_versions`, `read_version_content`, `create_checkpoint`, `restore_version`
- Update `apps/desktop/src-tauri/src/commands/search.rs` (or create it now for metadata facets):
  - `list_metadata_facets` (returns distinct `tags`, `statuses`, `customKeys` from `ProjectIndex`)
  - `search_documents` (already usable for metadata filtering in explorer!)
- Register all new commands in `src-tauri/src/lib.rs` and mirror methods in `apps/desktop/src/lib/transport.ts`.

### Frontend (`apps/desktop/src/features/`)
- **Inspector Drawer (`features/layout/InspectorDrawer.tsx`)**:
  - Collapsible right panel with 3 clean tabs: `Properties`, `References` *(wired in Phase 08)*, `History`.
- **Recovery UI (`features/recovery/`)**:
  - `RecoveryModal.tsx` — Automatically opens when `scan_recovery_entries(projectId)` returns non-empty results on project open (and remains accessible via StatusBar alert badge if dismissed).
  - `DiffViewer.tsx` — Clean line-by-line side-by-side / unified diff view (using `diff` npm package) comparing **Disk Version** vs **Recovered Version** (or **Current** vs **Historical Snapshot**).
  - Displays `reason` badge (`Unsaved Session` vs `Interrupted Write`), timestamps, and 3 explicit non-destructive action buttons:
    1. `Restore Recovered Version` *(Copper primary — notes current disk file is archived in Version History first)*
    2. `Keep Disk Version` *(archives recovered copy in Version History)*
    3. `Save Recovered as Copy` *(writes `<stem>.recovered-<timestamp>.md`)*
- **Version History UI (`features/versions/`)**:
  - `VersionHistoryDrawer.tsx` — Lists snapshots for the active document with explicit visual distinction via badges:
    - `Checkpoint` (Copper badge + user label)
    - `Auto Snapshot` (Ash/neutral badge)
    - `Pre-Restore Backup` (Slate Blue badge)
    - `Recovery Archive` (Sage badge)
  - Top action bar: **"Save Checkpoint"** button (and `Cmd/Ctrl+Shift+S` shortcut) prompting for an optional short label.
  - Clicking any snapshot opens `VersionPreviewModal.tsx` showing full content / diff vs current document + **"Restore This Version"** button (clearly stating: *"Your current document will be saved as a Pre-Restore backup before restoring"*).
- **YAML Properties Panel (`features/properties/`)**:
  - `PropertiesPanel.tsx` — Graphical editor for YAML Frontmatter:
    - `title` (text input)
    - `description` (textarea)
    - `status` (combobox/select with presets `draft`, `in-progress`, `review`, `published`, `archived` + ability to type any custom status)
    - `tags` (`TagInput.tsx` — chip list with add on Enter/comma, remove button, autocomplete from project facets)
    - `created` & `updated` dates (displayed cleanly with date picker/editable ISO date)
    - **Custom Properties (`CustomPropertyRow.tsx`)**: renders every `metadata.customFields` entry (`string`, `number`, `boolean`, `array`, or read-only/JSON-editable nested object) + **"+ Add Property"** form (`key`, `type`, `value`).
    - If `metadata.parseError` is present: shows non-destructive warning banner *"YAML frontmatter has a syntax error — fix it in Editing Mode before using the Properties panel"* and disables GUI patching so corrupted YAML is never overwritten!
- **Explorer Metadata Filter Bar (`features/explorer/MetadataFilterBar.tsx`)**:
  - Collapsible compact filter strip in sidebar allowing filtering visible documents by `tag`, `status`, or `customProperty` (calls `search_documents` with empty text + `SearchFilter`).

---

## Key Implementation Rules & Edge Cases

1. **Lossless Frontmatter Flow (`AC-04`)**:
   - Editing any field in `PropertiesPanel` builds a minimal `FrontmatterPatch` containing ONLY the changed key(s) and invokes `useDocumentStore.applyFrontmatterPatch(patch)` -> Rust `patch_document_frontmatter` -> updates `rawContent`, `bodyContent`, `metadata` -> triggers standard autosave state machine!
   - Unknown YAML keys MUST NEVER appear in `patch.remove` unless the user explicitly clicks the delete icon on that specific custom property row.
2. **Non-Destructive Version Restore (`AC-03`)**:
   - Before calling `restore_version`, flush any unsaved changes in `useDocumentStore` (or snapshot them first) so even unsaved buffer edits are never lost when restoring an older snapshot!
   - After `restore_version` returns the restored `DocumentPayload`, refresh `useDocumentStore` and reload `list_versions` so the newly created `Pre-Restore Backup` appears immediately at the top of the History list.
3. **Recovery Alert Visibility (`AC-02`)**:
   - If the user closes `RecoveryModal` without resolving entries, the StatusBar MUST show a persistent Copper badge (`N Recoverable File(s)`) that reopens the modal on click — never silently dismiss or delete journals!

---

## Mandatory Automated Tests

1. `apps/desktop/src/features/properties/PropertiesPanel.test.tsx`:
   - Renders standard fields + unknown custom fields (`author`, `custom_score`); editing `title` and adding a tag dispatches a `FrontmatterPatch` that does NOT touch or remove unknown fields (`AC-04`).
   - Displays error banner and disables editing when `metadata.parseError` is set.
2. `apps/desktop/src/features/recovery/RecoveryModal.test.tsx`:
   - Displays diff between disk and recovered content; triggers `resolve_recovery` for all 3 resolutions (`AC-02`).
3. `apps/desktop/src/features/versions/VersionHistoryDrawer.test.tsx`:
   - Visually distinguishes `checkpoint` vs `auto_interval` vs `pre_restore` vs `recovery`; invokes `create_checkpoint` and `restore_version` and refreshes document store (`AC-03`).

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
- Crash recovery UI, Version History drawer, and YAML Properties editor are fully functional and wired to Rust.
- Unknown YAML properties survive all GUI property edits untouched.
- Documents can be filtered by tags, status, and custom metadata properties.
- `docs/PROGRESS.md` Phase 06 tasks marked `[x]`.
