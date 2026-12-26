//! The approval card and its resolved rows.
//!
//! Pending is the only marked state: the one card shape (`card::card_frame`),
//! its border in the warning colour at 70 %. A 16 px terminal glyph (no
//! tile), the title and its subtitle; the command on the Well; a footer of key hints,
//! a spacer, **Deny** and **Always allow** as text controls and **Allow** as
//! the one primary. Once answered the card goes quiet: a surface-less row
//! with the status glyph, the verdict, the command in mono and the result
//! faint.
//!
//! # Server-minted choices, stages and feedback
//!
//! A provider may mint its own choice list rather than the built-in
//! allow/always/deny triad, may stage one subject (a shell pipeline is decided
//! one stage at a time), and may offer a choice that takes free-text feedback
//! with the decision. All three are optional data in:
//!
//! * [`ApprovalCard::choices`] replaces the triad with the server's buttons, in
//!   the server's order, and reports the chosen [`aui_protocol::ApprovalChoice::id`]
//!   through [`ApprovalCard::on_choose`]. Digits 1–9 pick the n-th.
//! * [`ApprovalCard::stages`] draws the stage strip under the command.
//! * [`ApprovalCard::feedback_open`] plus [`ApprovalCard::feedback_slot`] reveal
//!   a field the **host** owns — the card never holds text, exactly as the
//!   composer's editor is the host's.
//! * [`ApprovalCard::resolved_by`] draws the quiet, never-actionable line a
//!   policy or judge resolution collapses to.

use std::rc::Rc;
use aui_tokens::TextRole;
use std::time::Duration;

