# AGENTS.md — Papyrion Implementer Agent Operating Manual

This repository contains the architectural specifications, contracts, and phased implementation plan for **Papyrion** (a local-first, cross-platform personal documentation and multimedia workspace built with **Rust + Tauri 2 + React + TypeScript**).

Every implementer agent MUST follow this manual strictly.

---

## 1. Golden Invariants (Never Violate)

1. **Filesystem is the Source of Truth**: User documents (`.md`), whiteboards (`.excalidraw`), multimedia assets (`Assets/`), and `.papyrion/config.json` live as standard, portable files on disk. SQLite (`index.sqlite`) is strictly a **disposable cache/index** that can be deleted and rebuilt from disk at any time without losing user data.
2. **Never Silently Lose or Overwrite User Data**:
   - All file writes MUST use atomic write (`temp sibling` -> `fsync` -> atomic `rename`).
   - Failed operations MUST return explicit errors and leave the previous valid file intact.
   - Sync conflicts MUST NEVER silently overwrite local or remote changes.
   - Restoring a version snapshot MUST ALWAYS snapshot the current document (`pre_restore`) before replacing it.
3. **Preserve Unknown YAML Frontmatter**: Editing metadata in the UI or programmatically MUST preserve unknown YAML keys, custom structures, and key ordering.
4. **No Proprietary Lock-in**: Exported documents and projects (Markdown, HTML, PDF, ZIP) MUST remain fully usable without a Papyrion server or app.
5. **Single Source of Truth in Rust**: Core business logic (filesystem operations, YAML parsing, Markdown link extraction/rewriting, recovery journals, version snapshots, export, sync) MUST live in `crates/*`. Do NOT duplicate business logic in React/TypeScript.
6. **Zero Data Loss Across View Modes**: Editing Mode, Reading Mode, and Split View MUST read/write from the same in-memory document state store. Switching modes MUST NEVER discard unsaved edits, cursor state, or pending autosave timers.
7. **Security-First Paths & Rendering**:
   - Every path received via Tauri IPC or HTTP MUST be validated as a normalized relative POSIX path inside the project root (reject `..`, null bytes, absolute paths, and symlink escapes).
   - Rendered HTML from Markdown MUST be sanitized against XSS (`<script>`, `javascript:` URLs, raw event handlers).
8. **Design System Discipline**: Follow the **Modern Editorial Technology / Ink & Copper** design system (`docs/DESIGN_SYSTEM.md`). Never hardcode hex colors inside components; always use semantic CSS tokens. Reading preferences MUST remain independent of the global UI theme.

---

## 2. Mandatory Reading Order

Before writing any code, read the relevant documents in this order:

1. `docs/PROGRESS.md` — Identify the current active phase and next incomplete task.
2. `docs/IMPLEMENTATION_PLAN.md` — Understand how the current phase fits into the full roadmap.
3. `docs/phases/PHASE_XX.md` — Read the exact specification, file list, edge cases, and verification gate for your assigned phase.
4. Reference documents as needed for your phase:
   - `docs/SPEC.md` — Canonical requirements (`REQ-01`..`REQ-18`) and acceptance criteria (`AC-01`..`AC-10`).
   - `docs/ARCHITECTURE.md` — Crate DAG, module boundaries, runtime data flow.
   - `docs/CONTRACTS.md` — Exact Rust structs, TypeScript types, Tauri IPC commands, HTTP API routes, SQLite DDL.
   - `docs/STORAGE_AND_RECOVERY.md` — Atomic writes, autosave state machine, crash recovery, version history, YAML round-trip.
   - `docs/DESIGN_SYSTEM.md` — Ink & Copper tokens, typography, layout, shortcuts.
   - `docs/EXPORT_SPEC.md` — Markdown, HTML, PDF, and ZIP export specifications.
   - `docs/SYNC_PROTOCOL.md` — Auth, manifests, 3-way diff, conflict matrix, resumable uploads.
   - `docs/adrs/` — Rationale for key architectural decisions.

---

## 3. Monorepo Map & Dependency Rules

