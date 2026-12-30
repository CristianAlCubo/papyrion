# ADR-006: File-Level Hash Synchronization Decoupled from Git

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-09`, `REQ-10`, `AC-10`

## Context

Projects must work seamlessly as standard Git repositories managed by external Git clients while also supporting Papyrion's built-in multi-client remote server synchronization (including large multimedia assets and offline editing).

## Decision

1. Keep Papyrion sync completely independent from Git: sync uses SHA-256 content manifests, monotonic server revisions, 3-way conflict detection, and resumable chunked HTTP uploads.
2. Store all sync metadata exclusively inside `.papyrion/sync/` (gitignored by default).
3. Exclude `.git/**` from Papyrion sync manifests so users can freely commit/branch locally with Git without interfering with remote Papyrion server sync.
4. Remote projects on desktop always operate over a local working copy (`LocalStorageBackend`) + background `papyrion-sync`, guaranteeing identical offline editing, autosave, crash recovery, and search performance.

## Consequences

- **Positive:** Large video/audio files sync smoothly with resumable chunks (unlike raw Git); zero risk of `.git/` corruption; 100% offline capability.
- **Trade-off:** Rename detection across disconnected edits relies on content hash matching or manifests rather than Git rename heuristics; concurrent edits on the same file always surface an explicit, safe Conflict Resolution UI.
