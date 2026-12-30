# PAPYRION — Visual Identity & Design System

**Visual Direction:** *Modern Editorial Technology* — inspired by fine printed notebooks, typography, and precision instruments. Restrained, sharp, distraction-free.

**Strict Anti-Patterns (Never Build These):**
- No SaaS gradient buttons, hero blobs, or purple/neon AI accents.
- No heavy drop shadows or oversized rounded cards (`border-radius` stays between `3px` and `6px`).
- No pure `#FFFFFF` backgrounds in Light Theme or pure `#000000` backgrounds in Dark Theme.
- No hardcoded hex values in TSX or feature CSS — **only semantic CSS custom properties**.

---

## 1. Semantic Color Tokens (`packages/ui/src/styles/tokens.css`)

### Dark Theme (`[data-theme="dark"]` — *Ink & Copper*)

Directly implements the exact palette from `REQ-02`:

```css
:root,
[data-theme="dark"] {
  /* Core surfaces */
  --color-ink: #17191A;
  --color-bg-app: #17191A;
  --color-bg-surface: #1C2021;
  --color-bg-elevated: #222628;
  --color-bg-hover: #2B3032;
  --color-bg-active: #303638;

  /* Typography */
  --color-text-primary: #E9E1D2;      /* Papyrus */
  --color-text-secondary: #A6A49E;    /* Ash */
  --color-text-muted: #7C7B76;
  --color-text-on-accent: #17191A;

  /* Brand & semantic accents */
  --color-accent-copper: #B96D4B;     /* Primary brand accent (selective use) */
  --color-accent-copper-hover: #CA7C59;
  --color-accent-copper-subtle: rgba(185, 109, 75, 0.14);
  --color-accent-slate: #718994;      /* Secondary contextual (links, saving, info) */
  --color-accent-slate-subtle: rgba(113, 137, 148, 0.15);
  --color-accent-sage: #77816B;       /* Secondary contextual (saved, synced, healthy) */
  --color-accent-sage-subtle: rgba(119, 129, 107, 0.16);

  /* Semantic status */
  --color-danger: #C75D54;
  --color-danger-subtle: rgba(199, 93, 84, 0.15);
  --color-warning: #C9964D;
  --color-warning-subtle: rgba(201, 150, 77, 0.15);

  /* Borders & dividers */
  --color-border: #343A3C;
  --color-border-subtle: #272C2E;
  --color-border-focus: #B96D4B;

  /* Code blocks */
  --color-code-bg: #141617;
  --color-code-border: #2B3032;

  /* Subtle elevation */
  --shadow-popover: 0 6px 20px rgba(0, 0, 0, 0.35);
  --shadow-modal: 0 12px 36px rgba(0, 0, 0, 0.5);
}
```

### Light Theme (`[data-theme="light"]` — *Warm Paper & Copper*)

Warm off-white editorial paper surfaces; zero `#FFFFFF`:

```css
[data-theme="light"] {
  /* Core surfaces */
  --color-ink: #1C1E1F;
  --color-bg-app: #F5F1E8;            /* Warm rag paper */
  --color-bg-surface: #EFEAE0;        /* Sidebar / chrome */
  --color-bg-elevated: #FAF7F0;       /* Document canvas / modals (not pure white) */
  --color-bg-hover: #E6E0D3;
  --color-bg-active: #DDD6C7;

  /* Typography */
  --color-text-primary: #1E2021;
  --color-text-secondary: #5B5954;
  --color-text-muted: #84817A;
  --color-text-on-accent: #FAF7F0;

  /* Brand & semantic accents */
  --color-accent-copper: #A55B3A;
  --color-accent-copper-hover: #8F4D2F;
  --color-accent-copper-subtle: rgba(165, 91, 58, 0.12);
  --color-accent-slate: #4D6A77;
  --color-accent-slate-subtle: rgba(77, 106, 119, 0.12);
  --color-accent-sage: #556249;
  --color-accent-sage-subtle: rgba(85, 98, 73, 0.12);

  /* Semantic status */
  --color-danger: #B0433A;
  --color-danger-subtle: rgba(176, 67, 58, 0.12);
  --color-warning: #A6752B;
  --color-warning-subtle: rgba(166, 117, 43, 0.12);

  /* Borders & dividers */
  --color-border: #D4CDC0;
  --color-border-subtle: #E2DCD0;
  --color-border-focus: #A55B3A;

  /* Code blocks */
  --color-code-bg: #EAE4D8;
  --color-code-border: #D4CDC0;

  /* Subtle elevation */
  --shadow-popover: 0 6px 18px rgba(28, 30, 31, 0.10);
  --shadow-modal: 0 12px 32px rgba(28, 30, 31, 0.16);
}
```

---

## 2. Typography & Local Font Bundling (`packages/ui/src/styles/fonts.css`)

All typefaces MUST be bundled locally via `@fontsource` npm packages so desktop rendering works 100% offline:
- `@fontsource/ibm-plex-sans` (400, 500, 600) — `--font-ui`
- `@fontsource/source-serif-4` (400, 400 italic, 600, 700) — `--font-editorial`
- `@fontsource/ibm-plex-mono` (400, 500) — `--font-mono`
- `katex/dist/katex.min.css` (includes KaTeX Computer Modern WOFF2 fonts) — mathematical expressions

