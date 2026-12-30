# PAPYRION — Canonical Product & Technical Specification

This document consolidates the complete MVP specification (Sections 1–18) with stable traceability identifiers (`REQ-*` and `AC-*`) referenced throughout the architecture and phase runbooks.

> **Supreme Requirement:** Papyrion must preserve user data in portable, standard formats. The application must enhance the experience of managing documents without taking ownership of the documents themselves.

---

## REQ-01 — Project Overview

Build **Papyrion**, a modern, cross-platform, desktop-first personal documentation and multimedia workspace combining Markdown, LaTeX (KaTeX), multimedia embedding, and Excalidraw visual whiteboards.

- **Core model:** A project is a collection of folders, Markdown documents (`.md`), Excalidraw boards (`.excalidraw`), multimedia assets, and optional configuration stored locally on disk or synchronized with a remote Papyrion server.
- **Portability:** All documents remain human-readable, standard, and independent of Papyrion.

## REQ-02 — Visual Identity & Design System

Visual direction: **Modern Editorial Technology** — combining paper/editorial craft with restrained modern software design. Avoid generic SaaS gradients, purple AI palettes, oversized rounded cards, and decorative clutter.

### Palette — Ink & Copper
- Ink: `#17191A`
- Surface: `#1C2021`
- Surface Elevated: `#222628`
- Surface Hover: `#2B3032`
- Papyrus: `#E9E1D2`
- Copper: `#B96D4B` *(primary brand accent — selective use)*
- Slate Blue: `#718994` *(secondary contextual accent)*
- Sage: `#77816B` *(secondary contextual accent)*
- Ash: `#A6A49E`
- Border: `#343A3C`

### Themes & Tokens
- Complete **Dark theme** (graphite/charcoal + warm ivory typography) and **Light theme** (warm off-white/paper surfaces, avoiding pure `#FFFFFF`).
- All colors defined via semantic design tokens (zero hardcoded colors in components).

### Typography
- **IBM Plex Sans**: Application UI, navigation, buttons, labels.
- **Source Serif 4**: Document reading and editorial content.
- **IBM Plex Mono**: Code blocks, technical content, metadata.
- **KaTeX / Computer Modern**: Mathematical expressions.
- Application UI typography and document reading typography are independently configurable.

## REQ-03 — Technical Architecture & Monorepo

- **Monorepo** separating desktop app, backend server, shared Rust crates, shared frontend packages, docs, and tooling.
- **Core & Backend**: Rust (async HTTP API via Axum, SQLite for metadata/search cache & server state).
- **Desktop**: Tauri 2 + React + TypeScript + Vite.
- Rust owns core filesystem operations, parsing, persistence, synchronization, export, and server logic. React owns presentation, interaction, and editing UX. Do not duplicate business logic.

## REQ-04 — Project & Storage System

Support multiple independent projects containing:
- Root directory, nested folders, `.md` documents, multimedia assets (`Assets/Images`, `Assets/Videos`, `Assets/Audio`, `Assets/Attachments`), Excalidraw boards (`Boards/*.excalidraw`), and `.papyrion/config.json`.

Two operating modes behind a unified storage abstraction:
1. **Local storage**: direct filesystem access.
2. **Remote storage**: connected to a local or remote Papyrion server.

## REQ-05 — Markdown Document Engine, LaTeX & Multimedia

- **Markdown**: headings, nested lists, tables, blockquotes, checklists, inline formatting, syntax-highlighted code blocks, inline code, horizontal rules, links, images, multimedia embeds, math.
- **LaTeX via KaTeX**: inline `$E = mc^2$` and block `$$\int_{-\infty}^{\infty} e^{-x^2} dx = \sqrt{\pi}$$` rendered in reading/preview modes and exports.
- **Multimedia**: local images, remote images, GIFs, local videos, remote videos, audio files, external URLs. Local assets stored in project `Assets/` folders and referenced via portable relative paths. Embedded players for supported video providers (e.g., YouTube/Vimeo); graceful fallback to standard links otherwise. Loads from local storage or configured Papyrion server.

## REQ-06 — Excalidraw Integration

- Create, edit, and persist standalone `.excalidraw` boards in native Excalidraw JSON format inside projects.
- Embed boards inside Markdown documents as first-class elements (not merely external links).
- Open embedded boards in a full editing view and persist changes without losing existing content.

## REQ-07 — Note References & Mentions

- Internal note references with autocomplete on note names.
- Direct navigation to referenced notes.
- Stable document identifier support where appropriate so references survive renames and moves within a project.
- Display incoming references (**backlinks**) and detect **broken references**.
- No overengineered graph database/visualization in MVP.

## REQ-08 — Search & Navigation

- Fast incremental search across document titles, filenames, Markdown content, and YAML metadata.
- Project-wide and multi-project search.
- Display matching excerpts and jump directly to the matched document.
- Indexing engine cleanly decoupled from document storage format.

## REQ-09 — Synchronization & Server

- Self-hosted Rust server managing projects, `.md` documents, `.excalidraw` boards, and multimedia assets.
- Documented HTTP API, authentication, multi-client concurrency, file change tracking.
- File-level synchronization using content hashes (SHA-256), modification metadata, incremental diffing, conflict detection & non-destructive resolution, interrupted transfer recovery.
- Offline-first support: local projects never require a permanent server connection.