use aui_motion::{presence, EnterExit, PresenceStyle};
use aui_protocol::{ApprovalBadges, ApprovalBodyKind, ApprovalChoice, ApprovalDecision, ApprovalStage, ApprovalState, Diff, DiffKind, DiffLine, ResolvedBy};
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette};
use gpui::{div, prelude::*, px, relative, AnyElement, App, ElementId, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{pill, spinner, PillVariant};
use crate::icons::{icon, IconName};
use crate::interact::paint::{PaintStates, StatePaint};
use crate::transcript::controls::{control, key_hints, ControlKind};
use crate::transcript::caps::one_line;
use crate::transcript::quiet_row::{quiet_status_row, status_check, status_cross, status_skipped};

/// `.ap .hd{padding:10px 12px;gap:10px}`.
const HEAD_PAD_Y: f32 = 10.0;
const HEAD_PAD_X: f32 = 12.0;
const HEAD_GAP: f32 = 10.0;
/// `.ap .cmd{margin:0 12px 10px}` — the same inset as `.ap .det`.
const BODY_INSET_X: f32 = 12.0;
const BODY_INSET_BOTTOM: f32 = 10.0;
/// The command on the Well: radius 6, 8 / 10.
const CMD_PAD_Y: f32 = 8.0;
const CMD_PAD_X: f32 = 10.0;
const CMD_LINE_HEIGHT: f32 = scale::LH_RATIO_COMMAND;
const WELL_RADIUS: f32 = 6.0;
/// The gap between a footer's controls.
const FOOT_GAP: f32 = 8.0;
/// The mono rule on the `Always allow` button: `style="opacity:.7"`.
const RULE_OPACITY: f32 = 0.7;
/// The stage strip: the same inset as the command, its own row rhythm.
const STAGE_GAP: f32 = 6.0;
const STAGE_ROW_GAP: f32 = 8.0;
const STAGE_GLYPH: f32 = 12.0;
/// A change under the subject: the lines drawn before the "more" row, and
/// the unchanged lines kept on each side of a changed one.
pub(crate) const CHANGE_FOLD: usize = 24;
const CHANGE_CONTEXT: usize = 3;
/// The badge pills in the header sit on the title's own line.
const BADGE_GAP: f32 = 6.0;
/// The host's feedback field, inset like the command block, with its own row.
const FEEDBACK_GAP: f32 = 8.0;
/// `@keyframes in{from{transform:translateY(6px)}}` — the card enter.
const CARD_RISE: f32 = 6.0;

/// The pending question when the host names none. Deliberately provider-free:
/// the host says whose command it is.
const PENDING_TITLE: &str = "Allow this command?";

/// What the person chose, handed back to the caller.
type DecideHandler = Rc<dyn Fn(ApprovalDecision, &mut Window, &mut App)>;
/// A server-minted choice was picked: its id and any feedback typed for it.
type ChooseHandler = Rc<dyn Fn(String, Option<String>, &mut Window, &mut App)>;
/// Open the feedback field for a choice, or close it.
type FeedbackToggleHandler = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// The approval card. Build with [`approval_card`].
#[derive(IntoElement)]
pub struct ApprovalCard {
    id: ElementId,
    title: SharedString,
    tool: SharedString,
    command: SharedString,
    body_kind: ApprovalBodyKind,
    subtitle: SharedString,
    reason: SharedString,
    cwd: SharedString,
    state: ApprovalState,
    rule: Option<SharedString>,
    choices: Vec<ApprovalChoice>,
    stages: Vec<ApprovalStage>,
    current_stage: Option<usize>,
    badges: ApprovalBadges,
    resolved_by: Option<ResolvedBy>,
    changes: Vec<Diff>,
    feedback: Option<SharedString>,
    feedback_open: Option<String>,
    feedback_slot: Option<AnyElement>,
    feedback_text: String,
    present: bool,
    timing: EnterExit,
    at_rest: bool,
    on_decide: Option<DecideHandler>,
    on_choose: Option<ChooseHandler>,
    on_feedback_toggle: Option<FeedbackToggleHandler>,
}

/// A permission request for `command` run through `tool`, in `state`.
///
/// The fields mirror [`aui_protocol::Block::Approval`]; the rest of them are
/// set with the builders below.
pub fn approval_card(id: impl Into<ElementId>, tool: impl Into<SharedString>, command: impl Into<SharedString>, state: ApprovalState) -> ApprovalCard {
    ApprovalCard {
        id: id.into(),
        title: PENDING_TITLE.into(),
        tool: tool.into(),
        command: command.into(),
        body_kind: ApprovalBodyKind::Command,
        subtitle: SharedString::default(),
        reason: SharedString::default(),
        cwd: SharedString::default(),
        state,
        rule: None,
        choices: Vec::new(),
        stages: Vec::new(),
        current_stage: None,
        badges: ApprovalBadges::default(),
        resolved_by: None,
        changes: Vec::new(),
        feedback: None,
        feedback_open: None,
        feedback_slot: None,
        feedback_text: String::new(),
        present: true,
        timing: EnterExit::DEFAULT,
        at_rest: false,
        on_decide: None,
        on_choose: None,
        on_feedback_toggle: None,
    }
}

impl ApprovalCard {
    /// The pending question, e.g. `"Allow Muse to run this command?"`.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    /// The server's own choice list, in the server's order.
    ///
    /// A non-empty list replaces the built-in triad: the buttons are exactly
    /// these, and [`ApprovalCard::on_choose`] reports which one was pressed.
    pub fn choices(mut self, choices: Vec<ApprovalChoice>) -> Self {
        self.choices = choices;
        self
    }

    /// The subject's stages and which one is awaiting a decision.
    ///
    /// A single-stage subject draws no strip; pass an empty vector for one.
    pub fn stages(mut self, stages: Vec<ApprovalStage>, current: Option<usize>) -> Self {
        self.stages = stages;
        self.current_stage = current;
        self
    }

    /// The header badges: a protected write, an escalation from the judge.
    pub fn badges(mut self, badges: ApprovalBadges) -> Self {
        self.badges = badges;
        self
    }

    /// Who settled the request, which is what makes a policy or judge
    /// resolution read as one and never actionable.
    pub fn resolved_by(mut self, resolved_by: Option<ResolvedBy>) -> Self {
        self.resolved_by = resolved_by;
        self
    }

    /// What a file write would change, one entry per file, drawn under the
    /// subject: the first `CHANGE_FOLD` lines, then "Show N more lines".
    pub fn changes(mut self, changes: Vec<Diff>) -> Self {
        self.changes = changes;
        self
    }

    /// The feedback that went out with a refusal, quoted on the resolved card.
    pub fn feedback(mut self, feedback: impl Into<SharedString>) -> Self {
        self.feedback = Some(feedback.into());
        self
    }

    /// Which choice's feedback field is open, by [`ApprovalChoice::id`].
    ///
    /// A choice whose [`ApprovalChoice::accepts_feedback`] is set does not fire
    /// [`ApprovalCard::on_choose`] on its first press: the host opens the field
    /// instead, and the confirming press carries the text.
    pub fn feedback_open(mut self, choice_id: Option<String>) -> Self {
        self.feedback_open = choice_id;
        self
    }

    /// The feedback field itself — the host's element, because the card never
    /// owns text. The same division as the composer's editor.
    pub fn feedback_slot(mut self, slot: impl IntoElement) -> Self {
        self.feedback_slot = Some(slot.into_any_element());
        self
    }

    /// What the open field currently holds. Data in, so that "Send" can hand it
    /// straight back through [`ApprovalCard::on_choose`] without the card ever
    /// keeping a character of it.
    pub fn feedback_text(mut self, text: impl Into<String>) -> Self {
        self.feedback_text = text.into();
        self
    }

    /// Open the feedback field for a choice (`Some(id)`) or close it (`None`).
    ///
    /// A choice that accepts feedback opens the field on its first press rather
    /// than deciding; "Cancel" closes it again.
    pub fn on_feedback_toggle(mut self, f: impl Fn(Option<String>, &mut Window, &mut App) + 'static) -> Self {
        self.on_feedback_toggle = Some(Rc::new(f));
        self
    }

    /// A server-minted choice was pressed: its id, and the feedback typed for
    /// it when the open field was confirmed.
    pub fn on_choose(mut self, f: impl Fn(String, Option<String>, &mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Rc::new(f));
        self
    }

    /// How the subject body renders: `$ ` prompt for commands, plain path
    /// for file writes/edits, plain otherwise. Defaults to
    /// [`ApprovalBodyKind::Command`], which is what every block written
    /// before the kind existed already is; mirrors
    /// [`aui_protocol::Block::Approval::body_kind`].
    pub fn body_kind(mut self, kind: ApprovalBodyKind) -> Self {
        self.body_kind = kind;
        self
    }

    /// The line under the title: who wants what, where ("Muse wants to run
    /// a shell command in acme-web"). Without one the card says where it
    /// runs, from [`ApprovalCard::cwd`].
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    /// Why the agent wants it, in its own words: the subtitle when the host
    /// names none.
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = reason.into();
        self
    }

    /// The directory the command would run in.
    pub fn cwd(mut self, cwd: impl Into<SharedString>) -> Self {
        self.cwd = cwd.into();
        self
    }

    /// The rule an "always allow" would remember, spelled out on the button.
    pub fn rule(mut self, rule: impl Into<SharedString>) -> Self {
        self.rule = Some(rule.into());
        self
    }

    /// Whether the card is on screen; `false` plays the exit.
    #[expect(dead_code)]
    pub(crate) fn present(mut self, present: bool) -> Self {
        self.present = present;
        self
    }

    /// Skips the enter: the card and its buttons are drawn at rest on the
    /// first frame (parity captures, restored transcripts).
    pub fn at_rest(mut self) -> Self {
        self.timing.enter = Duration::ZERO;
        self.at_rest = true;
        self
    }

    /// The person pressed `Deny`, `Always allow` or `Allow once`.
    pub fn on_decide(mut self, f: impl Fn(ApprovalDecision, &mut Window, &mut App) + 'static) -> Self {
        self.on_decide = Some(Rc::new(f));
        self
    }
}

