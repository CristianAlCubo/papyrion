# PAPYRION — Master Implementation Plan

This roadmap breaks Papyrion's full MVP (Sections 1–18 of `docs/SPEC.md`) into **12 sequential, independently verifiable phases**. Every phase ends with passing automated tests and a green build so downstream implementer agents never compound broken state.

---

## 1. Phase Dependency Graph

```text
Phase 01: Monorepo Bootstrap, Tooling & Shared Core (crates/core, packages/shared)
   │
   ▼
Phase 02: Markdown & Round-Trip YAML Engine (crates/markdown)
   │
   ▼
Phase 03: Local Storage, Atomic Writes, Recovery, Versions & SQLite Cache (crates/storage)
   │
   ├──────────────────────────────────────────┬─────────────────────────────────────┐
   ▼                                          ▼                                     ▼
Phase 04: Desktop Shell, Ink & Copper UI   Phase 09: Export & Portability      Phase 10: Papyrion Server
   │      & File Explorer                     (crates/export)                     (crates/api, apps/server)
   ▼                                          │                                     │
Phase 05: Unified Document Store,             │                                     ▼
          Autosave, Edit/Read/Split &         │                                Phase 11: File-Level Sync,
          Reading Preferences                 │                                          Offline & Conflicts
   │                                          │                                          (crates/sync + UI)
   ▼                                          │                                     │
Phase 06: Recovery UI, Version History UI     │                                     │
          & YAML Properties Editor            │                                     │
   │                                          │                                     │
   ▼                                          │                                     │
Phase 07: Multimedia Assets &                 │                                     │
          Excalidraw Whiteboards              │                                     │
   │                                          │                                     │
   ▼                                          │                                     │
Phase 08: Note References, Autocomplete,      │                                     │
          Backlinks & Project-Wide Search     │                                     │
   │                                          │                                     │
   └────────────────────┬─────────────────────┘                                     │
                        ▼ (Wire Export UI in Phase 09)                              │
                        └───────────────────────────┬───────────────────────────────┘
                                                    ▼
                                       Phase 12: Git Compatibility, Security
                                                 Hardening & MVP Acceptance Suite
```

> **Sequential Rule for Single-Agent Execution:** Execute strictly in order `Phase 01 -> Phase 02 -> ... -> Phase 12`.
> **Parallel Rule for Multi-Agent Execution:** After **Phase 03** passes, `crates/export` (Phase 09 backend) and `crates/api` + `apps/server` (Phase 10 backend) have zero file overlap with Desktop UI Phases 04–08 and may run in separate worktrees if orchestrated.

---

## 2. Phase Overview Table

| Phase | Title | Primary Packages / Crates | Spec Traceability |
| --- | --- | --- | --- |
| [Phase 01](./phases/PHASE_01.md) | Monorepo Bootstrap, Tooling & Shared Core | `Cargo.toml`, `package.json`, `crates/core`, `packages/shared` | `REQ-03`, `REQ-10`, `REQ-12`, `REQ-13` |
| [Phase 02](./phases/PHASE_02.md) | Markdown & Round-Trip YAML Engine | `crates/markdown` | `REQ-05`, `REQ-07`, `REQ-15`, `AC-04` |
| [Phase 03](./phases/PHASE_03.md) | Local Storage, Atomic Writes, Recovery, Versions & SQLite Cache | `crates/storage` | `REQ-04`, `REQ-08`, `REQ-10`, `REQ-14`, `AC-01`..`AC-03`, `AC-10` |
| [Phase 04](./phases/PHASE_04.md) | Desktop Shell, Design System & File Explorer | `packages/ui`, `apps/desktop`, `src-tauri` | `REQ-02`, `REQ-03`, `REQ-04`, `REQ-11` |
| [Phase 05](./phases/PHASE_05.md) | Unified Document Store, Autosave, Edit/Read/Split & Reading Prefs | `packages/shared`, `apps/desktop` | `REQ-05`, `REQ-14`, `REQ-17`, `AC-01`, `AC-07`, `AC-08` |
| [Phase 06](./phases/PHASE_06.md) | Recovery UI, Version History UI & YAML Properties Editor | `apps/desktop`, `src-tauri` | `REQ-14`, `REQ-15`, `AC-02`, `AC-03`, `AC-04` |
| [Phase 07](./phases/PHASE_07.md) | Multimedia Pipeline & Excalidraw Whiteboard Integration | `crates/storage`, `apps/desktop`, `src-tauri` | `REQ-05`, `REQ-06`, `REQ-14` |
| [Phase 08](./phases/PHASE_08.md) | Note References, Autocomplete, Backlinks & Project-Wide Search | `crates/storage`, `apps/desktop`, `src-tauri` | `REQ-07`, `REQ-08`, `REQ-15` |
| [Phase 09](./phases/PHASE_09.md) | Export & Portability Engine (MD, HTML, PDF, Project ZIP) | `crates/export`, `apps/desktop`, `src-tauri` | `REQ-16`, `AC-05`, `AC-06`, `AC-09`, `AC-10` |
| [Phase 10](./phases/PHASE_10.md) | Papyrion Server & Remote API | `crates/api`, `apps/server` | `REQ-03`, `REQ-04`, `REQ-09` |
| [Phase 11](./phases/PHASE_11.md) | File-Level Sync, Offline Resilience & Conflict Resolution | `crates/sync`, `apps/desktop`, `src-tauri` | `REQ-09`, `REQ-10`, `AC-10` |
| [Phase 12](./phases/PHASE_12.md) | Git Compatibility, Security Hardening & MVP Acceptance Verification | Workspace-wide tests & audits | `REQ-10`, `REQ-12`, `REQ-18`, `AC-01`..`AC-10` |

---

## 3. MVP Acceptance Criteria Traceability Matrix (`REQ-18`)

| AC ID | Acceptance Criterion | Implemented In | Automated Verification In |
| --- | --- | --- | --- |
| `AC-01` | Edit, autosave, close, and reopen without losing changes | Phases 03, 04, 05 | Phase 03, Phase 05, Phase 12 |
| `AC-02` | Recover unsaved changes after unexpected app termination | Phases 03, 05, 06 | Phase 03, Phase 06, Phase 12 |
| `AC-03` | Inspect and non-destructively restore previous document versions | Phases 03, 06 | Phase 03, Phase 06, Phase 12 |
| `AC-04` | Edit YAML metadata via UI without losing unknown properties | Phases 02, 06 | Phase 02, Phase 06, Phase 12 |
| `AC-05` | Export documents to PDF, HTML, and Markdown | Phase 09 | Phase 09, Phase 12 |
| `AC-06` | Export complete projects to ZIP preserving folders & assets | Phase 09 | Phase 09, Phase 12 |
| `AC-07` | Reading and editing modes display identical underlying content | Phase 05 | Phase 05, Phase 12 |
| `AC-08` | Switching Edit / Read / Split view never loses pending changes | Phase 05 | Phase 05, Phase 12 |
| `AC-09` | Exported documents remain usable outside Papyrion | Phase 09 | Phase 09, Phase 12 |
| `AC-10` | App never silently overwrites user data on operation failure | Phases 03, 09, 10, 11 | Phases 03, 11, 12 |

---

## 4. Agent Handoff Protocol

At the end of every phase:
1. Run every command in the phase's **Verification Gate**.
2. Confirm zero clippy warnings (`-D warnings`), zero TypeScript errors, and 100% passing tests.
3. Update `docs/PROGRESS.md` marking completed tasks `[x]` and appending a one-line verification note.
4. Leave no untracked temporary artifacts or debug logs in the repository.
