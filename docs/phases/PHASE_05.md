# Phase 05 — Unified Document Store, Autosave, Edit/Read/Split & Reading Preferences

## Goal & Traceability
Implement the core writing and reading experience: the single-source-of-truth `useDocumentStore`, the debounced Autosave controller with explicit status states (`Saved`, `Saving`, `Unsaved Changes`, `Save Error`) and recovery journal heartbeats, **Editing Mode** (CodeMirror 6), **Reading Mode** (Markdown + KaTeX + Shiki + XSS sanitization), **Split View** with synchronized scrolling, and **Reading Preferences** independent of the global UI theme.

- **Requirements:** `REQ-05`, `REQ-14`, `REQ-17`
- **Acceptance Criteria Covered:** `AC-01`, `AC-07`, `AC-08`
- **Prerequisites:** Phase 04 complete

---

## Exact Files to Create / Modify

### Rust (`apps/desktop/src-tauri`)
- Add `apps/desktop/src-tauri/src/commands/recovery.rs` (Phase 05 needs `write_recovery_journal` and `clear_recovery_journal` active immediately for autosave safety; Phase 06 adds the Recovery UI & remaining endpoints if not all wired here — better: wire `write_recovery_journal`, `clear_recovery_journal`, `scan_recovery_entries`, `resolve_recovery` right now!)

### Frontend Packages & Desktop (`packages/ui`, `apps/desktop`)
- Add frontend deps to `apps/desktop/package.json`:
  - `@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/language`, `@codemirror/lang-markdown`, `@codemirror/language-data`, `@codemirror/autocomplete`, `@codemirror/search`
  - `unified`, `remark-parse`, `remark-gfm`, `remark-math`, `remark-rehype`, `rehype-katex`, `rehype-sanitize`, `rehype-stringify`, `katex`, `shiki`
- Create `packages/ui/src/styles/reader.css` — Scoped `.papyrion-reader-scope` typography & code block theme CSS variables (`docs/DESIGN_SYSTEM.md §3`)
- Create `apps/desktop/src/stores/useDocumentStore.ts`:
  - Holds active `DocumentPayload`, `rawContent`, `bodyContent`, `metadata`, `savedSha256`, `saveStatus`, `lastError`, `viewMode: 'edit' | 'read' | 'split'`, `editorSelection`, autosave debounce timer (`1000ms`), max-wait timer (`5000ms`), recovery journal throttle (`300ms` initial / `2000ms` interval).
  - Exposes `openDocument(projectId, path)` (ALWAYS calls `await flushActiveDocument()` before switching!), `updateContent(newRawContent)`, `applyFrontmatterPatch(patch)`, `saveNow()`, `flushActiveDocument()`, `setViewMode(mode)`.
- Create `apps/desktop/src/lib/markdownRender.ts`:
  - Unified `remark-parse -> remark-gfm -> remark-math -> remark-rehype -> rehype-katex -> shiki highlighter -> rehype-sanitize -> rehype-stringify` pipeline.
  - Custom remark plugin transforming `[[Target|Alias]]` into `<a class="papyrion-wikilink" data-target="Target">Alias</a>` and `![[path.excalidraw]]` into `<div class="papyrion-board-embed" data-board-path="path.excalidraw"></div>` (rendered interactively in Phase 07/08).
  - Strict `rehype-sanitize` schema allowing KaTeX math classes/MathML, Shiki inline color styles on `<span>`, `data-target` / `data-board-path`, `<input type="checkbox" disabled>` for checklists, while stripping `<script>`, inline `on*` handlers, and `javascript:` URLs.
- Create `apps/desktop/src/features/editor/`:
  - `CodeMirrorEditor.tsx` — CM6 mounted with Ink & Copper theme extension (using CSS variables!), Markdown + fenced code syntax highlighting, inline math `$..$` / `$$..$$` highlight decoration, formatting commands (`toggleBold`, `toggleItalic`, `toggleInlineCode`, `insertLink`, `insertCodeBlock`, `insertMathBlock`, `setHeading(1..6)`, `toggleChecklist`), keyboard shortcuts (`docs/DESIGN_SYSTEM.md §5`), and `Cmd/Ctrl+S` immediate save.
  - `FormattingBar.tsx` — Compact, restrained editorial formatting strip for Editing Mode.
  - `AutosaveStatusBadge.tsx` — Explicit visual badge displaying `Saved` (Sage), `Unsaved Changes` (Copper), `Saving...` (Slate Blue), or `Save Error` (Danger + inline `Retry` button + tooltip with error message).