impl ApprovalCard {
    /// The footer for a server-minted choice list: the server's choices as
    /// text controls, the approving one primary, in [`drawn_order`].
    ///
    /// A choice's rule preview (the rule "Always here" would install, Muse's
    /// "Always allow in this workspace: echo ...") is one quiet mono line
    /// between the command and the buttons, named after its button and cut
    /// with an ellipsis where it runs out of room — never inside its button:
    /// there it made the row wrap at Large text, and Deny landed on a line of
    /// its own. The row of
    /// buttons still wraps rather than clipping one, at a width too narrow
    /// for its labels alone.
    fn choices_row(self, id: ElementId, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let count = self.choices.len();
        let primary = self.choices.iter().position(|c| matches!(c.decision, ApprovalDecision::Once | ApprovalDecision::ApprovedForSession));
        // ⏎ takes the approving choice where there is one; the digits pick
        // any.
        let hints = match primary {
            Some(_) => "↩ allow · esc deny".to_owned(),
            None if count > 1 => format!("1–{} choose · esc deny", count.min(9)),
            None => "1 choose · esc deny".to_owned(),
        };
        let mut buttons: Vec<AnyElement> = Vec::new();
        for index in drawn_order(&self.choices) {
            let choice = &self.choices[index];
            let kind = if Some(index) == primary { ControlKind::Primary } else { ControlKind::Text };
            let mut b = control((id.clone(), SharedString::from(format!("choice-{index}"))), choice.label.clone(), kind, &p, cx)
                .debug_selector(|| format!("approval-choice-{index}"));
            let choice_id = choice.id.clone();
            let opens_field = choice.accepts_feedback && self.feedback_open.as_deref() != Some(choice.id.as_str());
            if opens_field {
                if let Some(on_toggle) = self.on_feedback_toggle.clone() {
                    b = b.on_click(move |_, w, cx| on_toggle(Some(choice_id.clone()), w, cx));
                }
            } else if let Some(on_choose) = self.on_choose.clone() {
                let feedback = self.feedback_text.clone();
                let carries = choice.accepts_feedback;
                b = b.on_click(move |_, w, cx| on_choose(choice_id.clone(), carries.then(|| feedback.clone()), w, cx));
            }
            buttons.push(b.into_any_element());
        }
        // The rule a policy amendment would install, spelled out in the mono
        // face — unless the label already is that rule.
        let rule = self.choices.iter().find_map(|choice| choice.rule_preview.clone().filter(|rule| *rule != choice.label).map(|rule| (choice.label.clone(), rule)));
        let hints = key_hints(hints, &p, cx);
        let row = move |frame: gpui::Div| frame.flex_wrap().child(hints).child(div().flex_1().min_w(px(0.0))).children(buttons);
        match rule {
            None => row(footer(&p)).into_any_element(),
            Some((button, rule)) => footer(&p)
                .flex_col()
                .items_start()
                .gap(px(scale::SP_2))
                .child(
                    div()
                        .debug_selector(|| "approval-rule".into())
                        .max_w_full()
                        .min_w(px(0.0))
                        .truncate()
                        .mono(TextRole::Caption, cx)
                        .text_color(p.fg_muted)
                        .child(SharedString::from(format!("{button}: {rule}"))),
                )
                .child(row(h_flex().w_full().items_center().gap(px(FOOT_GAP))))
                .into_any_element(),
        }
    }
}

