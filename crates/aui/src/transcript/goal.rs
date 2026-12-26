//! The goal pill: one line above the composer while
//! a session works toward a goal — the condition, its state, time, turns,
//! tokens, the latest check line, Pause (or Resume) and Stop. When the
//! session has acceptance criteria, they list under it with their states.
//! It shares the Workers block's look (a transcript card, hairlines, colour
//! only on the state word; a dot only while it needs you, a spinner while
//! it works — docs/95 3.2).

use std::rc::Rc;

use aui_tokens::{scale, ActiveAui, AgentState, AuiStyled, Palette, TextRole};
use gpui::{div, prelude::*, px, App, ElementId, Hsla, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{button, icon_button, record_ax_label, status_dot};
use crate::icons::IconName;
use crate::transcript::card::transcript_card;
use crate::transcript::workers::{CriterionLine, CriterionState};

/// Where a goal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalPillState {
    /// Working toward it.
    Running,
    /// The check passed.
    Met,
    /// Paused by the person or a limit.
    Paused,
    /// Stuck: needs the person.
    Blocked,
    /// Waiting for a usage limit to reset.
    UsageWait,
    /// A time or token ceiling was reached.
    BudgetReached,
}

impl GoalPillState {
    /// The state's word.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Running => "Working",
            Self::Met => "Met",
            Self::Paused => "Paused",
            Self::Blocked => "Blocked",
            Self::UsageWait => "Waiting for the usage limit",
            Self::BudgetReached => "Budget reached",
        }
    }

    fn agent_state(self) -> AgentState {
        match self {
            Self::Blocked => AgentState::Waiting,
            Self::Running | Self::UsageWait => AgentState::Running,
            _ => AgentState::Idle,
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Running => p.accent,
            Self::Met => p.success,
            Self::Paused | Self::UsageWait | Self::BudgetReached => p.warning,
            Self::Blocked => p.danger,
        }
    }
}

/// What the pill shows.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalPillModel {
    /// The goal's condition, as set.
    pub condition: SharedString,
    /// Its state.
    pub state: GoalPillState,
    /// `12m`, `1h 4m`.
    pub elapsed: SharedString,
    /// Turns spent on it.
    pub turns: u32,
    /// Tokens spent, as words (`48k`).
    pub tokens: SharedString,
    /// The latest check's line (`cargo test: 3 failing`), or why it paused.
    pub check: Option<SharedString>,
    /// What the session's workers spent together, as words
    /// (`1.2M tokens · $3.40`), when it has workers.
    pub workers: Option<SharedString>,
    /// The session's acceptance criteria, when it has any.
    pub criteria: Vec<CriterionLine>,
}

/// What the pill's buttons ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalAction {
    /// Pause a running goal.
    Pause,
    /// Resume a paused one.
    Resume,
    /// Stop pursuing it.
    Stop,
}

type Handler = Rc<dyn Fn(GoalAction, &mut Window, &mut App)>;

/// The goal pill. Build with [`goal_pill`].
#[derive(IntoElement)]
pub struct GoalPill {
    id: ElementId,
    model: GoalPillModel,
    preview: bool,
    on_action: Option<Handler>,
}

/// The pill for `model`.
pub fn goal_pill(id: impl Into<ElementId>, model: GoalPillModel) -> GoalPill {
    GoalPill { id: id.into(), preview: false, model, on_action: None }
}

impl GoalPill {
    /// Mark the feature as a preview when the host offers it on that basis.
    pub fn preview(mut self) -> Self {
        self.preview = true;
        self
    }

