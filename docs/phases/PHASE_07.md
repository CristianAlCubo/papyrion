# Phase 07 — Multimedia Pipeline & Excalidraw Whiteboard Integration

## Goal & Traceability
Implement full local and remote multimedia handling (images, GIFs, video, audio, attachments, safe video provider embeds, custom `papyrion-asset://` protocol with Range streaming) and first-class **Excalidraw** visual whiteboard integration (standalone `.excalidraw` boards + embedded boards inside Markdown notes with fullscreen editing round-trip).

- **Requirements:** `REQ-05`, `REQ-06`, `REQ-14`
- **Prerequisites:** Phase 06 complete

---

## Exact Files to Create / Modify

### Rust (`apps/desktop/src-tauri`)
- Create `apps/desktop/src-tauri/src/commands/assets.rs`:
  - `import_asset` — calls `papyrion_storage::assets::import_asset` (atomic write into `Assets/{Images,Videos,Audio,Attachments}/` -> returns `{ assetRelPath, markdownRelPath, kind }`).
- Update `apps/desktop/src-tauri/src/lib.rs`:
  - Register custom Tauri URI scheme protocol `papyrion-asset`:
    - URL format: `papyrion-asset://localhost/<projectId>/<urlEncodedRelPath>`
    - Validates `RelPath` confinement via `LocalStorageBackend::resolve_safe_path`.
    - Determines MIME type via `mime_guess`.
    - Parses optional HTTP `Range: bytes=start-end` request header and returns `206 Partial Content` with `Content-Range`, `Accept-Ranges: bytes`, `Content-Length` so HTML5 `<video>` and `<audio>` seek smoothly!
    - Rejects any path outside project root with `403 Forbidden`.

### Frontend (`apps/desktop`)
- Add dependency: `@excalidraw/excalidraw` in `apps/desktop/package.json`.
- Update `apps/desktop/src/features/editor/CodeMirrorEditor.tsx`:
  - Handle **Drag-and-Drop** of local files and **Clipboard Paste** of images (`clipboardData.files`).
  - Toolbar button **"Insert Media"** (file picker dialog).
  - Flow (`REQ-14` consistency): first `await transport.importAsset(...)` -> only on success insert portable relative Markdown (`![alt](relative/path)` for images/GIFs/videos/audio, `[filename](relative/path)` for attachments) at cursor position!
- Create `apps/desktop/src/features/reader/MediaRenderer.tsx`:
  - Resolves relative asset paths (e.g. `../Assets/Images/diagram.png`) relative to `activeDoc.path` -> converts to `papyrion-asset://localhost/<projectId>/<encodedRelPath>` (or remote server asset URL when configured).
  - Renders by media kind:
    - Images & GIFs: responsive `<img>` with lightbox zoom on click & graceful broken-image placeholder.
    - Local/remote `.mp4`/`.webm`/`.mov`: `<video controls preload="metadata">`.
    - Local/remote `.mp3`/`.wav`/`.ogg`/`.m4a`/`.flac`: styled `<audio controls>`.
    - Supported external video providers (strict URL parser allowlist):
      - YouTube (`youtube.com/watch?v=...`, `youtu.be/...`) -> privacy-enhanced `https://www.youtube-nocookie.com/embed/<id>` iframe (`sandbox="allow-scripts allow-same-origin allow-presentation"`).
      - Vimeo (`vimeo.com/<id>`) -> `https://player.vimeo.com/video/<id>`.
    - All other external URLs -> standard clickable hyperlink opening in OS default browser (never arbitrary iframes!).
- Create `apps/desktop/src/features/whiteboard/`:
  - `ExcalidrawView.tsx` — Full-featured Excalidraw editor for standalone `.excalidraw` files (native JSON v2 schema).
    - Reads board via `read_board`, preserves all native Excalidraw JSON properties (`elements`, `appState`, `files`, `type`, `version`, `source`, plus any unknown keys!).
    - Debounced autosave (`1000ms`) via `write_board` with optimistic `expectedSha256`, recovery journal support, and explicit `AutosaveStatusBadge`!
    - Syncs Excalidraw theme (`dark` / `light`) with global Papyrion theme cleanly.
  - `EmbeddedBoardCard.tsx` — First-class embedded whiteboard component rendered inside Reading Mode whenever a Markdown document contains `![[Boards/Foo.excalidraw]]` or `![alt](../Boards/Foo.excalidraw)`:
    - Loads `.excalidraw` JSON -> renders crisp live SVG preview using `@excalidraw/excalidraw`'s `exportToSvg`.
    - Header strip shows board name, element count, and **"Edit Board"** button.
    - Clicking **"Edit Board"** opens `ExcalidrawView` in a full-size modal/overlay (or dedicated pane); saving closes/updates the `.excalidraw` file on disk and immediately refreshes the embedded SVG preview without losing any Markdown edits!
    - If referenced `.excalidraw` file does not exist yet, shows a clean **"Board not found — Create Board"** action.

---

## Key Implementation Rules & Edge Cases

1. **Native Excalidraw Format Preservation (`REQ-06`, `ADR-004`)**:
   - Never invent a custom `.pboard` wrapper format.
   - New boards created via `create_board` contain valid native Excalidraw JSON:
     ```json
     {
       "type": "excalidraw",
       "version": 2,
       "source": "https://papyrion.app",
       "elements": [],
       "appState": { "gridSize": null, "viewBackgroundColor": "#FAF7F0" },
       "files": {}
     }
     ```
2. **Relative Path Portability**:
   - Inserting `Assets/Images/chart.png` into `Notes/Sub/Report.md` MUST insert `../../Assets/Images/chart.png` (never `papyrion-asset://...` or `/home/user/...` inside the `.md` file!).
3. **Range Request Correctness**:
   - Parse `Range: bytes=START-END` and `Range: bytes=START-` cleanly; clamp `END` to `file_len - 1`; return `416 Range Not Satisfiable` if `START >= file_len`.

---

## Mandatory Automated Tests

1. `crates/storage/src/assets.rs` tests:
   - Importing PNG/MP4/MP3/PDF routes to `Assets/Images/`, `Assets/Videos/`, `Assets/Audio/`, `Assets/Attachments/` respectively.
   - Filename collision appends `-2`, `-3` without overwriting existing assets (`AC-10`).
   - Computes exact portable relative path from deeply nested notes (`../../Assets/Images/...`).
2. `apps/desktop/src-tauri` unit test for Range header parser & asset path confinement (rejects `../` escape with `403`).
3. Frontend Vitest tests:
   - `MediaRenderer.test.tsx` — parses YouTube/Vimeo URLs into allowlisted embed iframes, falls back unknown URLs to plain `<a>`, resolves relative image/video/audio paths to `papyrion-asset://`.
   - `EmbeddedBoardCard.test.tsx` — renders board preview card, handles missing board cleanly, triggers fullscreen edit callback.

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
- Local/remote images, GIFs, video, audio, attachments, and YouTube/Vimeo embeds work seamlessly in Edit & Read modes.
- Standalone and Markdown-embedded Excalidraw boards edit and persist in native `.excalidraw` format without data loss.
- `docs/PROGRESS.md` Phase 07 tasks marked `[x]`.
