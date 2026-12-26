# Verification

## Rewind

Run `cargo run -p fed-app --release --locked -- --demo` or choose **Try Rewind
in a scratch tab** in the command palette. The current function splits on each
space. Three edits back it split on runs of whitespace.

1. Step back and forth. Cancel and check that the original still uses
   `words.split(' ')`.
2. Press Ctrl+Shift+R (Cmd+Shift+R on macOS), select three edits ago and open
   a copy. Both tabs should be editable and neither should have a file path.
3. In the original, restore the same edit. Undo once to recover the latest text.
4. Save a scratch file, make several edits and try **Last saved**. Restoring it
   should clear the dirty marker. Undo should bring it back.

To reproduce the README animation on Windows, build the release, put FFmpeg
on PATH, then run `./scripts/capture-rewind.ps1`. It captures the actual client
framebuffer at each of the six demo positions and loops them at two frames
per second. The first frame holds on the working version. Playback timing
is for reading the changes and does not measure application performance.

## Neutral UI revision, 2026-10-26

Formatting, warnings-denied Clippy, all 20 workspace tests, and the Windows release
build passed. The rebuilt NSIS installer and its install/uninstall lifecycle
checks passed. The opt-in rust-analyzer integration test was not rerun for this
visual change.

The actual app was launched with an isolated portable settings folder. Clicking
New file on the reduced welcome screen created an untitled document. Preferences
switched the running app between Graphite and Midnight, then saved Graphite to
the portable settings file. The welcome and editor screenshots were captured
from the native framebuffer; the documentation captures use a fresh settings
folder to show the defaults. No OS pointer or title bar is included.

## Local verification, 2026-10-25

On Windows with Rust 1.94.1, formatting, warnings-denied Clippy, the workspace
test suite (18 tests), and a release build completed successfully. The optional
real rust-analyzer integration test also passed, including diagnostics after
document changes, completion, hover, concrete definition locations, and shutdown.
The PTY test executes a shell command and validates its output and resized screen.

The native desktop was launched, a UTF-8 file was edited through the UI, and
Ctrl+S saved the expected contents to disk. The final release was also launched
to inspect multiple tabs, its explorer, and syntax highlighting. The screenshot
below is a capture of that release editing its own source.

![Native FED on Windows](images/fed-windows.png)

macOS and Linux runtime behavior has not yet been verified locally. CI results
must be checked separately; configuring runners is not evidence that they passed.

## Repeatable checks

Run from the repository root with Rust 1.94 or newer:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Tests cover UTF-8 and CRLF edits, combining characters and emoji, structural rope
snapshot integrity, undo/redo and saved states, pairs/indentation/comments,
line operations, replace-all, invalid/binary file rejection, BOM preservation,
atomic saves, external modification refusal, configuration round trips, all
grammar queries, incremental highlighting, JSON-RPC framing and UTF-16 positions,
VT100 interpretation, a real PTY shell round trip and resize, native editor input,
and visible-line virtualization. No desktop display is needed for these tests.

To exercise a real language server:

```sh
rustup component add rust-analyzer
cargo test -p fed-language --test rust_analyzer -- --ignored --nocapture
```

This opt-in integration test starts a real process, initializes a temporary Cargo
workspace, opens text, waits for diagnostics, requests hover/completion/definition,
sends a document change and close, then drops the client to initiate shutdown.
The regular suite does not require a language server to be installed.

Core benchmarks:

```sh
cargo bench -p fed-core --bench editing
```

Criterion measures insertion plus undo in a multi-megabyte rope and cheap rope
snapshot cloning. No speed, startup, CPU, or memory guarantees are claimed.

Manual desktop checks should cover open/save/Save As and cancel, multiple tabs,
unsaved close prompts, explorer expansion and mutations, Unicode selection,
clipboard, find/replace, go-to-line, settings persistence, horizontal scrolling,
split views, terminal interaction, and rust-analyzer error reporting. Test each
operating system before treating it as a supported release target.

## Alpha 1a packaging

On a clean Windows account, build both executables with NSIS 3 and test the
installer lifecycle:

```powershell
.\scripts\package-windows.ps1
.\scripts\test-windows-package.ps1
```

The test installs into a unique folder under `.local/package-tests`, checks the
payload hash, Start menu shortcut and Windows Apps registration, then uninstalls.
It also checks that an unrelated file in the install folder survives. It refuses
to run over an existing FED installation. The test does not require administrator
access. Portable preference paths have unit coverage in `fed-config`.

To capture the real app contents without the OS title bar or pointer:

```powershell
.\target\release\fed.exe . .\crates\fed-app\src\main.rs --screenshot .\docs\images\fed-windows.png
```

The app waits for background file loading and a short render settling interval,
requests a native framebuffer capture, writes the PNG on a worker thread, and
closes after saving it. This requires a working desktop and OpenGL driver.

## Alpha 1a local verification, 2026-10-26

Formatting, warnings-denied Clippy, all 20 workspace tests, and the Windows release
build passed. The optional real rust-analyzer test was not rerun for packaging.
NSIS 3.13 compiled the installer with warnings treated as errors. The installer
lifecycle script passed, including the executable hash, Windows Apps registration,
Start menu shortcut, and preservation of a user file during uninstall.

The portable executable was launched and its Preferences window showed
`dist/data/settings.toml`. Saving preferences through the UI created that file
beside the executable. The README image was replaced with a fresh 1320 × 860 PNG
read from the running app's framebuffer, without a pointer or Windows title bar.
Windows binaries are unsigned. CI results for these changes remain a separate
check from this local verification.
