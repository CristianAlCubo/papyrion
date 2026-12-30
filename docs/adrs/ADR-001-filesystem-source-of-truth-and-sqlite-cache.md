# ADR-001: Filesystem as Source of Truth with Disposable SQLite FTS5 Cache

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-01`, `REQ-04`, `REQ-08`, `REQ-10`, `REQ-15`

## Context

Papyrion needs fast project-wide full-text search, YAML metadata filtering, backlink lookup, and broken-link detection across large projects while preserving complete file portability and Git compatibility.

## Decision

1. User files (`.md`, `.excalidraw`, `Assets/**`, `.papyrion/config.json`) on the filesystem are the **sole canonical source of truth**.
2. Each project maintains a local SQLite database at `.papyrion/cache/index.sqlite` (using FTS5 `unicode61` tokenizer) strictly as a **disposable derived cache**.
3. `.papyrion/cache/` is excluded via the default `.gitignore`.
4. Deleting `index.sqlite` causes zero data loss; opening the project automatically recreates the schema and re-indexes all files on disk.

## Consequences

- **Positive:** Zero proprietary lock-in; users can edit notes externally or via Git without corrupting Papyrion; sub-20ms search and metadata filtering.
- **Trade-off:** Must maintain incremental re-indexing on file save/rename/delete and mtime/size scan on project open.