/// The card's footer row (`card::card_footer`).
fn footer(p: &Palette) -> gpui::Div {
    crate::transcript::card::card_footer(p)
}

/// The quiet headline a resolution nobody was asked for collapses to.
fn resolution_title(by: ResolvedBy, allowed: bool) -> &'static str {
    match (by, allowed) {
        (ResolvedBy::Policy, true) => "Allowed by policy",
        (ResolvedBy::Policy, false) => "Denied by policy",
        (ResolvedBy::LlmJudge, true) => "Allowed by the approval judge",
        (ResolvedBy::LlmJudge, false) => "Denied by the approval judge",
        (ResolvedBy::User, true) => "Allowed",
        (ResolvedBy::User, false) => "Denied",
    }
}

/// `8_200` → `8.2 s`, the way the resolved row spells a duration.
/// The verdict of a request the agent abandoned undecided: "Not run", plus
/// the host's reason when it gave one ("Not run — Codex stopped").
fn cancelled_verdict(reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(reason) => format!("Not run — {reason}"),
        None => "Not run".to_string(),
    }
}

impl RenderOnce for ApprovalCard {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        if self.state != ApprovalState::Pending {
            return self.resolved_row(cx).into_any_element();
        }

        let sample = presence((id.clone(), "presence"), self.present, self.timing, window, cx);
        let style = PresenceStyle::fade_rise(sample, CARD_RISE);

