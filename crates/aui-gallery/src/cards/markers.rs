//! Card 30 · Markers. The four marker kinds, from
//! `design/src/cards/transcript/30-session-header.html` at 760×380.

use aui::transcript::{marker_row, HandOff};
use aui_icons::{IconName, Provider};
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette, TextRole};
use gpui::*;
use gpui_kit::base::v_flex;

/// The caps label above the markers: `margin:6px 0 4px`, collapsed into the
/// marker's 10 px below.
const CAPS2_TOP: f32 = 0.0;
const CAPS2_BOTTOM: f32 = 0.0;
/// `.ds-note{max-width:80ch}` ≈ 616 px of Geist 12 (matches the reference wrap).
const NOTE_MEASURE: f32 = 626.0;

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    v_flex()
        .w_full()
        .child(caps(p, "Marker rows", cx).mt(px(CAPS2_TOP)).mb(px(CAPS2_BOTTOM)))
        .child(marker_row("card30-mk-1").glyph(IconName::Clock, None).text("Today · 09:14 · session started · Claude Code v2.1.174"))
        .child(
            marker_row("card30-mk-2")
                .hand_off(HandOff { from: (Provider::Muse, "Muse".into()), to: (Provider::Claude, "Claude Code".into()) })
                .text("Continued in Claude Code · opus 4.6 ·")
                .link("Open the new session", |_, _, _| {}),
        )
        .child(marker_row("card30-mk-3").glyph(IconName::Refresh, None).text("Context compacted · 41k → 12k tokens ·").link("view summary", |_, _, _| {}))
        .child(marker_row("card30-mk-4").glyph(IconName::Shield, Some(p.warning)).text("Permission mode changed to").strong("Bypass").text("for this session"))
        .child(
            div()
                .mt(px(scale::SP_4))
                .max_w(px(NOTE_MEASURE))
                .ui(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child("There is no session header inside the transcript. The provider mark sits beside the worktree name in the centre header, the model and mode chips live in the composer, and facts like the CLI version or a hand-off appear once as marker rows when they change."),
        )
        .into_any_element()
}

fn caps(p: Palette, label: &'static str, cx: &App) -> Div {
    div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(label)
}
