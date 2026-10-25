FED

Fast Editor :D

A native code editor written in Rust, built around a rope-backed editing core,
GPU-rendered interface, and modular language and terminal services.

**Early development / Draft · Windows, macOS, and Linux targets · Apache-2.0**

## Features

- Native dark interface with an activity bar, resizable explorer, multiple tabs,
  split views, command palette, bottom panels, and a document status bar.
- Open files and folders, new buffers, Save and Save As with native dialogs,
  unsaved indicators, and confirmation before discarding changes.
- Rope-backed editing, structurally shared undo/redo, grapheme-aware deletion,
  selection, clipboard, indentation, bracket pairs and matching, line comments,
  duplicate/move lines, literal find/replace, and go-to-line.
- Background directory loading, expandable folders, file badges, context menus,
  create/rename, and move to OS trash. Open content survives a trash move.
- Incremental Tree-sitter parsing for Rust, Python, JavaScript/JSX, TypeScript/TSX,
  JSON, TOML, HTML, CSS, Markdown blocks, C, and C++, with manual language overrides.
  Embedded-language injections are not implemented yet.
- Real PTY sessions with shell input/output, ANSI cell rendering, scrollback,
  resizing, and multiple sessions. Windows uses ConPTY; Unix uses native PTYs.
- Opt-in Rust LSP: rust-analyzer startup/shutdown, document synchronization,
  diagnostics, simple completion edits, explicit hover, and go-to-definition.
- Persistent theme/accent, TTF/OTF font, font size, tab width, spaces/tabs,
  line numbers, idle autosave, primary shortcuts, and sidebar visibility.
- Workspace search and read-only Git branch/working-tree status.

## Screenshots

![FED running natively on Windows, editing its Rust source](docs/images/fed-windows.png)

Real Windows release build. See [verification notes](docs/testing.md) for desktop
checks and known limits. No mockups or invented benchmark numbers are used.

## Build and run

Use **Rust 1.94 or newer**, Cargo, and a native C/C++ build toolchain. The application
uses egui/eframe 0.35 with its native OpenGL backend. It has no JavaScript runtime,
Electron, Chromium, or embedded browser.

```sh
git clone https://github.com/louhless/FED.git
cd FED
cargo run -p fed-app --release
```

Pass a workspace folder and/or file paths:

```sh
cargo run -p fed-app --release -- /path/to/project /path/to/project/src/main.rs
cargo build --workspace --release --locked
```

The executable is `target/release/fed` (`fed.exe` on Windows). There are no published
installers yet. A working OpenGL driver and a desktop session are required.

### Platform prerequisites

- **Windows:** Windows 10 version 1809+ for ConPTY, the MSVC Rust toolchain, Visual
  Studio Build Tools with Desktop development with C++, and Windows SDK.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** A C compiler, pkg-config, OpenGL and X11/Wayland libraries. On Ubuntu:

  ```sh
  sudo apt-get install build-essential pkg-config libx11-dev libxi-dev libxrandr-dev \
    libxcursor-dev libxinerama-dev libwayland-dev libxkbcommon-dev libgl1-mesa-dev
  ```

Native file dialogs use platform services, including an XDG desktop portal on
Linux. Unit tests run without a desktop display. Windows has local runtime coverage;
macOS and Linux still need native runtime verification.

### Rust language services

Install `rust-analyzer` on PATH, for example:

```sh
rustup component add rust-analyzer rust-src
```

Open a Cargo workspace folder and choose **Rust: Start / restart rust-analyzer**
in the command palette. Problems appear in the bottom panel and errors in Output.
Services are explicitly started because Cargo workspace loading may run build
scripts; enable them only for projects you trust. Highlighting works without LSP.

Full-document synchronization is debounced and limited to Rust files up to 1 MiB.
Simple completion edits work. Snippets, additional completion edits, auto-imports,
and formatting are not applied. Hover documentation is displayed as plain text.
An opt-in test exercises a real rust-analyzer process; see [testing](docs/testing.md).

## Keyboard shortcuts

`Mod` means Ctrl on Windows/Linux and Cmd on macOS.