        // Header: the glyph, the title (with any badges) over its subtitle.
        let mut title_line = h_flex()
            .w_full()
            .items_center()
            .gap(px(BADGE_GAP))
            .child(div().flex_none().ui(TextRole::Body, cx).semibold().text_color(p.ink).child(self.title.clone()));
        if self.badges.protected_write {
            title_line = title_line.child(pill("Protected write").variant(PillVariant::Warning));
        }
        if self.badges.judge_escalated {
            title_line = title_line.child(pill("Judge escalated").variant(PillVariant::Warning));
        }
        let subtitle: SharedString = if !self.subtitle.is_empty() {
            self.subtitle.clone()
        } else if !self.reason.is_empty() {
            self.reason.clone()
        } else if !self.cwd.is_empty() {
            format!("Runs in {}", self.cwd).into()
        } else {
            self.tool.clone()
        };
        let header = h_flex()
            .w_full()
            .items_center()
            .gap(px(HEAD_GAP))
            .px(px(HEAD_PAD_X))
            .py(px(HEAD_PAD_Y))
            .child(crate::transcript::card::card_icon(if self.body_kind == ApprovalBodyKind::FileWrite { IconName::Edit } else { IconName::Terminal }, p.fg_muted))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(title_line)
                    .when(!subtitle.is_empty(), |d| d.child(div().w_full().ui(TextRole::Caption, cx).text_color(p.fg_muted).child(subtitle))),
            );

        // Give the decision its subject before the screen reader reaches the individual choices.
        let mut label = format!("{}: {}", self.title, self.command);
        if !self.cwd.is_empty() {
            let folder = std::path::Path::new(self.cwd.as_ref()).file_name().and_then(|name| name.to_str()).unwrap_or(&self.cwd);
            label.push_str(" in ");
            label.push_str(folder);
        }
        crate::data::record_ax_label(&label);
        let mut card = crate::transcript::card::card_frame((id.clone(), "card"), Some(p.warning), &p)
            .role(gpui::Role::Group)
            .aria_label(label)
            .relative()
            .top(style.offset_y)
            .opacity(style.opacity)
            .child(header);

        // The subject on the Well: a command or a file path in mono, anything
        // else in the UI face. A change shows its lines in that same Well,
        // under the path: a box for each read as boxes in boxes.
        let subject = div()
            .mx(px(BODY_INSET_X))
            .mb(px(BODY_INSET_BOTTOM))
            .px(px(CMD_PAD_X))
            .py(px(CMD_PAD_Y))
            .rounded(px(WELL_RADIUS))
            .bg(p.well)
            .line_height(relative(CMD_LINE_HEIGHT))
            .text_color(p.ink)
            .child(self.command.clone());
        let subject = match self.body_kind {
            ApprovalBodyKind::Command | ApprovalBodyKind::FileWrite => subject.font_family(scale::FONT_MONO).role_size(TextRole::Caption, cx),
            ApprovalBodyKind::Other => subject.ui(TextRole::Caption, cx),
        };
        card = if self.changes.is_empty() {
            card.child(subject)
        } else {
            card.child(changes_block(&id, &self.command, &self.changes, &p, window, cx))
        };

        // The stage strip: a pipeline is decided one stage at a time, so the
        // card says which stage this decision is for. One stage needs no strip.
        if self.stages.len() > 1 {
            let total = self.stages.first().map(|s| s.total).unwrap_or(self.stages.len() as u32);
            let position = self.current_stage.and_then(|index| self.stages.get(index)).map(|s| s.position).unwrap_or(1);
            let mut strip = v_flex()
                .mx(px(BODY_INSET_X))
                .mb(px(BODY_INSET_BOTTOM))
                .gap(px(STAGE_GAP))
                .child(div().flex_none().ui(TextRole::Caption, cx).text_color(p.fg_muted).child(format!("Stage {position} of {total}")));
            for (index, stage) in self.stages.iter().enumerate() {
                let current = self.current_stage == Some(index);
                let ink = if stage.resolved {
                    p.ink_4
                } else if current {
                    p.ink
                } else {
                    p.fg_muted
                };
                let mut row = h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(STAGE_ROW_GAP))
                    .mono(TextRole::Caption, cx)
                    .text_color(ink)
                    .child(div().flex_none().size(px(STAGE_GLYPH)).children(stage.resolved.then(|| icon(IconName::Check).size(px(STAGE_GLYPH)).color(p.success))))
                    .child(div().flex_1().min_w(px(0.0)).child(stage.argv.join(" ")));
                if !stage.argv_complete {
                    row = row.child(div().flex_none().ui(TextRole::Caption, cx).text_color(p.warning).child("(partial parse)"));
                }
                strip = strip.child(row);
            }
            card = card.child(strip);
        }

        // The feedback field the host owns, revealed by a choice that takes one.
        let open_choice = self.feedback_open.clone().filter(|id| self.choices.iter().any(|c| &c.id == id && c.accepts_feedback));
        if let (Some(choice_id), Some(slot)) = (open_choice.clone(), self.feedback_slot.take()) {
            let mut send = control((id.clone(), "feedback-send"), "Send", ControlKind::Primary, &p, cx);
            let mut cancel = control((id.clone(), "feedback-cancel"), "Cancel", ControlKind::Text, &p, cx);
            if let Some(on_choose) = self.on_choose.clone() {
                let confirm = choice_id.clone();
                let text = self.feedback_text.clone();
                send = send.on_click(move |_, w, cx| on_choose(confirm.clone(), Some(text.clone()), w, cx));
            }
            if let Some(on_toggle) = self.on_feedback_toggle.clone() {
                cancel = cancel.on_click(move |_, w, cx| on_toggle(None, w, cx));
            }
            card = card.child(
                v_flex()
                    .mx(px(BODY_INSET_X))
                    .mb(px(BODY_INSET_BOTTOM))
                    .gap(px(FEEDBACK_GAP))
                    .child(div().w_full().child(slot))
                    .child(h_flex().w_full().items_center().gap(px(FOOT_GAP)).child(div().flex_1()).child(cancel).child(send)),
            );
        }

        if !self.choices.is_empty() {
            return card.child(self.choices_row(id, cx)).into_any_element();
        }

        // The built-in footer: hints, spacer, Deny · Always allow as text
        // controls, Allow the one primary.
        let mut deny = control((id.clone(), "deny"), "Deny", ControlKind::Text, &p, cx).debug_selector(|| "approval-deny".to_owned());
        let mut always = control((id.clone(), "always"), "Always allow", ControlKind::Text, &p, cx).debug_selector(|| "approval-always".to_owned());
        if let Some(rule) = self.rule.clone() {
            always = always.child(div().font_family(scale::FONT_MONO).opacity(RULE_OPACITY).child(rule));
        }
        let mut allow = control((id.clone(), "once"), "Allow", ControlKind::Primary, &p, cx).aria_label("Allow once").debug_selector(|| "approval-once".to_owned());
        crate::data::record_ax_label("Allow once");
        if let Some(on_decide) = self.on_decide.clone() {
            let (d, a, o) = (on_decide.clone(), on_decide.clone(), on_decide);
            deny = deny.on_click(move |_, w, cx| d(ApprovalDecision::Deny, w, cx));
            always = always.on_click(move |_, w, cx| a(ApprovalDecision::Always, w, cx));
            allow = allow.on_click(move |_, w, cx| o(ApprovalDecision::Once, w, cx));
        }
        card.child(
            footer(&p)
                .child(key_hints("↩ allow · esc deny", &p, cx))
                .child(div().flex_1().min_w(px(0.0)))
                .child(deny)
                .child(always)
                .child(allow),
        )
        .into_any_element()
    }
}

