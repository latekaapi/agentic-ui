//! `aui-terminal` — the backends behind the app's terminal panes.
//!
//! `aui::workbench` draws the terminal dock's chrome but does no I/O. This
//! crate supplies the bytes and the grid that draws them:
//!
//! | module | what it does |
//! |---|---|
//! | `backend` | the [`TerminalBackend`] trait and its [`TermEvent`] stream |
//! | `fake` | `FakePty`, a scripted transcript for tests and benches |
//! | `pty` | a real login shell over `portable-pty` (feature `pty`) |
//! | `grid` | `TerminalSession` and the `terminal_grid` element (feature `tui`) |
//! | `marks` | nonce-checked OSC 133 `Mark`s and `Block`s over the grid (feature `tui`) |
//! | `keys` | the pure key encoder behind the grid (feature `tui`) |
//! | `locks` | `LockOrRecover`, a mutex lock that survives a poisoning panic (feature `tui`) |
//!
//! Nothing here holds a colour or a hard-coded font size: everything visible
//! comes from `aui`, `aui-tokens`, `aui-icons` and `aui-motion`.

#![warn(unreachable_pub)]

#![warn(missing_docs)]

pub(crate) mod backend;
pub(crate) mod fake;
#[cfg(feature = "tui")]
pub(crate) mod grid;
#[cfg(feature = "tui")]
pub(crate) mod keys;
#[cfg(feature = "tui")]
pub(crate) mod locks;
#[cfg(feature = "tui")]
pub(crate) mod marks;
#[cfg(feature = "pty")]
pub(crate) mod pty;

pub use backend::{Readiness, TermEvent, TerminalBackend};
pub use fake::ScriptChunk;
#[cfg(feature = "tui")]
pub use grid::{
    terminal_grid, SessionEventProxy, TerminalGrid, TerminalGridIntent, TerminalSession,
};
#[cfg(feature = "tui")]
pub use marks::{
    Block, BlockAuthor, Mark, MarkKind, TextCursor,
};
#[cfg(feature = "pty")]
pub use pty::{generate_nonce, Pty, PtyChild, PtyChildKiller, PtyConfig, PtyExitStatus, PtySpawn, PtySpawner};
