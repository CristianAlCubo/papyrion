# Phase 09 — Document Export & Portability Engine (`crates/export` + Desktop UI)

## Goal & Traceability
Implement the complete portable export subsystem in `crates/export` (`papyrion-export`) supporting **Markdown** (with bundled local assets), **HTML** (self-contained or asset-linked with KaTeX math, Syntect syntax highlighting, and Excalidraw SVG snapshots), **PDF** (trait-based `PdfEngine` with `ChromiumPdfEngine`, `@page` paper sizes/margins, and WebView print fallback), and **Complete Project ZIP** archives — plus the Desktop Export Modal UI.

- **Requirements:** `REQ-16`
- **Acceptance Criteria Covered:** `AC-05`, `AC-06`, `AC-09`, `AC-10`
- **Prerequisites:** Phase 03 complete (backend); Phase 08 complete (for full Desktop UI wiring)

---

## Exact Files to Create / Modify

### `crates/export` (`papyrion-export`)
- `crates/export/Cargo.toml`
  - Internal deps: `papyrion-core`, `papyrion-markdown`, `papyrion-storage`
  - External deps: `tokio`, `async-trait`, `zip`, `syntect`, `ammonia`, `base64`, `mime_guess`, `serde_json`, `walkdir`, `tracing`, `chrono`
- `crates/export/assets/katex/` — Offline-bundled `katex.min.css`, `katex.min.js`, `auto-render.min.js` (or minimal math bootstrap) + KaTeX WOFF2 font data URIs / CSS so exported HTML & PDF render LaTeX 100% offline with zero external CDN requests!
- `crates/export/src/lib.rs` — `export_artifact(store, request)` dispatcher
- `crates/export/src/markdown_export.rs` — Single-file & asset-bundled Markdown export + optional wikilink -> standard relative Markdown link conversion (`docs/EXPORT_SPEC.md §2`)
- `crates/export/src/excalidraw_svg.rs` — Pure-Rust static SVG renderer for native `.excalidraw` JSON (supports `rectangle`, `ellipse`, `diamond`, `line`, `arrow`, `freedraw`, `text`, preserving stroke/background colors and viewBox bounds)
- `crates/export/src/html_export.rs` — Editorial Light Paper HTML5 generator with metadata header, optional TOC, Syntect code highlighting, offline KaTeX math, `excalidraw_svg` inline boards, base64 data-URI (self-contained) or `./assets/` (asset-linked) media, and `ammonia` HTML sanitization (`docs/EXPORT_SPEC.md §3`)
- `crates/export/src/pdf_export.rs` — `PdfEngine` trait, `@page` CSS Paged Media injection (`A4`, `A5`, `Letter`, `Legal`, portrait/landscape, mm margins, `break-inside: avoid`), `ChromiumPdfEngine` auto-detection & headless `--print-to-pdf`, `%PDF-` header verification, atomic rename, and non-fatal `fallbackPrintHtmlPath` when Chromium is unavailable (`docs/EXPORT_SPEC.md §4`)
- `crates/export/src/zip_export.rs` — Streaming portable Project ZIP archiver preserving exact folders, `.md`, `.excalidraw`, `Assets/**`, `.papyrion/config.json`, `.gitignore`, while excluding `.papyrion/cache/`, `.papyrion/recovery/`, `.papyrion/sync/`, `.papyrion/logs/`, `*.papyrion.tmp` (`docs/EXPORT_SPEC.md §5`)
- Tests:
  - `crates/export/tests/export_portability.rs`