/// The order every approval's buttons stand in, whoever minted them: what
/// refuses on the far left, what approves this once on the far right, the
/// rest between them in their own order. The built-in footer drew it that
/// way and a server's list drew the reverse, so "the rightmost approves"
/// landed on Deny. A list with nothing to approve keeps its own order: its
/// hint counts the choices off by number.
fn drawn_order(choices: &[ApprovalChoice]) -> Vec<usize> {
    let approves = |c: &ApprovalChoice| matches!(c.decision, ApprovalDecision::Once | ApprovalDecision::ApprovedForSession);
    let mut order: Vec<usize> = (0..choices.len()).collect();
    let Some(primary) = choices.iter().position(approves) else { return order };
    order.sort_by_key(|&i| match choices[i].decision {
        _ if i == primary => 2,
        ApprovalDecision::Deny | ApprovalDecision::DeniedPolicyAmendment => 0,
        _ => 1,
    });
    order
}

/// One drawn row of a pending change.
#[derive(Clone, Debug, PartialEq)]
enum ChangeRow {
    /// Whose lines follow, when the request touches several files.
    File(String),
    Line(DiffLine),
    /// A run of unchanged lines left out.
    Skipped(usize),
}

/// The change as drawn: every changed line with its near context, the rest
/// of the unchanged lines counted.
fn change_rows(changes: &[Diff]) -> Vec<ChangeRow> {
    let mut rows = Vec::new();
    for diff in changes {
        if changes.len() > 1 {
            rows.push(ChangeRow::File(diff.path.clone()));
        }
        for hunk in &diff.hunks {
            let changed: Vec<usize> = hunk.lines.iter().enumerate().filter(|(_, l)| l.kind != DiffKind::Context).map(|(i, _)| i).collect();
            let mut skipped = 0;
            for (i, line) in hunk.lines.iter().enumerate() {
                let after = changed.partition_point(|&c| c < i);
                let near = [after.checked_sub(1), Some(after)].into_iter().flatten().filter_map(|k| changed.get(k)).any(|&c| c.abs_diff(i) <= CHANGE_CONTEXT);
                if !near {
                    skipped += 1;
                    continue;
                }
                if skipped > 0 {
                    rows.push(ChangeRow::Skipped(std::mem::take(&mut skipped)));
                }
                rows.push(ChangeRow::Line(line.clone()));
            }
            if skipped > 0 {
                rows.push(ChangeRow::Skipped(skipped));
            }
        }
    }
    rows
}

