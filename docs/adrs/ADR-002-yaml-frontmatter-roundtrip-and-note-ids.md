# ADR-002: Round-Trip YAML Frontmatter Preservation & Optional Stable Note IDs

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-07`, `REQ-15`, `AC-04`

## Context

Users may store arbitrary custom YAML frontmatter properties (nested objects, lists, external tool fields) in Markdown files. Simultaneously, Papyrion needs a GUI property editor and note references that survive renames and moves.

## Decision

1. Frontmatter parsing and patching runs exclusively in `crates/markdown` using an **order-preserving YAML mapping** (`serde_yml` / ordered `IndexMap` representation), never round-tripping through unordered JSON maps.
2. GUI edits submit a `FrontmatterPatch { set, remove }` containing ONLY changed keys; all unmentioned keys and the raw Markdown body below `---` are preserved verbatim.
3. Malformed YAML frontmatter is surfaced as a non-fatal `parseError` banner so the user can repair it in Editing Mode; the GUI refuses destructive overwrites while malformed.
4. Notes may carry an optional `id` (UUIDv7) in YAML frontmatter for stable ID references (`[[id:<uuid>|Alias]]`), while standard path/name links (`[[Folder/Note]]`, `[Note](./Note.md)`) are automatically rewritten across the project during rename/move operations.

## Consequences

- **Positive:** 100% lossless metadata preservation; full portability with Obsidian/Hugo/Jekyll/Pandoc; zero external DB required for metadata.
- **Trade-off:** YAML inline comments inside edited frontmatter blocks may not survive re-serialization if using `serde_yml`, though key order, types, and unknown structures are 100% preserved. (If comment preservation is later desired, the parser internals can swap to a CST YAML library without changing `FrontmatterPatch` contracts.)
