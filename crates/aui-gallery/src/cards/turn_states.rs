//! Turn states: what a turn in progress shows at its edges (harness docs/90
//! 11.3, 11.4, 11.9). A reply whose bold run has not closed yet; a call that
//! waits on the person; a heredoc on one line in a row and in a closed card;
//! the rows a skipped and a stopped question leave.

use aui::protocol::{ToolBody, ToolStatus};
use aui::transcript::{answered_row, assistant_turn, live_activity_row, settled_question_text, tool_card, QuestionOutcome};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::*;
use gpui_kit::base::v_flex;

const HEREDOC: &str = "python3 - <<'PY'\nfrom pathlib import Path\nprint(Path('store.ts').read_text())\nPY";

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    let note = |text: &'static str| div().role_size(TextRole::Caption, cx).text_color(p.fg_muted).child(text);
    v_flex()
        .w_full()
        .gap(px(scale::SP_4))
        .child(note("A bold run still streaming draws bold, never its raw markers"))
        .child(assistant_turn("states-open-bold", "**Merge** keeps both histories. **Rebase moves your commits on").streaming(true))
        .child(note("A call waiting on the person: an empty ring, no time"))
        .child(live_activity_row("states-waiting", "Waiting to run", "npm run build 2>&1", 0, 0).running(false).waiting(true))
        .child(note("A heredoc on one line: running, then finished"))
        .child(live_activity_row("states-heredoc", "Running", HEREDOC, 2, 4_000))
        .child(
            tool_card("states-heredoc-card", "Ran", HEREDOC, ToolStatus::Success, ToolBody::Shell { output_lines: vec!["export const store = 1".into()], exit_code: None, live: true })
                .duration_ms(Some(18_100))
                .open(false),
        )
        .child(note("A question skipped, and one its turn stopped under"))
        .child(answered_row("states-skipped", Vec::new()).outcome(QuestionOutcome::Skipped).question(settled_question_text("File", "Keep the existing essay?")))
        .child(answered_row("states-stopped", Vec::new()).outcome(QuestionOutcome::Interrupted).question(settled_question_text("File", "Keep the existing essay?")))
        .into_any_element()
}
