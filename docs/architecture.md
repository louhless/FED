# Architecture

FED — Fast Editor :D is an early native desktop application, written in Rust 2024.

## UI decision

GPUI was evaluated using its [official introduction](https://www.gpui.rs/) and
[upstream README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md).
It is a compelling GPU framework, closely coupled to Zed's evolving source tree.
FED's first milestone instead uses [egui/eframe](https://github.com/emilk/egui),
which provides a packaged cross-platform window, input, clipboard, IME, and GPU
rendering integration. This is an implementation and dependency-scope decision,
not a claim that GPUI cannot support a target operating system.

eframe 0.35 is pinned because it supports the installed Rust 1.94 toolchain.
Newer 0.37 releases require Rust 1.95. The native OpenGL renderer is enabled;
there is no web frontend or embedded browser. Portability is configured in CI;
only Windows has been exercised locally so far.

## Crates and ownership

| Crate | Responsibility |
| --- | --- |
| `fed-core` | Rope text, scalar-index selections, grapheme movement, editing transactions, undo/redo, file integrity |
| `fed-ui` | Visible-line painting, keyboard/pointer/IME input, terminal cell rendering, theme |
| `fed-app` | Documents, jobs, workspace explorer, tabs, splits, menus, dialogs, lifecycle |
| `fed-language` | Grammar registry, incremental Tree-sitter state, framed JSON-RPC, Rust language services |
| `fed-terminal` | PTY lifecycle, asynchronous input/output, VT100 screen and bounded scrollback |
| `fed-config` | Serde configuration, validation, atomic persistent settings |

There are no UI dependencies in the editing core. Each document owns a rope and
up to 512 structurally shared history snapshots. Selection and saved-state IDs
are restored with undo. A separate monotonic revision invalidates background work.
Save jobs capture the rope and state ID; edits made while saving remain dirty.

## Rewind

The timeline reads the undo stack in the focused tab. Restoring pushes the
live state onto the same stack, clears redo, and restores the snapshot's
text, selection and saved-state identity. Opening a copy shares the rope but
starts a separate dirty buffer without a path. Autosave pauses for the tab
being compared and resumes when the comparison closes.

One background comparison at a time aligns current and historical rope lines
with a time-limited Myers diff. Dragging skips intermediate requests. Stale
results are discarded. The renderer draws visible rows with synchronized
scrolling. Inline comparison stops above 2 MiB or 50,000 lines per side.
Syntax colors are available up to 64 KiB per side. Lines in the preview are
truncated after 2,048 characters. Open as copy and Restore use the whole rope.

## Rendering and background work

Graphite is the default charcoal palette; Midnight remains available in settings.
The app panels, tabs, editor selection/current line, terminal background, and
dialogs use the selected palette. Accent color is stored separately. Changing
the default does not overwrite an existing user's theme or accent preference.

The editor paints visible logical lines instead of flattening the document into
a GUI text buffer. It lays out Unicode text through egui's font system and maps
expanded tabs back to scalar positions for selection and pointer input. Horizontal
and vertical scrolling, line numbers, selections, and bracket outlines are native
painting operations. Long single lines still require full line layout; this is a
known limit, as are bidirectional caret handling and complex IME behavior.

File dialogs, reads, writes, directory enumeration, workspace search, Git status,
font loading, and PTY startup run on workers. Syntax workers retain their parser
and tree, compute an edit between rope snapshots, and parse directly over rope
chunks. Queries cover the viewport plus a small margin. Debouncing and revision
checks discard stale results. Diff discovery currently scans common text prefixes
and suffixes; passing precise edit records is a future optimization. The UI wakes
on events and short edit debounce timers, with no permanent animation loop.

Search within one document currently runs synchronously over rope iterators.
Workspace search is asynchronous, literal, case-sensitive, honors ignore files,
limits input files to 2 MiB, and caps results at 1000.

## Files and safety

Only valid UTF-8 text is editable. UTF-8 BOMs and existing line-ending bytes are
preserved; inserted newlines follow the detected LF or CRLF style. Binary/UTF-16
and invalid UTF-8 files are rejected without modifying them. Saves hash the
original file, compare it before and after writing a sibling temporary file,
flush and sync that temporary file, and atomically replace the destination.
Save As uses the native overwrite dialog. There remains a small check/rename
race with unrelated external writers; no cross-process file lock is held.
Atomic replacement may change filesystem identity, hard-link relationships,
and platform-specific metadata beyond standard permissions. Directory fsync
and crash recovery journals are not implemented yet.

Explorer creation uses create-new semantics. Rename refuses existing targets.
Deletion uses the OS trash and asks first. Dirty or saving documents block rename
and deletion; open buffers are retained as unsaved documents after a trash move.
There is no watcher or external-change merge UI yet; saves detect conflicts and
request Save As. Unsaved changes are guarded on tab and window closure.

## Language services

Rust services are explicitly started through the command palette and use an
installed `rust-analyzer` from PATH. A dedicated Tokio thread owns the child,
stdin writer, frame reader, initialization, notifications, request IDs, diagnostics,
and shutdown. The frame reader runs separately so cancellation cannot consume
part of a frame. Headers and body sizes are bounded. Unsupported server requests
receive JSON-RPC errors; configuration and progress registration requests are
handled. Document positions convert scalar indices to UTF-16 code units.

Document synchronization uses debounced full-content notifications, limited to
1 MiB Rust files. Diagnostic lists, completion, explicit hover, and go-to-definition
are wired to the interface. Request IDs and document revisions protect responses
from being applied to another or modified document. Simple completion edits are
applied; snippets and additional edits are explicitly rejected. Markdown hover
content is displayed as text. LSP and Tree-sitter are independent.

## Terminal

`portable-pty` supplies ConPTY on Windows and native PTYs on Unix. Output is fed
to `vt100`, not appended to a fake command log. Workers handle reads, writes,
resizes, child shutdown, and repaint notifications. Each session has 10,000
scrollback lines. The UI renders ANSI indexed/true-color cells and the cursor.
Arrow sequences follow application-cursor mode. Basic shell input, paste, control
keys, scrolling, resizing, and multiple sessions are implemented. Terminal text
selection, full mouse protocol, OSC links, advanced input modes, and complete
terminal compatibility are future work. Ctrl+C interrupts the shell; Shift+Ctrl+C
(Cmd+C on macOS) copies the visible screen.

## Planned boundaries

Soft wrapping, minimap, multicursor, independent cursors for two views of the same
document, extension execution, Git staging/commit, file watching, and recovery
journals remain unimplemented. `word_wrap` is a reserved persisted setting and
is not offered as a working preference. Extension UI states this limitation.
