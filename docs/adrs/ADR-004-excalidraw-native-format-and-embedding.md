# ADR-004: Native Excalidraw Format & First-Class Markdown Embedding

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-06`, `REQ-16`

## Context

Papyrion integrates Excalidraw for standalone whiteboards and boards embedded inside Markdown notes while preserving portability outside Papyrion.

## Decision

1. Store every board as a standard, unmodified `.excalidraw` JSON file (native Excalidraw v2 schema) inside the project (default directory: `Boards/`).
2. Support embedding boards in Markdown via both wiki-embed syntax `![[Boards/SystemDesign.excalidraw]]` and standard relative Markdown image syntax `![System Design](../Boards/SystemDesign.excalidraw)`.
3. In Reading Mode, embedded boards render an interactive visual preview card (using Excalidraw's `exportToSvg` in the frontend) with a one-click **"Edit Board"** action that opens the full Excalidraw editor and persists via atomic `write_board` + recovery journal.
4. For Rust-side HTML/PDF exports (where the React runtime is absent), `crates/export/src/excalidraw_svg.rs` renders a clean static SVG representation directly from the native `.excalidraw` JSON.

## Consequences

- **Positive:** Boards open directly in excalidraw.com or any standard Excalidraw tool; edits never drop unknown Excalidraw JSON properties; exports display diagrams cleanly offline.
- **Trade-off:** Rust-side static SVG renderer covers core Excalidraw primitives (rectangle, ellipse, diamond, line, arrow, freedraw, text) rather than rough.js hand-drawn wobble, which is crisp and reliable for print/PDF.
