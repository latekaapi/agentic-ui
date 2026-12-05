//! `aui-terminal` — the backends behind the app's terminal panes.
//!
//! [`aui::workbench`] draws the terminal dock's chrome but does no I/O. This
//! crate supplies the bytes and the grid that draws them:
//!
//! | module | what it does |
//! |---|---|
//! | [`backend`] | the [`TerminalBackend`] trait and its [`TermEvent`] stream |
//! | [`fake`] | [`FakePty`], a scripted transcript for tests and benches |
//! | `pty` | a real login shell over `portable-pty` (feature `pty`) |
//! | `grid` | `TerminalSession` and the `terminal_grid` element (feature `tui`) |
//! | `marks` | nonce-checked OSC 133 `Mark`s and `Block`s over the grid (feature `tui`) |
//! | `keys` | the pure key encoder behind the grid (feature `tui`) |
//!
//! Nothing here holds a colour or a hard-coded font size: everything visible
//! comes from `aui`, `aui-tokens`, `aui-icons` and `aui-motion`.

#![warn(missing_docs)]

pub mod backend;
pub mod fake;
#[cfg(feature = "tui")]
pub mod grid;
#[cfg(feature = "tui")]
pub mod keys;
#[cfg(feature = "tui")]
pub mod marks;
#[cfg(feature = "pty")]
pub mod pty;

pub use backend::{Readiness, TermEvent, TerminalBackend};
pub use fake::{FakePty, ScriptChunk};
#[cfg(feature = "tui")]
pub use grid::{
    encode_sgr, terminal_grid, MouseReport, SessionEvent, SessionEventProxy, SgrKind, TerminalGrid,
    TerminalGridIntent, TerminalSession,
};
#[cfg(feature = "tui")]
pub use keys::{encode, KeyInput, KeyModifiers, KeyModes, SpecialKey};
#[cfg(feature = "tui")]
pub use marks::{
    assemble_blocks, Block, BlockAuthor, Mark, MarkKind, MarkScanner, ScanSegment, TextCursor,
};
#[cfg(feature = "pty")]
pub use pty::{bash_integration, generate_nonce, login_shell, zsh_integration, Pty, PtyConfig};
