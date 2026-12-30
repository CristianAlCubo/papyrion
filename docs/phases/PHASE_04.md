# Phase 04 — Desktop Shell, Ink & Copper Design System & File Explorer

## Goal & Traceability
Build the `packages/ui` design system (Ink & Copper semantic tokens for Dark & Light themes, bundled fonts, minimalist UI primitives), bootstrap the Tauri 2 desktop shell (`apps/desktop/src-tauri`) with typed IPC commands and safe window-close flush hooks, and build the React desktop workspace shell with Project Selector and File Explorer CRUD.

- **Requirements:** `REQ-02`, `REQ-03`, `REQ-04`, `REQ-11`
- **Prerequisites:** Phase 03 complete

---

## Exact Files to Create

### `packages/ui` (`@papyrion/ui`)
- `packages/ui/package.json` (deps: `lucide-react`, `@fontsource/ibm-plex-sans`, `@fontsource/source-serif-4`, `@fontsource/ibm-plex-mono`)
- `packages/ui/tsconfig.json`
- `packages/ui/src/index.ts`
- `packages/ui/src/styles/tokens.css` — Exact Dark & Light semantic CSS tokens from `docs/DESIGN_SYSTEM.md §1`
- `packages/ui/src/styles/fonts.css` — Local `@fontsource` imports + font variables
- `packages/ui/src/styles/base.css` — Reset, editorial scrollbar styling, focus rings (`--color-border-focus`)
- `packages/ui/src/components/`:
  - `Button.tsx` (variants: `primary` [Copper], `secondary`, `ghost`, `danger`; sizes: `sm`, `md`)
  - `Input.tsx`, `Select.tsx`, `Badge.tsx`, `Modal.tsx`, `Drawer.tsx`, `Tabs.tsx`, `Toast.tsx`, `EmptyState.tsx`

### `apps/desktop/src-tauri` (`papyrion-desktop`)
- `apps/desktop/src-tauri/Cargo.toml` (deps: `tauri = "2"`, `tauri-plugin-dialog = "2"`, `papyrion-core`, `papyrion-markdown`, `papyrion-storage`, `papyrion-api` [or local `ApiError` until Phase 10, preferably create minimal `crates/api` error envelope now or put `ApiError` in `crates/core` so both Tauri and Server share it cleanly! **Rule:** Put `ApiError` in `crates/core/src/error.rs` or create `crates/api` skeleton in Phase 04 with `ApiError`])
- `apps/desktop/src-tauri/tauri.conf.json` (window title `"Papyrion"`, minimum size `960x640`, default `1360x860`)
- `apps/desktop/src-tauri/capabilities/default.json` (least-privilege permissions: core window + dialog open/save only; NO unrestricted `fs` plugin!)
- `apps/desktop/src-tauri/src/main.rs`
- `apps/desktop/src-tauri/src/lib.rs` — Tauri builder, tracing init, `DesktopState` setup, `WindowEvent::CloseRequested` flush hook emitting `papyrion://flush-before-close`
- `apps/desktop/src-tauri/src/state.rs` — `DesktopState` caching open `LocalStorageBackend` instances per `projectId`, `ProjectRegistry`, `SettingsStore`, `close_confirmed: AtomicBool`
- `apps/desktop/src-tauri/src/commands/`:
  - `mod.rs`
  - `projects.rs` (`list_projects`, `create_local_project`, `open_local_project`, `remove_project_from_registry`, `list_project_tree`, `create_folder`, `create_document`, `create_board`, `rename_or_move_entry`, `delete_entry`)
  - `documents.rs` (`read_document`, `write_document`, `patch_document_frontmatter`, `read_board`, `write_board`)
  - `settings.rs` (`get_app_settings`, `save_app_settings`, `confirm_app_close`)

### `apps/desktop` (`@papyrion/desktop`)
- `apps/desktop/package.json` (deps: `react`, `react-dom`, `zustand`, `lucide-react`, `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `@papyrion/shared`, `@papyrion/ui`; devDeps: `vite`, `@vitejs/plugin-react`, `vitest`, `@testing-library/react`, `jsdom`)
- `apps/desktop/tsconfig.json`
- `apps/desktop/vite.config.ts`
- `apps/desktop/index.html`
- `apps/desktop/src/main.tsx`
- `apps/desktop/src/App.tsx`
- `apps/desktop/src/lib/transport.ts` — Typed `TransportClient` interface + `TauriTransportClient` implementation (enables clean Vitest mocking without a real Tauri WebView!)
- `apps/desktop/src/lib/shortcuts.ts` — Keyboard shortcut registry (`docs/DESIGN_SYSTEM.md §5`)
- `apps/desktop/src/stores/useWorkspaceStore.ts` — Projects list, active project, file tree, expanded folders, selected path
- `apps/desktop/src/stores/usePreferencesStore.ts` — Loads/saves `AppSettings`, applies `data-theme="dark|light"` on `<html>`
- `apps/desktop/src/features/layout/AppShell.tsx`, `TopBar.tsx`, `Sidebar.tsx`, `StatusBar.tsx`
- `apps/desktop/src/features/projects/ProjectSelector.tsx`, `CreateProjectModal.tsx`
- `apps/desktop/src/features/explorer/FileTree.tsx`, `FileTreeItem.tsx`, `EntryActionModals.tsx`

---

## Key Implementation Rules & Edge Cases

1. **Zero Hardcoded Colors**: Grep check `packages/ui` and `apps/desktop/src` — all hex colors MUST live exclusively in `packages/ui/src/styles/tokens.css`.
2. **Safe Window Close Hook**:
   - In `lib.rs`, when `WindowEvent::CloseRequested` fires and `state.close_confirmed` is `false`:
     - Call `api.prevent_close()`.
     - Emit `papyrion://flush-before-close` to the window.
   - Frontend listener calls `await flushActiveDocument()` (Phase 05 wires real flush; Phase 04 wires immediate confirmation stub) -> invokes `confirm_app_close` -> Rust sets `close_confirmed = true` and calls `window.close()`.
3. **File Explorer UX**:
   - Folders sorted before files, then alphabetical case-insensitive.
   - Never display `.papyrion/` internal directory in the tree.
   - Distinguish `.md`, `.excalidraw`, images/videos/audio with clean Lucide line icons (`FileText`, `PenTool`, `Image`, `Film`, `Music`, `Folder`).
   - Deleting a file/folder requires an explicit confirmation modal.
   - Removing a project from the registry MUST display clearly: *"Removes from Papyrion list only — files on disk are not deleted."*

---

## Mandatory Automated Tests

1. `apps/desktop/src-tauri` unit test (`cargo test -p papyrion-desktop`):
   - Verify `DesktopState` project creation -> tree listing -> document creation -> rename -> delete flow via command helper functions on a `TempDir`.
2. Frontend Vitest tests (`apps/desktop/src/`):
   - `useWorkspaceStore.test.ts` — loads projects via mock `TransportClient`, creates folder/note, refreshes tree, handles error states gracefully.
   - `usePreferencesStore.test.ts` — toggles Dark/Light theme and sets `document.documentElement.dataset.theme`.
   - `FileTree.test.tsx` — renders nested folders/files, expands/collapses folders, selects document.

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
- Desktop app compiles cleanly (`pnpm -r build` and `cargo check --workspace`).
- Dark & Light Ink & Copper themes switch cleanly with bundled fonts.
- Projects and nested folders/notes can be created, opened, renamed, moved, and deleted from the File Explorer.
- `docs/PROGRESS.md` Phase 04 tasks marked `[x]`.
