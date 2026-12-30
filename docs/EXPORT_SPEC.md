# PAPYRION — Document Export & Portability Specification

Implements `REQ-16` and Acceptance Criteria `AC-05`, `AC-06`, `AC-09`.

**Portability Guarantee:** Every exported Markdown bundle, HTML file, PDF document, and Project ZIP archive MUST open and render cleanly on any machine with **no Papyrion server or application installed**.

---

## 1. Crate Responsibility (`crates/export`)

`crates/export` exposes a single entry point:

```rust
pub async fn export_artifact(
    store: &LocalStorageBackend,
    request: ExportRequest,
) -> Result<ExportResult, DomainError>
```

All export writes to `request.output_path` MUST use atomic write or temp-file -> rename so a failed export never leaves a truncated file (`AC-10`).

---

## 2. Markdown Export (`crates/export/src/markdown_export.rs`)

### Modes
1. **Single-file export (`bundleAssets = false`)**:
   - Writes the original Markdown content preserving YAML frontmatter, LaTeX (`$..$` / `$$..$$`), GFM tables, checklists, code blocks, and links.
   - If `convertWikilinks = true`, converts `[[Folder/Note|Alias]]` -> `[Alias](./relative/path/Note.md)` and `![[Boards/Diagram.excalidraw]]` -> `![Diagram](./relative/path/Diagram.excalidraw)`.
2. **Complete document bundle (`bundleAssets = true`, default)**:
   - Creates an output directory (or `.zip` if `outputPath` ends with `.zip`) containing:
     - `<doc_name>.md`
     - `assets/<original_filename>` (deduplicated with numeric suffix on collision)
   - Extracts all local asset references (images, GIFs, video, audio, attachments, embedded `.excalidraw` boards).
   - Copies every referenced local asset into `assets/` and rewrites Markdown links to `./assets/<filename>`.
   - Missing local assets produce a warning in `ExportResult.warnings` without crashing the export.

---

## 3. HTML Export (`crates/export/src/html_export.rs`)

Generates clean, standards-compliant HTML5 (`<!DOCTYPE html>`) using the **Modern Editorial Technology** stylesheet (Light Paper theme by default for universal readability and printing).

### Pipeline
1. Parse Markdown + YAML frontmatter via `papyrion-markdown`.
2. Render Markdown AST to HTML5 preserving:
   - Document title & metadata header block (title, description, date, tags, status — optional/clean editorial header).
   - Headings (`h1`–`h6` with stable slug IDs + optional Table of Contents when `includeToc = true`).
   - GFM tables, checklists, blockquotes, horizontal rules, nested lists, inline code.
   - Syntax-highlighted code blocks using `syntect` (Rust-native, zero JS runtime needed, crisp editorial palette).
   - **LaTeX math (`$..$` and `$$..$$`)**:
     - Primary: Render via `katex` (or embed bundled KaTeX CSS + auto-render script / pre-rendered KaTeX HTML via `katex-rs` or frontend-supplied pre-rendered math cache).
     - **Recommended deterministic approach for implementer agents**: Embed a minimal offline-bundled KaTeX CSS + `katex.min.js` (stored as static assets inside `crates/export/assets/katex/` via `include_str!` / `include_bytes!`) OR render LaTeX to MathML/HTML via Rust `pulldown-latex` (pure Rust LaTeX -> native HTML5 `<math>` MathML, zero JS required, supported in all modern browsers and Chromium PDF!).
     - **Decision (see `ADR-005`)**: Render math blocks with **KaTeX bundled offline inside the HTML** (for pixel-identical KaTeX rendering in browsers and Chromium PDF) AND provide clean `<noscript>` / MathML fallback!
   - **Multimedia**:
     - Local images & GIFs:
       - If `selfContained = true`: inline as `data:<mime>;base64,...`.
       - If `selfContained = false`: copy into `<output_dir>/assets/` and emit relative `src="./assets/..."`.
     - Local audio/video:
       - In `asset-linked` mode: copy into `assets/` and render native `<video controls>` / `<audio controls>`.
       - In `selfContained` mode: inline small media (<= 5 MB) as data URI, or emit clear styled media card with relative link + warning if larger than threshold.
     - Embedded `.excalidraw` boards:
       - Generate an inline `<svg>` snapshot via `crates/export/src/excalidraw_svg.rs` (renders rectangles, ellipses, diamonds, lines, arrows, freedraw paths, and text elements from native Excalidraw JSON) so whiteboards appear visually in standalone HTML and PDF exports without needing React!
   - Sanitize any raw HTML blocks using `ammonia` before finalizing output.

