//! `workbench/terminal-dock` — the Stage L dock frame with its tab strip.
//!
//! [`terminal_dock`] plus [`terminal_tabs`] the way the host mounts them:
//! three tabs, the first active, the agent's tab marked with a running
//! command. The gallery runs no terminal, so the body is the dock's empty
//! state.

use aui::workbench::{terminal_dock, terminal_tabs, TermTab};
use aui_icons::Provider;
use gpui::*;

/// The dock's width: the gallery adds 20, the card pulls in by 8.
const DOCK_W: f32 = 980.0 - 24.0;
/// `.term{height:690px}` in the 980×720 card…
const DOCK_H: f32 = 690.0;
/// The card pulls in by 8 px against the gallery's 20 px card ground.
const DOCK_INSET: f32 = -8.0;

/// Builds the card content: the dock frame with three tabs over its empty
/// state.
pub fn build(_window: &mut Window, _cx: &mut App) -> AnyElement {
    let tabs = vec![
        TermTab::new("shell", "shell"),
        TermTab::new("pi", "pi").agent(Provider::Pi).busy(true),
        TermTab::new("codex", "codex").agent(Provider::Codex),
    ];
    let header = terminal_tabs("terminal-dock-tabs", tabs, 0).on_action(|action, _, _| {
        // The gallery owns no terminals; the card exists to show the frame.
        let _ = action;
    });
    let dock = terminal_dock("terminal-dock", header, None::<AnyElement>)
        .hint("\u{2318}` toggle \u{b7} agent runs in a PTY with your login")
        .on_action(|action, _, _| {
            let _ = action;
        });
    div().w(px(DOCK_W)).h(px(DOCK_H)).flex_none().m(px(DOCK_INSET)).child(dock).into_any_element()
}
