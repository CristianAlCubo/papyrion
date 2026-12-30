<div align="center">

<img src="docs/assets/icon.svg" alt="" width="112">

# Papyrion

**A local-first Markdown workspace. Your notes stay as plain files on your disk.**

[![License: MIT](https://img.shields.io/badge/license-MIT-B96D4B.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-1.85%2B-17191A?logo=rust)
![Tauri 2](https://img.shields.io/badge/Tauri-2-718994?logo=tauri&logoColor=white)
![React 18](https://img.shields.io/badge/React-18-718994?logo=react&logoColor=white)

<img src="docs/assets/split.png" alt="Papyrion in split view: Markdown source on the left, rendered note with math on the right" width="900">

</div>

Papyrion is a desktop app for writing and connecting notes, with math, whiteboards and media.
There is no proprietary format: notes are `.md`, boards are `.excalidraw`, and you can open
them in any other editor or keep them in Git.

> [!NOTE]
> Papyrion is at version 0.1.0. It is developed and tested on Linux. macOS and Windows are
> design targets, but no builds have been tested there yet.

## Features

- **Edit, read or split.** CodeMirror 6 editor with live preview, and a reading mode with its own typography settings.
- **Connected notes.** `[[Wikilinks]]` with autocomplete, backlinks, broken-link detection, and links that update when you rename or move a note.
- **Quick project trees.** Create notes and folders in place from the explorer. You type a title, and the file gets a clean `snake_case` name.
- **Math and code.** LaTeX through KaTeX and syntax highlighting through Shiki.
- **Whiteboards.** Excalidraw boards, on their own or embedded in a note.
- **Properties.** A visual YAML frontmatter editor that keeps the keys it doesn't know.
- **Search.** Full-text search across one or several projects, with metadata filters.
- **Safe by design.** Autosave with atomic writes, crash recovery, and version history you can restore without losing the current text.
- **Export.** Markdown, HTML, PDF, or the whole project as a ZIP.
- **Optional sync.** Self-host the server and sync between machines. Conflicts are shown to you, never silently overwritten.
- **Two languages.** English and Spanish, in dark or light theme.

<div align="center">
<img src="docs/assets/read.png" alt="A note in reading mode" width="900">
</div>

## Install from source

You need:

- [Rust](https://rustup.rs) 1.85 or later
- [Node.js](https://nodejs.org) 22 or later, and [pnpm](https://pnpm.io) 10 or later
- The [Tauri 2 system dependencies](https://v2.tauri.app/start/prerequisites/) for your platform

```sh
git clone https://github.com/CristianAlCubo/papyrion.git
cd papyrion
pnpm install
pnpm --filter @papyrion/desktop tauri build --bundles rpm   # or: deb
```

The package is written to `target/release/bundle/`, and the standalone binary to
`target/release/papyrion-desktop`.

PDF export uses an installed Chromium, Chrome or Edge. Without one, Papyrion falls back to the
print dialog.

## Keyboard shortcuts

On macOS, use `Cmd` instead of `Ctrl`.

| Action | Shortcut |
| --- | --- |
| Quick search / open note | `Ctrl+K` |
| Search the whole project | `Ctrl+Shift+F` |
| New note | `Ctrl+N` |
| Toggle edit / read | `Ctrl+E` |
| Toggle split view | `Ctrl+\` |
| Create a named checkpoint | `Ctrl+Shift+S` |
| Export | `Ctrl+Shift+E` |
| Reading preferences | `Ctrl+,` |
| Zoom the whole interface | `Ctrl++` / `Ctrl+-` / `Ctrl+0` |

## Sync server (optional)

The app works fully offline. To sync between machines, run the server:

```sh
PAPYRION_DATA_DIR=./data cargo run --release -p papyrion-server
```

| Variable | Default | Purpose |
| --- | --- | --- |
| `PAPYRION_BIND_ADDR` | `127.0.0.1:8787` | Address and port to listen on |
| `PAPYRION_DATA_DIR` | `./data` | Where projects and accounts are stored |
| `PAPYRION_ALLOW_REGISTRATION` | `true` | Whether new accounts can be created |

> [!WARNING]
> The server speaks plain HTTP. Before exposing it, put it behind a reverse proxy with TLS, and
> set `PAPYRION_ALLOW_REGISTRATION=false` once your accounts exist.

## Development

```sh
pnpm --filter @papyrion/desktop tauri dev   # run the app with hot reload

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -r typecheck && pnpm -r test
```

```text
apps/desktop      Tauri 2 + React desktop app
apps/server       Axum sync and storage server
crates/core       Domain models and path safety
crates/markdown   Frontmatter round-trip, links and rewriting
crates/storage    Atomic writes, recovery, versions, search index
crates/export     Markdown, HTML, PDF and ZIP exporters
crates/sync       Manifest diffing and conflict resolution
crates/api        Shared HTTP and IPC types
packages/         Shared TypeScript contracts and UI components
```

Go deeper in the docs: [architecture](docs/ARCHITECTURE.md), [storage and recovery](docs/STORAGE_AND_RECOVERY.md),
[sync protocol](docs/SYNC_PROTOCOL.md), [design system](docs/DESIGN_SYSTEM.md) and
[decision records](docs/adrs/). Coding agents should start with [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
