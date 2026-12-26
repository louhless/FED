FED

Fast Editor :D

A native Rust code editor with a timeline for unsaved edits. Compare two
versions of a file, bring back the one you want, or keep both in separate tabs.

```text
FFFFFF  EEEEEE  DDDDD
FF      EE      DD  DD
FFFFF   EEEEE   DD   DD
FF      EE      DD  DD
FF      EEEEEE  DDDDD
    Fast Editor :D
```

**Alpha 1a** · [Build from source](#build-from-source) · [Shortcuts](#keyboard-shortcuts) · [Apache 2.0](LICENSE)

[Windows installer](https://github.com/louhless/FED/releases/download/v0.1.0-alpha.1a/FED_alpha_1a.exe) · [Windows portable](https://github.com/louhless/FED/releases/download/v0.1.0-alpha.1a/FED_alpha_1a_portable.exe) · [Checksums](https://github.com/louhless/FED/releases/tag/v0.1.0-alpha.1a)

The published Windows builds predate Rewind. To try the demo, build this branch.

## Rewind

![FED comparing a broken Rust slug function with six earlier edits on a timeline](docs/images/rewind.gif)

A refactor broke a test. The title `Moon   Landing` now becomes
`moon---landing`. You remember fixing this a few minutes ago, but you
haven't committed anything yet.

```sh
cargo run --release --locked -p fed-app -- --demo
```

The demo opens a scratch tab with six edits. Use the arrow keys or drag the
timeline. **Three edits ago**, `split_whitespace()` handled the extra spaces.
Choose **Open as copy** to keep both versions, or **Restore** to bring the fix
back. One Undo returns you to the refactor.

In your own files, press **Ctrl+Shift+R** (**Cmd+Shift+R** on macOS) or choose
**Edit → Rewind edits**. Escape cancels. The timeline holds up to 512 edits per
open tab, in memory. Closing the tab clears its history. Restoring follows your
usual autosave setting.

## Screenshots

![FED editing its own Rust source on Windows](docs/images/fed-windows.png)

[Welcome screen](docs/images/fed-welcome.png) · [How to capture the demo](docs/testing.md#rewind)

These are captures of the Windows app. To switch an existing profile to the
charcoal theme, choose **View → Settings → Theme → Graphite**.

## Windows builds

There are two Windows x64 executables:

- [**FED_alpha_1a.exe**](https://github.com/louhless/FED/releases/download/v0.1.0-alpha.1a/FED_alpha_1a.exe) — the installer. Installs for your account, adds a Start
  menu shortcut, and appears in Windows Settings → Apps. No administrator access
  is needed. Uninstall from Settings; your preferences are kept.
- [**FED_alpha_1a_portable.exe**](https://github.com/louhless/FED/releases/download/v0.1.0-alpha.1a/FED_alpha_1a_portable.exe) — run it from any writable folder. It keeps
  preferences in `data/settings.toml` beside the executable. Keep the `_portable`
  suffix if you rename it, and move the `data` folder with it.

These builds are unsigned. Windows may show a SmartScreen warning. Windows 10
1809 or newer and a working OpenGL driver are required. The terminal uses ConPTY.
The Windows CI artifact **FED-Alpha-1a-Windows-x64** contains both builds and their
SHA-256 checksums when that workflow completes successfully.

To make them locally, install Rust with the MSVC toolchain, Visual Studio Build
Tools with the C++ workload and Windows SDK, and [NSIS 3](https://nsis.sourceforge.io/Download).
Then run:

```powershell
.\scripts\package-windows.ps1
```

The files are written to `dist/`. Pass `-NsisPath C:\path\to\makensis.exe` if NSIS
isn't installed in its usual location.

## What works in Alpha 1a

- Open files and folders, create buffers, Save and Save As. Tabs show unsaved
  changes, and FED asks before discarding them.
- A resizable folder explorer with expandable directories and context menus for
  creating, renaming, and moving files to the OS trash.
- Selection, clipboard, undo/redo, find and replace, go-to-line, auto indentation,
  bracket pairs, line comments, and duplicate/move lines. Split views are available.
- Tree-sitter highlighting for Rust, Python, JavaScript/JSX, TypeScript/TSX, JSON,
  TOML, HTML, CSS, Markdown blocks, C, and C++. You can change the language manually.
- A real PTY terminal with multiple sessions, scrollback, and resizing.
- Workspace search, a command palette, and Git branch/working-tree status.
- Settings for accent, theme, TTF/OTF font, font size, indentation, line numbers,
  autosave, sidebar visibility, and the main keyboard shortcuts.

FED currently edits UTF-8 files, preserving BOMs and LF/CRLF line endings. It
rejects binary files, UTF-16, and invalid UTF-8. Saving checks for external changes
and writes through a temporary file; if the file changed on disk, use Save As.
There is no crash recovery or automatic conflict merge yet.

### Rust language services

With `rust-analyzer` on PATH, open a Cargo project and choose **Rust: Start /
restart rust-analyzer** from the command palette. Diagnostics appear in Problems;
completion, hover, and go-to-definition are available through shortcuts.

```sh
rustup component add rust-analyzer rust-src
```

This is an early LSP implementation. It sends debounced full-document updates for
Rust files up to 1 MiB. Completion supports simple edits; snippets, auto-imports,
additional edits, and formatting still need work. Language services start only
when requested. Tree-sitter highlighting works without them.

## Keyboard shortcuts

`Mod` is Ctrl on Windows/Linux and Cmd on macOS.

| Action | Shortcut |
| --- | --- |
| New / open / save | Mod+N / Mod+O / Mod+S |
| Open folder / Save As | Mod+Shift+O / Mod+Shift+S |
| Close tab | Mod+W |
| Rewind edits / exit preview | Mod+Shift+R / Esc |
| Undo / redo | Mod+Z / Mod+Shift+Z, or Mod+Y |
| Copy / cut / paste | Mod+C / Mod+X / Mod+V |
| Find and replace / go to line | Mod+F / Mod+G |
| Command palette / settings | Mod+Shift+P / Mod+, |
| Toggle sidebar / terminal / split | Mod+B / Mod+` / Mod+\ |
| Indent / outdent | Tab / Shift+Tab |
| Toggle line comment | Mod+/ |
| Duplicate lines / move lines | Mod+D / Alt+Up or Alt+Down |
| Rust completion / definition / hover | Mod+Space / F12 / Mod+Shift+H |

In the terminal, Ctrl+C interrupts the shell. Ctrl+Shift+C copies the visible
screen (Cmd+C on macOS). Terminal text selection is still on the list.

## Build from source

Use **Rust 1.94 or newer**, Cargo, and a native C/C++ toolchain.

```sh
git clone https://github.com/louhless/FED.git
cd FED
cargo run -p fed-app --release
```

You can pass folders and files after `--`:

```sh
cargo run -p fed-app --release -- /path/to/project /path/to/project/src/main.rs
```

The binary is `target/release/fed` (`fed.exe` on Windows). On macOS, install Xcode
Command Line Tools with `xcode-select --install`. On Ubuntu, install:

```sh
sudo apt-get install build-essential pkg-config libx11-dev libxi-dev libxrandr-dev \
  libxcursor-dev libxinerama-dev libwayland-dev libxkbcommon-dev libgl1-mesa-dev
```

Linux file dialogs also need a working desktop portal. Windows has been exercised
locally; Linux and macOS still need native runtime testing.

## Under the hood

FED uses egui/eframe with native OpenGL rendering. The text lives in a Ropey rope,
with Tree-sitter parsing and filesystem work running in the background. Terminal
sessions use portable-pty and vt100; language services use a Tokio JSON-RPC client.

| Crate | What lives there |
| --- | --- |
| `fed-app` | Application state, workspace, menus, dialogs, background jobs |
| `fed-core` | Text model, editing, history, file loading and saving |
| `fed-ui` | Editor painting, input, themes, terminal rendering |
| `fed-language` | Grammars, incremental parsing, LSP |
| `fed-terminal` | Shell processes, PTY, terminal screen and scrollback |
| `fed-config` | Settings and persistence |

See [architecture notes](docs/architecture.md) for the library choices and current
limits. There are core benchmarks, but no published performance claims yet.

## What's next

Soft wrapping, multiple cursors, a minimap, file watching, session recovery, and
better accessibility are still missing. The `word_wrap` setting is reserved and
has no effect yet. Two views of one document currently share a selection.

The next language-service work is incremental synchronization, richer completion,
formatting, and support for more servers. The terminal needs selection and more
complete input modes. Git is read-only for now, and the Extensions section is a
foundation rather than an extension installer.

## Contributing

Found a bug? [Open an issue](https://github.com/louhless/FED/issues/new) with your OS, the steps you took, and what you expected. A small file that reproduces the problem helps.

Small, focused pull requests are welcome. For editing and file-handling changes,
include a regression test and describe how you checked the behavior. Before
opening a PR, run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

CI runs these checks on Windows, macOS, and Linux. There are also
[desktop, installer, LSP, and benchmark checks](docs/testing.md).

## License

FED — Fast Editor :D is licensed under the **Apache License 2.0**.
See [LICENSE](LICENSE).