| Action | Shortcut |
| --- | --- |
| New / open / save | Mod+N / Mod+O / Mod+S |
| Open folder | Mod+Shift+O |
| Save As / close tab | Mod+Shift+S / Mod+W |
| Undo / redo | Mod+Z / Mod+Shift+Z (also Mod+Y) |
| Copy / cut / paste | Mod+C / Mod+X / Mod+V |
| Find and replace / go to line | Mod+F / Mod+G |
| Command palette / settings | Mod+Shift+P / Mod+, |
| Toggle sidebar / terminal / split | Mod+B / Mod+` / Mod+\ |
| Indent / outdent | Tab / Shift+Tab |
| Toggle line comment | Mod+/ |
| Duplicate lines | Mod+D or Alt+Shift+Up/Down |
| Move lines | Alt+Up/Down |
| Select all | Mod+A |
| Word / document navigation | Mod+Left/Right / Mod+Home/End |
| Rust completion / definition / hover | Mod+Space / F12 / Mod+Shift+H |

Primary new/open/save/find/go-to-line/sidebar keys can be remapped in settings;
other shortcuts are fixed for now. Ctrl+C interrupts the terminal shell;
Ctrl+Shift+C (Cmd+C on macOS) copies the visible terminal screen.

## Settings and files

Use **View → Settings** and **Save preferences**. The OS-specific `settings.toml`
path is shown in that window. Invalid settings are reported and preserved.
Autosave is off by default; named buffers save after two seconds idle when enabled.
An external modification causes save refusal. Failed autosaves stop retrying until
another edit or an explicit save.

FED edits valid UTF-8, preserving BOMs and existing LF/CRLF bytes. Binary, UTF-16,
and invalid UTF-8 files are rejected. Saves check the original fingerprint and use
a flushed sibling temporary file before atomic replacement. External conflicts
require Save As. Live reload/merge is planned. Read the
[file safety limitations](docs/architecture.md#files-and-safety).

## Architecture

| Crate | Responsibility |
| --- | --- |
| `fed-app` | Native application state, jobs, workspace, menus and dialogs |
| `fed-core` | Rope model, editing operations, history and file integrity |
| `fed-ui` | Visible-line painting, native input, theme and terminal rendering |
| `fed-language` | Grammar registry, incremental parsing and LSP transport |
| `fed-terminal` | PTY processes, VT100 screen and bounded scrollback |
| `fed-config` | Validated Serde settings and persistence |

The editor renders visible logical lines without copying the complete document
into a GUI text widget on each edit. Filesystem work, syntax parsing, terminal I/O,
and language services run off the UI thread. These are implementation choices,
not measured latency, memory, or startup guarantees. See the
[architecture and library evaluation](docs/architecture.md).

## Development status and roadmap

This is a functional first milestone, not a production editor release. CI is
configured for Windows, macOS and Linux; only Windows has been tested locally.

Next work:

- Soft wrapping, minimap, multicursor, independent selections in two views of one
  document. The persisted `word_wrap` field is reserved and inactive.
- Terminal text selection, mouse protocol, and more complete emulation/input modes.
- LSP range synchronization, snippets, additional edits, cancellation, formatting,
  and more language servers.
- File watching, external-change reconciliation, crash recovery and session restore.
- Faster exceptionally long single lines and background in-document search.
- Git staging/commit and an extension host. Extensions currently describes the
  module foundation; it does not install or execute extensions.
- Accessibility semantics for the custom editor, packaging, and code signing.

## Contributing

Keep changes focused and add regression coverage for editing or lifecycle changes.
Avoid flattening ropes for routine edits, blocking the UI with filesystem work,
or presenting unfinished features as complete. Run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Core benchmarks: `cargo bench -p fed-core --bench editing`. See
[docs/testing.md](docs/testing.md) for optional LSP and manual desktop checks.
Open a pull request describing the behavior change, validation, and platform limits.

## License

FED — Fast Editor :D is licensed under the **Apache License 2.0**.
See [LICENSE](LICENSE) for the complete license text.
