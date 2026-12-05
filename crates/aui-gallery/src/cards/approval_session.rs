//! Approval · Allowed for this session: the face a "for this session" press
//! settles under (harness docs/90 2.6). Before it, that press read "Allowed
//! once", which told the person the next like command would ask again.
//!
//! The card that offers the choice (Once · This session · Deny, as Codex's
//! command lane restates it), then the two allowed faces one under the other:
//! once, and for the rest of the session.

use aui::protocol::{ApprovalChoice, ApprovalDecision, ApprovalScope, ApprovalState};
use aui::transcript::{approval_card, ApprovalCard};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::*;
use gpui_kit::base::v_flex;

const COMMAND: &str = "npm install";
const CWD: &str = "~/work/acme/checkout-flow-v2";
const REASON: &str = "Codex says: installing the test dependencies before running the suite.";

/// The three answers Codex's command card offers, in card order.
fn choices() -> Vec<ApprovalChoice> {
    let choice = |id: &str, label: &str, decision, scope| ApprovalChoice {
        id: id.into(),
        label: label.into(),
        decision,
        scope,
        rule_preview: None,
        accepts_feedback: false,
    };
    vec![
        choice("accept", "Once", ApprovalDecision::Once, ApprovalScope::ThisCommand),
        choice("accept-for-session", "This session", ApprovalDecision::ApprovedForSession, ApprovalScope::ThisSession),
        choice("decline", "Deny", ApprovalDecision::Deny, ApprovalScope::ThisCommand),
    ]
}

fn card(id: &'static str, state: ApprovalState) -> ApprovalCard {
    approval_card(id, "Bash", COMMAND, state)
        .title("Allow Codex to run this command?")
        .reason(REASON)
        .cwd(CWD)
        .choices(choices())
        .at_rest()
}

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    v_flex()
        .w_full()
        .gap(px(scale::SP_3))
        .child(card("session-pending", ApprovalState::Pending).on_choose(|_, _, _, _| {}))
        .child(card("session-once", ApprovalState::AllowedOnce { exit_code: 0, duration_ms: 4_100 }))
        .child(card("session-session", ApprovalState::AllowedForSession { exit_code: 0, duration_ms: 4_100 }))
        .child(
            div()
                .ui(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child("A This session press settles as \u{201c}Allowed for this session\u{201d}: the same quiet row as Allowed once, with words that say the like of it will not ask again until the session ends."),
        )
        .into_any_element()
}
