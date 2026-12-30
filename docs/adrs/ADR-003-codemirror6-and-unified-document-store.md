# ADR-003: CodeMirror 6 + Unified Frontend Document Store for Edit / Read / Split Modes

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-05`, `REQ-14`, `REQ-17`, `AC-07`, `AC-08`

## Context

Papyrion requires distinct Editing, Reading, and Split View modes with keyboard-first Markdown editing, syntax highlighting, inline math support, wikilink autocomplete, synchronized scrolling, and zero loss of state when switching modes.

## Decision

1. Use **CodeMirror 6** (`@codemirror/state`, `@codemirror/view`, `@codemirror/lang-markdown`, `@codemirror/autocomplete`, `@codemirror/language-data`) for Editing Mode.
2. Use a unified **remark + rehype + KaTeX + Shiki + rehype-sanitize** pipeline for Reading Mode (with memoized rendering for long documents).
3. Both modes bind to a single **Zustand `useDocumentStore`** holding `rawContent`, `bodyContent`, `metadata`, `saveStatus`, and `editorSelection`. Switching between `edit`, `read`, and `split` toggles layout panes without unmounting or resetting store state.

## Consequences

- **Positive:** Native viewport virtualization handles 100KB+ Markdown files smoothly; exact Markdown fidelity (no WYSIWYG corruption of syntax or LaTeX); instant lossless mode transitions.
- **Trade-off:** Split-view scroll sync uses heading-anchor / scroll-ratio mapping rather than exact line-to-pixel DOM instrumentation (which is cleanly practical and resilient across tall KaTeX/Excalidraw blocks).
