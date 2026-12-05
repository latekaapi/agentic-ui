//! Lines and nesting (harness docs/90 7.4, 7.11): what a person pasted and
//! what a model answered keep their shape. A single newline is a line break
//! (the person's pasted table, the model's limerick), a sub-list indented
//! two spaces under its item draws nested, and a message longer than
//! sixteen lines clamps to twelve with "Show all · N lines".

use aui::transcript::{assistant_turn, user_turn};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::*;
use gpui_kit::base::v_flex;

/// A tab-separated table, pasted: one line per row.
const PASTED_TABLE: &str = "Country\tCapital\tPopulation\nChina\tBeijing\t1.41 bn\nIndia\tNew Delhi\t1.43 bn\nJapan\tTokyo\t124 m";

/// A limerick: five lines, single newlines between them.
const LIMERICK: &str = "A cat who wrote code in the night\nWould test every function in sight;\nShe would purr at a pass,\nHiss at errors en masse,\nAnd ship only once it was right.";

/// Codex's bullet answer with 2-space sub-items (F-103), and a numbered
/// list with a 3-space sub-list.
const NESTED: &str = "- **Introduction**\n  - Streets are busy at dawn\n  - Markets open by seven\n- **Body**\n  - The river walk\n    - best before noon\n\n1. Book the train\n   - the 08:10 is quickest\n2. Pack light";

/// A long message: twenty-four numbered lines.
fn long_text() -> String {
    (1..=24).map(|n| format!("Step {n}: check the fixture for case {n} and note the result")).collect::<Vec<_>>().join("\n")
}

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    v_flex()
        .w_full()
        .gap(px(scale::SP_4))
        .child(user_turn("lines-pasted-table", PASTED_TABLE))
        .child(assistant_turn("lines-limerick", LIMERICK))
        .child(assistant_turn("lines-nested", NESTED))
        .child(user_turn("lines-long", long_text()))
        .child(
            div()
                .ui(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child("A single newline is a line break in a person's message and in an answer; a sub-list indented under its item draws nested with its own marker; a message over sixteen lines clamps to twelve with Show all."),
        )
        .into_any_element()
}