---

## 4. PDF Export (`crates/export/src/pdf_export.rs`)

### Architecture (`ADR-005`)

PDF export reuses the **exact same print-grade HTML + KaTeX + Syntect + Excalidraw SVG pipeline**, augmented with CSS Paged Media (`@page`) rules:

```css
@page {
  size: <paperSize> <orientation>;
  margin: <top>mm <right>mm <bottom>mm <left>mm;
}
pre, blockquote, table, .math-block, figure {
  break-inside: avoid;
}
h1, h2, h3 {
  break-after: avoid;
}
```

Multimedia elements that cannot animate/play in static PDF (videos, audio, external YouTube/Vimeo embeds) are rendered as clean **Editorial Media Reference Cards** showing the media type icon, title/filename, and clickable URL/relative path.

### `PdfEngine` Trait

```rust
#[async_trait]
pub trait PdfEngine: Send + Sync {
    async fn render_html_to_pdf(
        &self,
        html_file_path: &Path,
        output_pdf_path: &Path,
        options: &PdfLayoutOptions,
    ) -> Result<(), DomainError>;
}
```

### Default Implementation: `ChromiumPdfEngine`
1. Resolves executable path in order:
   - `AppSettings.chromiumPath` (user override)
   - `PAPYRION_CHROMIUM_PATH` environment variable
   - Auto-detected OS binaries (`chromium`, `chromium-browser`, `google-chrome`, `msedge`, macOS `/Applications/Google Chrome.app/...`, Windows Edge/Chrome paths).
2. Writes self-contained print HTML to a temp file inside `std::env::temp_dir()`.
3. Runs headless Chromium with `--headless=new --disable-gpu --no-pdf-header-footer` (or header/footer enabled when `includeHeaderFooter = true`) `--print-to-pdf=<tmp_pdf_path> file://<tmp_html_path>`, waiting until KaTeX render completes (`--virtual-time-budget=5000`).
4. Verifies generated PDF starts with `%PDF-` and is non-empty, then atomically renames `<tmp_pdf_path>` -> `output_pdf_path`.
5. **Graceful Fallback**: If no Chromium binary is installed on the user's machine:
   - Does NOT crash or fail silently.
   - Writes the ready-to-print HTML file and returns `ExportResult { warnings: ["Headless PDF browser not found..."], fallbackPrintHtmlPath: Some(...) }` so the desktop UI opens the native WebView print dialog (`window.print()`) seamlessly!

---

## 5. Complete Project ZIP Export (`crates/export/src/zip_export.rs`, `AC-06`)

Uses the pure-Rust `zip` crate (`Deflate` compression) to stream the entire project into a portable `.zip` archive:

### Included Paths
- `.papyrion/config.json`
- `.gitignore` (if present)
- All folders, `.md` files, `.excalidraw` boards, `Assets/**`, and user files preserving exact relative directory hierarchy and forward-slash ZIP entry names.

### Excluded Paths (by default)
- `.papyrion/cache/**`
- `.papyrion/recovery/**`
- `.papyrion/sync/**`
- `.papyrion/logs/**`
- `*.papyrion.tmp`, `*.papyrion.partial`
- `.papyrion/versions/**` *(unless `includeVersionHistory = true`)*
- `.git/**` *(unless `includeGitFolder = true`)*

### Automated Verification Requirements
- Extract generated ZIP into a fresh `TempDir`.
- Verify every `.md`, `.excalidraw`, asset, and `.papyrion/config.json` exists with byte-identical SHA-256.
- Verify no `.papyrion/cache/` or `.papyrion/recovery/` leaked into the ZIP.
- Verify relative links inside `.md` resolve to valid files inside the extracted directory without Papyrion running (`AC-09`).