/// The change on the Well, under what it is a change to: whole lines, wrapped, so nothing being approved
/// is cut off at the card's edge.
fn changes_block(id: &ElementId, subject: &SharedString, changes: &[Diff], p: &Palette, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let open = window.use_keyed_state((id.clone(), "change-open"), cx, |_, _| false);
    let rows = change_rows(changes);
    let hidden = if *open.read(cx) { 0 } else { rows.len().saturating_sub(CHANGE_FOLD) };
    let mut block = v_flex()
        .mx(px(BODY_INSET_X))
        .mb(px(BODY_INSET_BOTTOM))
        .py(px(CMD_PAD_Y))
        .rounded(px(WELL_RADIUS))
        .overflow_hidden()
        .bg(p.well)
        .mono(TextRole::Caption, cx)
        .line_height(relative(CMD_LINE_HEIGHT))
        .text_color(p.ink)
        .child(div().w_full().px(px(CMD_PAD_X)).pb(px(STAGE_GAP)).child(subject.clone()));
    for row in &rows[..rows.len() - hidden] {
        let line = h_flex().w_full().items_start().gap(px(STAGE_ROW_GAP)).px(px(CMD_PAD_X));
        block = block.child(match row {
            ChangeRow::File(path) => line.text_color(p.fg_muted).child(div().flex_1().min_w(px(0.0)).child(path.clone())),
            ChangeRow::Skipped(n) => line.text_color(p.ink_4).child(if *n == 1 { "1 unchanged line".to_owned() } else { format!("{n} unchanged lines") }),
            ChangeRow::Line(diff) => {
                let (sign, line) = match diff.kind {
                    DiffKind::Add => ("+", line.bg(p.diff_add)),
                    DiffKind::Del => ("\u{2212}", line.bg(p.diff_del)),
                    DiffKind::Context => (" ", line),
                };
                line.child(div().flex_none().w(px(STAGE_GLYPH)).text_color(p.fg_muted).child(sign)).child(div().flex_1().min_w(px(0.0)).child(diff.text.clone()))
            }
        });
    }
    if hidden > 0 {
        let label = if hidden == 1 { "Show 1 more line".to_owned() } else { format!("Show {hidden} more lines") };
        crate::data::record_ax_label(&label);
        block = block.child(
            h_flex()
                .id((id.clone(), "change-more"))
                .w_full()
                .pt(px(STAGE_GAP))
                .px(px(CMD_PAD_X))
                .gap(px(STAGE_GAP))
                .ui(TextRole::Caption, cx)
                .paint_states(StatePaint::new().tint(false).ink(p.fg_muted, p.ink), p)
                .cursor_pointer()
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .on_click(move |_, _, cx| open.update(cx, |open, cx| {
                    *open = true;
                    cx.notify();
                }))
                .child(icon(IconName::ChevronDown).size(px(STAGE_GLYPH)))
                .child(label),
        );
    }
    block
}

/// The verdict a person's own allow settles under: "Allowed once", or
/// "Allowed for this session" when they pressed a for-this-session choice
/// (that press used to read "Allowed once", which promised the
/// next like command would ask again).
fn allowed_verdict(state: &ApprovalState) -> &'static str {
    match state {
        ApprovalState::AllowedForSession { .. } => "Allowed for this session",
        _ => "Allowed once",
    }
}

/// What an allowed call's row ends with: how long it took, and for a command
/// how it exited (a tool or a file write has no exit code).
fn allowed_tail(kind: ApprovalBodyKind, exit_code: i32, duration_ms: u64) -> String {
    match kind {
        ApprovalBodyKind::Command => format!("· exit {exit_code} · {}", super::tool_card::format_duration(duration_ms)),
        ApprovalBodyKind::FileWrite | ApprovalBodyKind::Other => format!("· {}", super::tool_card::format_duration(duration_ms)),
    }
}