### Desktop Integration (`apps/desktop`)
- Create `apps/desktop/src-tauri/src/commands/export.rs` (`export_artifact`) and register in `src-tauri/src/lib.rs`.
- Create `apps/desktop/src/features/export/ExportModal.tsx` (triggered via TopBar button or `Cmd/Ctrl+Shift+E`):
  - Format selector tabs: `PDF`, `HTML`, `Markdown`, `Project ZIP`.
  - Dynamic option controls per format:
    - PDF: Paper size (`A4`, `A5`, `Letter`, `Legal`), Orientation (`Portrait`, `Landscape`), Margins (Top/Right/Bottom/Left in mm), Header/Footer toggle.
    - HTML: `Self-contained single file` vs `Asset-linked folder`, Include Table of Contents toggle.
    - Markdown: `Bundle local assets`, `Convert [[wikilinks]] to standard Markdown links`.
    - Project ZIP: `Include Version History`, `Include .git folder`.
  - Native OS Save File / Directory picker via `@tauri-apps/plugin-dialog`.
  - **Mandatory Flush**: Flushes active document via `useDocumentStore.flushActiveDocument()` BEFORE invoking `export_artifact`!
  - Displays success toast with output path & warnings; if `fallbackPrintHtmlPath` is returned for PDF, opens a print-ready WebView window and invokes `window.print()`.

---

## Key Implementation Rules & Edge Cases

1. **Zero External Network Dependencies in Exports (`AC-09`)**:
   - Exported HTML MUST NOT rely on `https://cdn.jsdelivr.net/...` for KaTeX or fonts; bundle fallback editorial serif/sans/mono font stacks and offline KaTeX inside the output!
2. **Atomic Output (`AC-10`)**:
   - Write exported HTML, Markdown, PDF, and ZIP to a temporary file first and rename into `outputPath` only upon complete success so an existing file at `outputPath` is never corrupted on failure.
3. **Relative Path Normalization inside ZIP**:
   - Always use forward slashes `/` in ZIP entry paths even when exporting on Windows!
4. **Static Media Cards in PDF**:
   - Video and audio references render as clean bordered editorial reference cards in PDF (`[Video] demo.mp4 — ./Assets/Videos/demo.mp4`) rather than blank black boxes.

---

## Mandatory Automated Tests (`crates/export/tests/export_portability.rs`)

1. **Markdown Export Test**: Export a note referencing an image, a video, an Excalidraw board, and a `[[wikilink]]` with `bundleAssets = true` and `convertWikilinks = true`; verify exported `.md` has rewritten `./assets/...` paths and every referenced asset exists in the output bundle (`AC-05`, `AC-09`).
2. **HTML Export Test (Self-Contained & Asset-Linked)**:
   - Verify valid HTML5 containing headings, GFM table, Syntect-highlighted code block, KaTeX math hooks/bundle, inlined SVG for embedded `.excalidraw`, base64 data-URI for image (in self-contained mode), and zero `<script>alert` XSS payloads.
   - Verify zero external `cdn.` links (`AC-05`, `AC-09`).
3. **PDF Export Test**:
   - Test with a `MockPdfEngine` verifying `@page` CSS contains exact configured paper size (`Letter`, `landscape`) and mm margins (`25mm 15mm 25mm 15mm`), plus valid print HTML structure.
   - Conditional live `ChromiumPdfEngine` test: if system Chromium/Chrome/Edge is detected on the test machine, run real PDF generation and assert output starts with `%PDF-` and is > 1 KB (`AC-05`).
4. **Project ZIP Export Test**:
   - Build a realistic project containing nested folders, `.md` with YAML frontmatter & relative links, `Boards/Design.excalidraw`, `Assets/Images/a.png`, `.papyrion/config.json`, plus `.papyrion/cache/index.sqlite` and `.papyrion/recovery/test.journal.json`.
   - Export to ZIP -> extract to a brand-new `TempDir` -> assert:
     - All user `.md`, `.excalidraw`, `Assets/Images/a.png`, `.papyrion/config.json` match original SHA-256 byte-for-byte (`AC-06`).
     - `.papyrion/cache/` and `.papyrion/recovery/` are ABSENT from the ZIP.
     - All relative links inside extracted `.md` resolve to real files in the extracted tree without any Papyrion server (`AC-09`).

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
- `crates/export` added to workspace and wired into Tauri desktop Export Modal.
- Markdown, HTML, PDF, and Project ZIP exports pass all portability tests.
- `docs/PROGRESS.md` Phase 09 tasks marked `[x]`.