- Create `apps/desktop/src/features/reader/`:
  - `MarkdownReader.tsx` — Renders memoized sanitized HTML inside `.papyrion-reader-scope` driven by `ReadingPreferences`.
  - `DocumentWorkspace.tsx` — Hosts `[Edit | Split | Read]` mode toggle in TopBar, resizable Split View pane with synchronized scrolling (ratio + heading-anchor sync without infinite scroll feedback loops!), and wires `papyrion://flush-before-close` Tauri event to `flushActiveDocument()` -> `confirm_app_close()`.
- Create `apps/desktop/src/features/settings/ReadingPreferencesPanel.tsx`:
  - Controls for: Document Font (`Source Serif 4`, `IBM Plex Sans`, `IBM Plex Mono`), Font Size (`14–24px`), Content Width (`560–1100px`), Line Height (`1.3–2.1`), Paragraph Spacing (`0.6–2.0em`), Code Block Theme (`editorial-dark`, `editorial-light`, `match-ui`), Code Font Size (`12–18px`).
  - Live preview + immediate persistence via `save_app_settings`.

---

## Key Implementation Rules & Edge Cases

1. **Zero Data Loss Across Mode Switching (`AC-07`, `AC-08`)**:
   - `viewMode` change ONLY changes layout visibility.
   - `useDocumentStore.rawContent` is NEVER overwritten by disk state on mode switch.
   - Pending autosave timers keep ticking seamlessly when switching from `edit` to `read` or `split`!
   - When switching `edit -> read`, render `bodyContent` immediately (bypass the 100ms split-view typing debounce).
2. **Synchronized Scrolling Without Feedback Loops**:
   - Track `scrollSourceRef: 'editor' | 'reader' | null` with a `50ms` release timeout.
   - When editor scrolls, compute scroll percentage `editorTop / (editorScrollHeight - editorClientHeight)` and apply to reader (and vice versa) only when the other pane is not the active scroll source.
3. **Window Close Flush Guarantee (`AC-01`)**:
   - On `papyrion://flush-before-close`:
     - If `saveStatus === 'unsaved'` or `'saving'`, call `await flushActiveDocument()` (max wait 3000ms).
     - If flush fails, ensure `write_recovery_journal` succeeded and show confirmation dialog before calling `confirm_app_close`.
4. **Independence of Reading Preferences (`REQ-17`)**:
   - Toggling Dark/Light UI theme MUST NOT alter `settings.reading` values; changing `settings.reading.fontFamily` or `codeTheme` MUST NOT alter `[data-theme]` on `<html>`.

---

## Mandatory Automated Tests

1. `apps/desktop/src/stores/useDocumentStore.test.ts`:
   - Edit -> immediate `unsaved` state -> after 1000ms debounce calls `write_document` -> transitions `saving -> saved` and calls `clear_recovery_journal` (`AC-01`).
   - Edit -> switch `edit -> read -> split -> edit` BEFORE debounce fires -> verify `rawContent` still holds pending edits and save still completes (`AC-07`, `AC-08`).
   - Navigate to another note while `unsaved` -> verify `flushActiveDocument` writes old note BEFORE loading new note (`AC-01`).
   - Simulated `write_document` failure -> transitions to `error`, keeps `rawContent`, keeps recovery journal, `Retry` succeeds (`AC-10`).
2. `apps/desktop/src/lib/markdownRender.test.ts`:
   - Renders headings, GFM tables, checklists, blockquotes, inline `$E = mc^2$` and block `$$...$$` KaTeX HTML, and Shiki code blocks.
   - Strips `<script>alert(1)</script>`, `<img src=x onerror=alert(1)>`, and `[bad](javascript:alert(1))`.
3. `apps/desktop/src/features/settings/ReadingPreferencesPanel.test.tsx`:
   - Changing reading font/size/width/code theme updates CSS custom properties on `.papyrion-reader-scope` without mutating global `data-theme`.

---

## Verification Gate

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -r typecheck
pnpm -r test
pnpm -r build
```

## Definition of Done
- Editing, Reading, and Split modes render identical Markdown + KaTeX + syntax-highlighted code.
- Autosave status states (`Saved`, `Saving`, `Unsaved Changes`, `Save Error`) work accurately with flush on navigation and app close.
- Reading Preferences operate independently of Dark/Light UI themes.
- `docs/PROGRESS.md` Phase 05 tasks marked `[x]`.