```css
:root {
  --font-ui: 'IBM Plex Sans', -apple-system, BlinkMacSystemFont, sans-serif;
  --font-editorial: 'Source Serif 4', Georgia, serif;
  --font-mono: 'IBM Plex Mono', ui-monospace, SFMono-Regular, monospace;

  --radius-xs: 3px;
  --radius-sm: 4px;
  --radius-md: 6px;
  --transition-fast: 120ms ease;
}
```

---

## 3. Independent Reading Preferences System (`REQ-17`)

Reading preferences are applied as scoped CSS custom properties on `.papyrion-reader-scope` (never coupled to `data-theme`):

```css
.papyrion-reader-scope {
  --reader-font-family: var(--font-editorial);
  --reader-font-size: 17px;
  --reader-content-width: 740px;
  --reader-line-height: 1.7;
  --reader-paragraph-spacing: 1.15em;
  --reader-code-font-size: 14px;
}

.papyrion-reader-content {
  font-family: var(--reader-font-family);
  font-size: var(--reader-font-size);
  max-width: var(--reader-content-width);
  line-height: var(--reader-line-height);
  margin: 0 auto;
  padding: 2.5rem 2rem 6rem;
}

.papyrion-reader-content p {
  margin-bottom: var(--reader-paragraph-spacing);
}
```

Code block theme (`editorial-dark`, `editorial-light`, `match-ui`) applies `data-code-theme` specifically to `.papyrion-reader-scope`, allowing a user to read in Light Theme with dark code blocks or Dark Theme with light code blocks!

---

## 4. Application Layout Anatomy

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ TopBar (40px): [SidebarToggle] [Breadcrumb: Notes / Architecture.md]         │
│   [AutosaveBadge: Saved]   [Edit | Split | Read]   [Search] [Export] [Insp.] │
├──────────────────┬───────────────────────────────────────┬───────────────────┤
│ Compact Sidebar  │      Primary Document Workspace       │ Inspector Drawer  │
│ (240-260px)      │      (Generous writing/reading area)  │ (280-300px,       │
│                  │                                       │  collapsible)     │
│ [ProjectSwitch]  │  Editing Mode:                        │ Tabs:             │
│ [+Note][+Board]  │   - CodeMirror 6 full-height editor   │  - Properties     │
│ [+Folder]        │   - Compact formatting strip          │    (YAML UI)      │
│                  │                                       │  - Backlinks &    │
│ File Tree:       │  Reading Mode:                        │    Broken Links   │
│  ▾ Notes         │   - Editorial rendered Markdown       │  - Versions       │
│    • Intro.md    │   - KaTeX, Shiki, Media, Excalidraw   │    (Checkpoints   │
│    • Arch.md ◀   │                                       │     vs Auto)      │
│  ▾ Boards        │  Split View:                          │                   │
│    □ System...   │   - 50/50 resizable divider + sync    │                   │
│  ▾ Assets        │     scroll                            │                   │
├──────────────────┴───────────────────────────────────────┴───────────────────┤
│ StatusBar (24px): [Project: Local/Synced] [Words / Chars] [Recovery Alert?]  │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Iconography
- Use **Lucide React** (`lucide-react`) exclusively with consistent `strokeWidth={1.6}` and sizes `15px` (dense chrome) / `16px` (toolbar) / `18px` (modals).

---

## 5. Keyboard-First Shortcut Map (`REQ-17`)

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Quick Search / Open Note | `Cmd+K` | `Ctrl+K` |
| Project-Wide Full Search | `Cmd+Shift+F` | `Ctrl+Shift+F` |
| New Note | `Cmd+N` | `Ctrl+N` |
| Force Save Now | `Cmd+S` | `Ctrl+S` |
| Create Named Checkpoint | `Cmd+Shift+S` | `Ctrl+Shift+S` |
| Toggle Edit / Read Mode | `Cmd+E` | `Ctrl+E` |
| Toggle Split View | `Cmd+\` | `Ctrl+\` |
| Toggle Left Sidebar | `Cmd+B` *(outside editor)* / `Cmd+Shift+L` | `Ctrl+Shift+L` |
| Toggle Right Inspector | `Cmd+Shift+I` | `Ctrl+Shift+I` |
| Bold / Italic / Inline Code / Link | `Cmd+B` / `Cmd+I` / `Cmd+`` ` `` / `Cmd+Shift+K` | `Ctrl+B` / `Ctrl+I` / `Ctrl+`` ` `` / `Ctrl+Shift+K` |
| Insert Math Block (`$$`) | `Cmd+Shift+M` | `Ctrl+Shift+M` |
| Export Dialog | `Cmd+Shift+E` | `Ctrl+Shift+E` |
| Reading Preferences | `Cmd+,` | `Ctrl+,` |
| Interface Zoom In / Out / Reset (50–200%, native webview zoom) | `Cmd++` / `Cmd+-` / `Cmd+0` | `Ctrl++` / `Ctrl+-` / `Ctrl+0` |
