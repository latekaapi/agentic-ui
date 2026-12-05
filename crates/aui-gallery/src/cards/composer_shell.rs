//! `composer/shell-line` · docs/90 10.4: a draft that starts with `!` is a
//! shell line. The raised composer shows the quiet "Shell" chip in its
//! left row (Enter runs the line on this Mac; nothing goes to the agent
//! yet), and the line once run is the command card a shell line draws:
//! `$ <command>` with its output, which the person's next message carries.

use aui::composer::{composer, composer_state_rows};
use aui::protocol::{ToolBody, ToolStatus};
use aui::transcript::tool_card;
use aui_icons::Provider;
use aui_tokens::{ActiveAui, AuiStyled, TextRole};
use gpui::*;
use gpui_kit::base::input::TextareaState;
use gpui_kit::base::v_flex;

/// The sections stack 18 apart.
const GAP: f32 = 18.0;
const PLACEHOLDER: &str = "Reply, or type / for commands";

fn field(key: &'static str, text: &'static str, window: &mut Window, cx: &mut App) -> Entity<TextareaState> {
    window.use_keyed_state(key, cx, move |window, cx| {
        let mut state = composer_state_rows(PLACEHOLDER, 1, 8, window, cx);
        state.set_value(text, window, cx);
        state
    })
}

/// Builds the card content.
pub fn build(window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    let typed = field("shell-line-typed", "!git log --oneline -5", window, cx);
    let after = field("shell-line-after", "why did the last commit touch so many files?", window, cx);
    let label = |text: &'static str| div().ui(TextRole::Caption, cx).text_color(p.fg_muted).child(text);
    let ran = tool_card(
        "shell-line-card",
        "$",
        "git log --oneline -5",
        ToolStatus::Success,
        ToolBody::Shell {
            output_lines: vec![
                "4ac784c Gate 8: the bundle builds without the probe".into(),
                "5f8c11f Pin agentic-ui v0.7.22".into(),
                "845ab57 Status: Tier V seen".into(),
                "484b857 The palette tests know the search row".into(),
                "ac85c50 The pane shows this session's things".into(),
            ],
            exit_code: Some(0),
            live: false,
        },
    )
    .duration_ms(Some(40));
    v_flex()
        .w_full()
        .gap(px(GAP))
        .child(label("A draft starting with ! — the Shell chip; Enter runs it here"))
        .child(composer("shell-line-c-typed", &typed, Provider::Claude, "Opus 5").docked(true).raised(true).mode("Auto").effort("Default").can_send(true).shell(true))
        .child(label("Run: the command card; its output goes with the next message"))
        .child(ran)
        .child(composer("shell-line-c-after", &after, Provider::Claude, "Opus 5").docked(true).raised(true).mode("Auto").effort("Default").can_send(true))
        .into_any_element()
}
