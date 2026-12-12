//! A spoken status line: text assistive technology announces when it
//! changes, drawn at no size.
//!
//! A toast, a finished turn or an approval waiting is seen at a glance and
//! never heard: a screen reader stays where the reader is. [`announcer`] is
//! gpui-kit's `LiveRegion` with no box, so the owner keeps one string (the
//! latest thing worth saying) and the window draws this once at its root.
//! Setting the same text again is silent; empty text says nothing.

use gpui::{ElementId, SharedString, Styled};
use gpui_kit::component::live_region::LiveRegion;

/// The window's polite announcer: `text` is spoken when it changes, and
/// nothing is drawn. Keep `id` stable across frames — a new id is a new
/// node, announced again.
pub fn announcer(id: impl Into<ElementId>, text: impl Into<SharedString>) -> LiveRegion {
    LiveRegion::new(id, text).absolute().size_0().overflow_hidden()
}

/// [`announcer`] that interrupts current speech: for what must be heard now
/// (an error, a turn stopped), not for routine notes.
pub fn announcer_assertive(id: impl Into<ElementId>, text: impl Into<SharedString>) -> LiveRegion {
    announcer(id, text).assertive()
}
