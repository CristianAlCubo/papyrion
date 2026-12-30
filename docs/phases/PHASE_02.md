# Phase 02 — Markdown & Round-Trip YAML Engine (`crates/markdown`)

## Goal & Traceability
Implement `crates/markdown` (`papyrion-markdown`) providing lossless/order-preserving YAML Frontmatter parsing and patching, Markdown AST link/embed/math/asset extraction, link resolution, cross-file rename/move link rewriting, and HTML body rendering for exports.

- **Requirements:** `REQ-05`, `REQ-07`, `REQ-15`, `AC-04`
- **Prerequisites:** Phase 01 complete

---

## Exact Files to Create

- `crates/markdown/Cargo.toml`
  - Internal deps: `papyrion-core`
  - External deps: `pulldown-cmark` (features: tables, tasklists, strikethrough, math), `serde_yml` (or `yaml-rust2`), `indexmap`, `regex`, `once_cell` (or `std::sync::LazyLock`), `uuid`
- `crates/markdown/src/lib.rs`
- `crates/markdown/src/frontmatter.rs` — Split, parse, extract `DocumentMetadata`, and lossless `patch_frontmatter`
- `crates/markdown/src/parser.rs` — Extract wikilinks (`[[...]]`), embeds (`![[...]]`), standard Markdown links/images (`[...](...)`, `![...](...)`), inline/block LaTeX math, headings, and plain searchable body text
- `crates/markdown/src/links.rs` — Resolve links against a project file/ID catalog; rewrite links cleanly when a file is renamed or moved
- `crates/markdown/src/html.rs` — Markdown -> HTML renderer (preserving math blocks as explicit `<span class="papyrion-math-inline">` / `<div class="papyrion-math-block">` hooks for Phase 09 export)
- `crates/markdown/tests/frontmatter_roundtrip.rs`
- `crates/markdown/tests/links_and_rewriter.rs`

---

## Key Implementation Rules & Edge Cases

### 1. Frontmatter Splitting & Round-Trip Patching (`frontmatter.rs`)
- Follow `docs/STORAGE_AND_RECOVERY.md §6` and `ADR-002` verbatim.
- `split_frontmatter(raw: &str) -> FrontmatterSplit { yaml_block: Option<&str>, body: &str, line_ending: &str }`:
  - Handle optional UTF-8 BOM (`\u{feff}`).
  - Only treat `---` at byte offset 0 followed by `\n` or `\r\n` as frontmatter opening (never confuse a horizontal rule `---` mid-document with frontmatter!).
  - Closing delimiter must be on its own line (`---` or `...`).
- `parse_document_metadata(raw: &str) -> (DocumentMetadata, String /* body */)`:
  - Standard keys mapped to typed fields: `id`, `title`, `description`, `created`, `updated`, `tags`, `status`.
  - Every other key pushed into `metadata.custom_fields: Vec<(String, FrontmatterValue)>` in **exact original order**.
  - If YAML fails to parse, DO NOT error out of reading the document: return `DocumentMetadata { parse_error: Some(err.to_string()), ..Default::default() }` and keep full raw body so the user can fix syntax in Editing Mode!
- `patch_frontmatter(raw: &str, patch: &FrontmatterPatch) -> Result<String, DomainError>`:
  - If existing YAML has a syntax error, return `Err(DomainError::InvalidFrontmatter(...))` — NEVER silently overwrite malformed frontmatter.
  - Apply `patch.set` in-place (preserving key position for existing keys; appending new keys at the end) and `patch.remove`.
  - Leave all unmentioned keys untouched with their original nested YAML structures and types.
  - Reattach `body` **byte-for-byte unchanged**.

### 2. Link & Embed Extraction (`parser.rs`)
- **Ignore code spans and fenced code blocks!** A wikilink `[[NotALink]]` inside `` `[[NotALink]]` `` or inside ```` ```md ... ``` ```` MUST NOT be extracted or rewritten!
- Support all internal reference formats:
  - `[[Note Name]]`
  - `[[Folder/Note Name]]`
  - `[[Folder/Note Name|Custom Alias]]`
  - `[[Folder/Note Name#Heading|Custom Alias]]`
  - `[[id:0194b8c0-...|Custom Alias]]`
  - `![[Boards/SystemDesign.excalidraw]]` (`is_embed = true`)
  - Standard relative links `[Text](./Other.md)` and images/embeds `![Alt](../Assets/Images/fig1.png)` / `![Board](../Boards/SystemDesign.excalidraw)`.
- Track 1-based `line` number and a short context `excerpt` (trimmed surrounding line, max 160 chars) for Backlinks display.

### 3. Link Resolution & Rename/Move Rewriting (`links.rs`)
- Resolution order for `[[Target]]`:
  1. If `Target` starts with `id:`, match against `doc_id -> RelPath` map.
  2. Exact normalized relative path (with or without `.md` extension).
  3. Relative to source document's parent folder.
  4. Unique filename stem match across the project (case-insensitive fallback if unambiguous).
  5. Otherwise mark `is_broken = true`.
- `rewrite_links_on_move(source_doc_path, source_raw_md, old_target_path, new_target_path, target_doc_id)`:
  - Rewrites both `[[wikilinks]]` (preserving `|Alias` and `#Heading`) and relative `[text](path.md)` links (computing new relative path from `source_doc_path`).
  - Does NOT rewrite `[[id:<uuid>]]` links (they already stay valid!).
  - Does NOT touch links inside fenced code blocks or inline code spans.
  - Returns `(new_raw_md, changed: bool)`.

---

## Mandatory Automated Tests

1. **`frontmatter_roundtrip.rs`**:
   - Preserves unknown nested maps, arrays, booleans, integers, floats, dates, and exact key ordering when editing `title`, `status`, and `tags` (`AC-04`).
   - Preserves body byte-for-byte (including trailing newlines, CRLF, LaTeX, horizontal rules `---`).
   - Adds frontmatter cleanly to a note that had none.
   - Handles malformed YAML gracefully on read (`parse_error.is_some()`) and rejects destructive patch with `DomainError::InvalidFrontmatter`.
   - Reads `tags` whether stored as YAML sequence or single comma-separated string.
2. **`links_and_rewriter.rs`**:
   - Extracts wikilinks, aliased wikilinks, heading anchors, ID links, Excalidraw embeds, standard relative links, and local multimedia assets while skipping code blocks and inline code.
   - Resolves valid links and flags missing targets as `is_broken = true`.
   - Renaming/moving `Notes/Old.md` -> `Research/New.md` rewrites references in sibling and nested files accurately while keeping aliases, anchors, and code blocks untouched.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Definition of Done
- `crates/markdown` added to root `Cargo.toml` workspace members.
- All golden round-trip and link-rewriting tests pass with zero warnings.
- `docs/PROGRESS.md` Phase 02 tasks marked `[x]`.