## REQ-10 — Git Integration

- Every project is a clean, standard Git-compatible directory.
- Generated default `.gitignore` excludes caches, temporary files, generated indexes, logs, OS artifacts, recovery journals, and temporary sync state — while keeping `.md`, `.excalidraw`, `Assets/`, and `.papyrion/config.json` tracked.
- Internal sync remains completely decoupled from Git.

## REQ-11 — User Experience

Distraction-free editorial workspace with: project selector, file explorer, search, editor, preview, multimedia rendering, embedded whiteboards, document properties, backlinks/references, and clear autosave indicators. Smooth responsiveness on long documents and large projects.

## REQ-12 — Engineering Principles

Clean modularity, strong typing, explicit contracts, minimal dependencies, structured logging (`tracing`), error handling without panics, security-first FS/network validation, automated tests for core functionality, zero premature abstraction, documented ADRs for compatibility-impacting choices.

## REQ-13 — Incremental Implementation Priorities

Build bottom-up: (1) Monorepo & tooling -> (2) Rust core & storage abstraction -> (3) Local project & file management + recovery/versions -> (4) Desktop shell & basic UI -> (5) Markdown editing/reading/split & autosave -> (6) Recovery/Versions/YAML Properties UI -> (7) LaTeX, multimedia & Excalidraw -> (8) Internal references, backlinks & search -> (9) Export & portability -> (10) Server & remote storage -> (11) Sync & offline conflicts -> (12) Git hardening & MVP acceptance verification.

## REQ-14 — Autosave, Recovery & Data Protection *(Mandatory MVP)*

- **Autosave**: Automatic debounced saves; immediate visual dirty feedback; explicit states (`Saved`, `Saving`, `Unsaved Changes`, `Save Error`); flush pending changes on document navigation and app close; consistent persistence of attachments and references.
- **Recovery System**: Recoverable journals/snapshots; recover unsaved edits after unexpected termination/crash; detect incomplete/interrupted writes; preserve last known valid version; never silently discard recoverable content; explicit Recovery UI when multiple versions exist.
- **Version History**: Local snapshots at meaningful intervals and manual checkpoints; inspect previous versions; non-destructive restore (preserving current state); clear visual distinction between automatic recovery snapshots and intentional versions; bounded disk I/O and storage consumption.

## REQ-15 — Document Properties & Metadata *(Mandatory MVP)*

- Full YAML Frontmatter support (`title`, `description`, `created`, `updated`, `tags`, `status`, plus arbitrary custom fields).
- Graphical property editor in UI.
- Display creation and modification dates; filter/search documents by metadata.
- **Strict round-trip preservation** of unknown YAML properties when editing.
- Essential properties live in the Markdown file itself — no proprietary database required.

## REQ-16 — Document Export & Portability *(Mandatory MVP)*

- **Markdown Export**: original Markdown preserving extensions/references + bundled required local assets.
- **PDF Export**: formatted typography, KaTeX/LaTeX equations, images & multimedia representations, headings/lists/tables/code blocks/hierarchy, configurable margins and paper sizes.
- **HTML Export**: self-contained or asset-linked HTML preserving styling, math, and multimedia.
- **Project ZIP Export**: complete portable archive preserving folder structure, `.md`, `.excalidraw`, multimedia assets, `.papyrion/config.json`, and relative references — usable without a Papyrion server.

## REQ-17 — Reading & Editing Experiences *(Mandatory MVP)*

- **Editing Mode**: Markdown editing, syntax highlighting, inline math editing support, multimedia insertion/management, code block editing, formatting shortcuts, keyboard-first interaction, autosave status visibility.
- **Reading Mode**: Formatted Markdown, KaTeX math, images & multimedia, syntax-highlighted code blocks, tables/lists/blockquotes, navigable internal references, editorial typography and reading width.
- **View Controls**: Editing mode, Reading mode, Split view with synchronized scrolling; mode switching preserves all editor state and pending changes.
- **Reading Preferences** *(independent of global UI theme)*: document font, font size, content width, line height, paragraph spacing, code block appearance.

## REQ-18 — MVP Acceptance Criteria

The MVP is complete ONLY when all 10 criteria pass (covered by automated tests wherever practical):

| ID | Criterion |
| --- | --- |
| `AC-01` | A document can be edited, automatically saved, closed, and reopened without losing changes. |
| `AC-02` | Unsaved changes can be recovered after an unexpected application termination. |
| `AC-03` | Users can inspect and restore previous document versions without destroying the current version. |
| `AC-04` | YAML metadata can be edited through the UI without losing unknown properties. |
| `AC-05` | Documents can be exported to PDF, HTML, and Markdown. |
| `AC-06` | Complete projects can be exported to ZIP preserving folder structure, boards, assets, config, and relative references. |
| `AC-07` | Reading and editing modes display the same underlying document content correctly. |
| `AC-08` | Switching between reading, editing, and split view does not lose pending changes. |
| `AC-09` | Exported documents remain usable outside Papyrion without a Papyrion server. |
| `AC-10` | The application does not silently overwrite user data when an operation fails. |