    /// What a button asks for.
    pub fn on_action(mut self, f: impl Fn(GoalAction, &mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }
}

/// `12m · 4 turns · 48k tokens`, then the workers' share when there are
/// workers: `· workers 1.2M tokens · $3.40`.
pub(crate) fn goal_meta(model: &GoalPillModel) -> String {
    let own = format!("{} · {} turn{} · {} tokens", model.elapsed, model.turns, if model.turns == 1 { "" } else { "s" }, model.tokens);
    match &model.workers {
        Some(workers) => format!("{own} · workers {workers}"),
        None => own,
    }
}

impl RenderOnce for GoalPill {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let m = &self.model;
        let label: SharedString = format!("Goal: {} — {}", m.condition, m.state.word()).into();
        record_ax_label(&label);
        let act = |id: &str, word: &'static str, action: GoalAction, aria: String| {
            let handler = self.on_action.clone();
            record_ax_label(&aria);
            button(ElementId::from((self.id.clone(), SharedString::from(id.to_owned()))), word).ghost().accessibility_label(aria).on_click(move |_, w, cx| {
                if let Some(h) = handler.as_ref() {
                    h(action, w, cx);
                }
            })
        };
        // Keep the condition readable beside the worker totals when the
        // check line already provides room for the tag.
        let preview = || crate::data::preview_tag((self.id.clone(), "preview"), "Goal");
        let show_body = m.check.is_some() || !m.criteria.is_empty();
        let running = matches!(m.state, GoalPillState::Running | GoalPillState::UsageWait);
        let paused = matches!(m.state, GoalPillState::Paused | GoalPillState::BudgetReached | GoalPillState::Blocked);
        let mut header = transcript_card(self.id.clone(), show_body)
            .chevron(false)
            .hover_tint(false)
            // Dots for attention only (docs/95 3.2): blocked needs you,
            // running spins, the rest is said by the state word.
            .header(match m.state {
                // Met draws no dot, and the slot stood empty.
                GoalPillState::Met => crate::icons::icon(IconName::Check).size(px(scale::SP_3)).color(p.success).into_any_element(),
                state => status_dot((self.id.clone(), "mark"), state.agent_state()).size(px(scale::SP_2)).into_any_element(),
            })
            .header(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(scale::SP_1))
                    .text_role(TextRole::Body, cx)
                    .child(div().flex_none().text_color(p.fg_muted).child("Goal:"))
                    .child(div().flex_1().min_w_0().truncate().text_color(p.ink).child(m.condition.clone())),
            )
            .children_header((self.preview && m.check.is_none()).then(preview))
            .header(div().flex_none().text_role(TextRole::Caption, cx).text_color(m.state.color(&p)).child(m.state.word()))
            .header(div().flex_none().text_role(TextRole::Caption, cx).text_color(p.ink_4).child(goal_meta(m)));
        if running {
            header = header.header(act("pause", "Pause", GoalAction::Pause, format!("Pause the goal {}", m.condition)));
        }
        if paused {
            header = header.header(act("resume", "Resume", GoalAction::Resume, format!("Resume the goal {}", m.condition)));
        }
        if m.state != GoalPillState::Met {
            header = header.header(act("stop", "Stop", GoalAction::Stop, format!("Stop the goal {}", m.condition)));
        }
        let mut body = v_flex().w_full().px(px(scale::SP_3)).py(px(scale::SP_2)).gap(px(scale::SP_1));
        if let Some(check) = &m.check {
            let line = div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(check.clone());
            body = if self.preview {
                body.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(scale::SP_2))
                        .child(line.flex_1().min_w_0())
                        .child(preview()),
                )
            } else {
                body.child(line)
            };
        }
        for (l, line) in m.criteria.iter().enumerate() {
            let color = match line.state {
                CriterionState::Met => p.success,
                CriterionState::NotMet => p.danger,
                CriterionState::NotProven | CriterionState::YourCall | CriterionState::AwaitingReview => p.warning,
                CriterionState::NotYet => p.fg_muted,
            };
            body = body.child(
                h_flex()
                    .w_full()
                    .gap(px(scale::SP_2))
                    .items_center()
                    .child(status_dot((self.id.clone(), SharedString::from(format!("mark-{l}"))), line.state.agent_state()).size(px(scale::SP_2)))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg).child(line.text.clone()))
                    .child(div().flex_none().text_role(TextRole::Caption, cx).text_color(color).child(line.state.word())),
            );
        }
        if show_body {
            header = header.body(body);
        }
        header
    }
}

/// What the offer chip's controls ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalOfferAction {
    /// Set the offered goal.
    Accept,
    /// Set nothing.
    Dismiss,
}

type OfferHandler = Rc<dyn Fn(GoalOfferAction, &mut Window, &mut App)>;

/// The one-tap chip above the composer when a message names a possible end
/// ("make the login test pass"): "Keep going until …?", which sets nothing
/// by itself. Build with [`goal_offer`].
#[derive(IntoElement)]
pub struct GoalOffer {
    id: ElementId,
    condition: SharedString,
    preview: bool,
    on_action: Option<OfferHandler>,
}

/// The chip offering `condition` as a goal.
pub fn goal_offer(id: impl Into<ElementId>, condition: impl Into<SharedString>) -> GoalOffer {
    GoalOffer { id: id.into(), preview: false, condition: condition.into(), on_action: None }
}

impl GoalOffer {
    /// Mark the feature as a preview when the host offers it on that basis.
    pub fn preview(mut self) -> Self {
        self.preview = true;
        self
    }

    /// What a control asks for.
    pub fn on_action(mut self, f: impl Fn(GoalOfferAction, &mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for GoalOffer {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let question: SharedString = format!("Keep going until {}?", self.condition).into();
        record_ax_label(&question);
        let act = |action: GoalOfferAction| {
            let handler = self.on_action.clone();
            move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                if let Some(h) = handler.as_ref() {
                    h(action, w, cx);
                }
            }
        };
        let accept_label = format!("Keep going until {} is met", self.condition);
        let dismiss_label = "Dismiss the goal offer".to_owned();
        record_ax_label(&accept_label);
        record_ax_label(&dismiss_label);
        h_flex()
            .id(self.id.clone())
            .w_full()
            .gap(px(scale::SP_2))
            .items_center()
            .px(px(scale::SP_3))
            .py(px(scale::SP_1))
            .rounded(px(scale::SP_2))
            .border_1()
            .border_color(p.line)
            .child(div().flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg).child(question))
            .children(self.preview.then(|| crate::data::preview_tag((self.id.clone(), "preview"), "Goal offer")))
            .child(
                button(ElementId::from((self.id.clone(), SharedString::from("accept"))), "Keep going")
                    .sm()
                    .accessibility_label(accept_label)
                    .on_click(act(GoalOfferAction::Accept)),
            )
            .child(
                icon_button(ElementId::from((self.id.clone(), SharedString::from("dismiss"))), IconName::X)
                    .ghost()
                    .accessibility_label(dismiss_label)
                    .on_click(act(GoalOfferAction::Dismiss)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meta_line_counts() {
        let m = GoalPillModel { condition: "tests pass".into(), state: GoalPillState::Running, elapsed: "12m".into(), turns: 1, tokens: "48k".into(), check: None, workers: None, criteria: Vec::new() };
        assert_eq!(goal_meta(&m), "12m · 1 turn · 48k tokens");
        let m = GoalPillModel { workers: Some("1.2M tokens · $3.40".into()), ..m };
        assert_eq!(goal_meta(&m), "12m · 1 turn · 48k tokens · workers 1.2M tokens · $3.40");
        assert_eq!(GoalPillState::UsageWait.word(), "Waiting for the usage limit");
    }
}