impl ApprovalCard {
    /// The quiet row an answered request leaves: the status
    /// glyph, the verdict, the command in mono, the result faint. Not
    /// clickable.
    fn resolved_row(self, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let policy = matches!(self.resolved_by, Some(ResolvedBy::Policy | ResolvedBy::LlmJudge));
        let (glyph, verdict, tail): (AnyElement, SharedString, Option<String>) = match &self.state {
            ApprovalState::Approving => (spinner((id.clone(), "spinner")).size(px(12.0)).fluid(cx).into_any_element(), "Allowed, running…".into(), None),
            ApprovalState::AllowedOnce { exit_code, duration_ms } => (
                status_check(p.success).into_any_element(),
                if policy { resolution_title(self.resolved_by.unwrap_or(ResolvedBy::User), true).into() } else { allowed_verdict(&self.state).into() },
                Some(allowed_tail(self.body_kind, *exit_code, *duration_ms)),
            ),
            ApprovalState::AllowedForSession { exit_code, duration_ms } => (
                status_check(p.success).into_any_element(),
                allowed_verdict(&self.state).into(),
                Some(allowed_tail(self.body_kind, *exit_code, *duration_ms)),
            ),
            ApprovalState::Denied => (
                status_cross(p.danger).into_any_element(),
                if policy { resolution_title(self.resolved_by.unwrap_or(ResolvedBy::User), false).into() } else { "Denied".into() },
                self.feedback.as_ref().map(|f| format!("· “{f}”")),
            ),
            ApprovalState::AutoDenied { rule } => (status_cross(p.danger).into_any_element(), "Denied by rule".into(), Some(format!("· {rule}"))),
            ApprovalState::AutoAllowed { rule } => (status_check(p.success).into_any_element(), "Allowed by rule".into(), Some(format!("· {rule}"))),
            ApprovalState::Cancelled { reason } => (
                status_skipped(p.fg_muted).into_any_element(),
                cancelled_verdict(reason.as_deref()).into(),
                None,
            ),
            ApprovalState::Pending => unreachable!("a pending card is not a row"),
        };
        let mut row = quiet_status_row(id, glyph)
            .part(div().flex_none().child(verdict))
            .part(div().min_w(px(0.0)).truncate().mono(TextRole::Caption, cx).child(one_line(&self.command)));
        if let Some(tail) = tail {
            row = row.part(div().flex_none().mono(TextRole::Caption, cx).text_color(p.ink_4).child(tail));
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::{allowed_verdict, cancelled_verdict, change_rows, ChangeRow};
    use aui_protocol::{ApprovalState, Diff, DiffKind, DiffLine, Hunk};

    #[test]
    fn a_change_shows_its_lines_and_counts_the_far_ones() {
        let line = |kind, n: u32| DiffLine { kind, old_no: None, new_no: None, text: n.to_string() };
        let mut lines: Vec<DiffLine> = (0..10).map(|n| line(DiffKind::Context, n)).collect();
        lines.push(line(DiffKind::Add, 10));
        let diff = |path: &str| Diff { path: path.into(), hunks: vec![Hunk { header: String::new(), lines: lines.clone() }], added: 1, removed: 0 };
        let rows = change_rows(&[diff("a.rs")]);
        assert_eq!(rows[0], ChangeRow::Skipped(7));
        assert_eq!(rows.len(), 5, "three near lines and the added one: {rows:?}");
        assert!(matches!(&rows[4], ChangeRow::Line(line) if line.kind == DiffKind::Add));
        let two = change_rows(&[diff("a.rs"), diff("b.rs")]);
        assert_eq!((&two[0], &two[6]), (&ChangeRow::File("a.rs".into()), &ChangeRow::File("b.rs".into())), "several files are named");
    }

    #[test]
    fn an_allow_for_the_session_says_so() {
        assert_eq!(allowed_verdict(&ApprovalState::AllowedForSession { exit_code: 0, duration_ms: 1 }), "Allowed for this session");
        assert_eq!(allowed_verdict(&ApprovalState::AllowedOnce { exit_code: 0, duration_ms: 1 }), "Allowed once");
    }

    #[test]
    fn a_cancelled_request_reads_not_run_with_its_reason() {
        assert_eq!(cancelled_verdict(Some("Codex stopped")), "Not run — Codex stopped");
        assert_eq!(cancelled_verdict(Some("  ")), "Not run");
        assert_eq!(cancelled_verdict(None), "Not run");
    }
}