```text
papyrion/
├── apps/
│   ├── desktop/              # @papyrion/desktop (React + Vite + TypeScript)
│   │   ├── src/
│   │   └── src-tauri/        # papyrion-desktop (Tauri 2 thin shell)
│   └── server/               # papyrion-server (Axum thin HTTP server)
├── crates/
│   ├── core/                 # papyrion-core (pure types, errors, paths — ZERO I/O)
│   ├── markdown/             # papyrion-markdown (YAML round-trip, MD AST, links)
│   ├── storage/              # papyrion-storage (FS, atomic write, recovery, versions, SQLite cache)
│   ├── export/               # papyrion-export (MD, HTML, PDF, ZIP export)
│   ├── sync/                 # papyrion-sync (manifests, 3-way diff, chunked transfer)
│   └── api/                  # papyrion-api (shared HTTP/IPC request & response DTOs)
├── packages/
│   ├── shared/               # @papyrion/shared (TS types mirroring Rust contracts, helpers)
│   └── ui/                   # @papyrion/ui (design tokens, reusable UI primitives)
└── docs/                     # Canonical specifications & phase runbooks
```

### Strict Crate Dependency DAG (No Cycles Allowed)

- `papyrion-core` → *(no internal deps)*
- `papyrion-markdown` → `papyrion-core`
- `papyrion-storage` → `papyrion-core`, `papyrion-markdown`
- `papyrion-export` → `papyrion-core`, `papyrion-markdown`, `papyrion-storage`
- `papyrion-sync` → `papyrion-core`, `papyrion-storage`, `papyrion-api`
- `papyrion-api` → `papyrion-core`
- `apps/server` → `papyrion-core`, `papyrion-markdown`, `papyrion-storage`, `papyrion-export`, `papyrion-sync`, `papyrion-api`
- `apps/desktop/src-tauri` → `papyrion-core`, `papyrion-markdown`, `papyrion-storage`, `papyrion-export`, `papyrion-sync`, `papyrion-api`

### Frontend Dependency Rules

- `@papyrion/shared` → *(no internal deps)*
- `@papyrion/ui` → `@papyrion/shared`
- `@papyrion/desktop` → `@papyrion/shared`, `@papyrion/ui`

---

## 4. Coding Standards

### Rust (`crates/*`, `apps/server`, `apps/desktop/src-tauri`)

- Rust edition: `2021` (or `2024` consistently across workspace; Phase 01 fixes `edition = "2021"` for maximum crate compatibility).
- Use `thiserror` for all library errors (`crates/*`); use `anyhow` ONLY in binary entrypoints (`apps/*`) if needed.
- Never use `.unwrap()` or `.expect()` in production code paths. Always propagate errors with `?` and contextual error variants.
- All JSON serialization crossing IPC/HTTP boundaries MUST use `#[serde(rename_all = "camelCase")]`.
- All internal project paths stored in structs, SQLite, JSON, and APIs MUST be normalized relative POSIX paths (`/` separator, no leading `/`, no `..`).
- Log with `tracing` (`info!`, `warn!`, `error!`, `debug!`), never `println!`.
- Every public function in `crates/*` that manipulates files, YAML, links, sync, or exports MUST have unit/integration tests using `tempfile::TempDir`.

### TypeScript / React (`packages/*`, `apps/desktop`)

- Strict TypeScript (`"strict": true`, `"noUncheckedIndexedAccess": true`). Never use `any`; use `unknown` + narrowing.
- Functional components with explicit prop interfaces.
- Keep components presentational; put async IPC/HTTP calls behind `TransportClient` (`apps/desktop/src/lib/transport.ts`) and state in Zustand stores (`apps/desktop/src/stores/`).
- No hardcoded colors in CSS/TSX. Reference semantic CSS variables (`var(--color-surface)`, `var(--color-accent-copper)`, etc.).
- Test stores, formatters, and critical components with Vitest + Testing Library.

---

## 5. Agent Execution & Verification Protocol

When implementing any task or phase:

1. **Work strictly one phase/task at a time** following `docs/phases/PHASE_XX.md`. Do NOT jump ahead or invent unrequested features.
2. **Inspect existing code first** before creating new files or helpers. Reuse existing crates, types, and UI primitives.
3. **Never skip tests**. Every phase has mandatory automated tests and a verification gate.
4. **Run the verification commands** before marking any task complete:
   ```bash
   # Rust verification
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace

   # TypeScript / Frontend verification (once JS workspace exists)
   pnpm -r typecheck
   pnpm -r test
   pnpm -r build
   ```
5. **Update `docs/PROGRESS.md`** after finishing each task: check off the box `[x]`, record the date and short verification summary.
6. **If a specification conflict is discovered**: Do NOT silently improvise around a core invariant. Document the blocker clearly and stop or ask for clarification.
