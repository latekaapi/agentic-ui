//! Orchestration's transcript surfaces: the Workers
//! block pinned at the foot of a lead's transcript, and the per-criterion
//! summary card a lead's work ends with.
//!
//! Flat: one card, hairlines between rows, colour only on the
//! state word and dot. Every control carries a role and a label.

use std::rc::Rc;

use aui_tokens::{scale, ActiveAui, AgentState, AuiStyled, Palette, TextRole};
use gpui::{div, prelude::*, px, App, ElementId, Hsla, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarMode};

use crate::data::{icon_button, record_ax_label, status_dot};
use crate::icons::IconName;
use crate::transcript::card::transcript_card;

/// The columns after the title, so the rows line up: the longest provider
/// name shown whole, `Finished, not checked`, and `12h 59m`.
const PROVIDER_W: f32 = 88.0;
const STATE_W: f32 = 132.0;
const ELAPSED_W: f32 = 52.0;

/// Where a worker's task stands, as the block words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    /// Its `after` tasks have not passed.
    Waiting,
    /// The worker is opening.
    Starting,
    /// The worker is working.
    Running,
    /// Baaz runs the check.
    Checking,
    /// The check passed.
    Passed,
    /// A review that found the work may go in.
    Accepted,
    /// A review that holds the work: finished, and never a pass.
    Held,
    /// It finished, and nothing proved any of its criteria: neither passed
    /// nor failed, so it never reads as a verdict it did not get.
    Unchecked,
    /// The check failed after the fix-up.
    Failed,
    /// Waiting on the person.
    NeedsYou,
    /// Stopped by the lead or the person.
    Stopped,
    /// Merged.
    Landed,
}

impl WorkerState {
    /// The state's word.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Starting => "Starting",
            Self::Running => "Working",
            Self::Checking => "Checking",
            Self::Passed => "Passed",
            Self::Accepted => "Accepted",
            Self::Held => "Hold",
            Self::Unchecked => "Finished, not checked",
            Self::Failed => "Failed",
            Self::NeedsYou => "Needs you",
            Self::Stopped => "Stopped",
            Self::Landed => "Landed",
        }
    }

    /// Done with: nothing more happens without someone.
    pub fn settled(self) -> bool {
        matches!(self, Self::Passed | Self::Accepted | Self::Held | Self::Unchecked | Self::Failed | Self::NeedsYou | Self::Stopped | Self::Landed)
    }

    /// Where a row in this state stands in the list: what needs someone,
    /// then what works, then what is done with.
    fn rank(self) -> u8 {
        match self {
            Self::NeedsYou => 0,
            Self::Failed | Self::Held => 1,
            Self::Running | Self::Checking | Self::Starting => 2,
            Self::Waiting => 3,
            Self::Unchecked => 4,
            Self::Passed | Self::Accepted => 5,
            Self::Stopped => 6,
            Self::Landed => 7,
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Passed | Self::Accepted | Self::Landed => p.success,
            Self::Failed | Self::Held => p.danger,
            Self::NeedsYou => p.warning,
            Self::Running | Self::Checking | Self::Starting => p.accent,
            Self::Waiting | Self::Stopped | Self::Unchecked => p.fg_muted,
        }
    }
}

/// One worker's row.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerRow {
    /// The worker's session id: what the row's actions report.
    pub id: SharedString,
    /// The task's title.
    pub title: SharedString,
    /// The provider's name ("Codex").
    pub provider: SharedString,
    /// Where its task stands.
    pub state: WorkerState,
    /// `4m`, `1h 2m`.
    /// How long it has run.
    pub elapsed: SharedString,
    /// A row that folds several tasks (a finished chain): each one's state.
    /// Empty for a row that is one task, whose state is [`state`](Self::state).
    pub tasks: Vec<WorkerState>,
}

impl WorkerRow {
    /// The states of the tasks this row stands for.
    fn states(&self) -> &[WorkerState] {
        if self.tasks.is_empty() { std::slice::from_ref(&self.state) } else { &self.tasks }
    }
}

/// What a row's controls ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkersAction {
    /// Open the worker beside this session (the right pane).
    OpenBeside(SharedString),
    /// The block's header: fold or unfold it.
    Toggle,
}

type Handler = Rc<dyn Fn(WorkersAction, &mut Window, &mut App)>;

/// The Workers block. Build with [`workers_block`].
#[derive(IntoElement)]
pub struct WorkersBlock {
    id: ElementId,
    rows: Vec<WorkerRow>,
    preview: bool,
    open: bool,
    max_rows: Option<usize>,
    cost: Option<SharedString>,
    on_action: Option<Handler>,
}

/// The block over `rows`; `open` false folds it to its one header line
/// (what it does by itself once every worker has settled).
pub fn workers_block(id: impl Into<ElementId>, rows: Vec<WorkerRow>, open: bool) -> WorkersBlock {
    WorkersBlock { id: id.into(), preview: false, rows, open, max_rows: None, cost: None, on_action: None }
}

impl WorkersBlock {
    /// Mark the feature as a preview when the host offers it on that basis.
    pub fn preview(mut self) -> Self {
        self.preview = true;
        self
    }

    /// Show at most `rows` rows at once: the list scrolls under its header,
    /// always a whole number of rows tall, with its bar standing.
    pub fn max_rows(mut self, rows: usize) -> Self {
        self.max_rows = Some(rows.max(1));
        self
    }

    /// What the workers spent together, as words (`1.2M tokens · $3.40`):
    /// after the header's count of states, folded or open.
    pub fn cost(mut self, words: impl Into<SharedString>) -> Self {
        self.cost = Some(words.into());
        self
    }

    /// What a control asks for.
    pub fn on_action(mut self, f: impl Fn(WorkersAction, &mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }
}

/// `2 working · 1 passed`: the header's count of each state present, over
/// the tasks, not the rows a finished chain folds to. What needs someone and
/// what works comes first, so a narrow header cuts the settled ones.
pub fn workers_headline(rows: &[WorkerRow]) -> String {
    let mut parts: Vec<(WorkerState, usize)> = Vec::new();
    for state in rows.iter().flat_map(WorkerRow::states) {
        match parts.iter_mut().find(|(s, _)| s == state) {
            Some((_, n)) => *n += 1,
            None => parts.push((*state, 1)),
        }
    }
    parts.sort_by_key(|(state, _)| state.rank());
    parts.iter().map(|(s, n)| format!("{n} {}", s.word().to_lowercase())).collect::<Vec<_>>().join(" · ")
}

/// The row's mark — dots for attention only (harness docs/95 3.2): the
/// warning dot when the worker or a check needs the person, the spinner
/// while it works, an empty slot of the same size otherwise (its state
/// word says the rest).
fn mark(id: impl Into<ElementId>, state: AgentState) -> impl IntoElement {
    status_dot(id, state).size(px(scale::SP_2))
}

impl WorkerState {
    fn agent_state(self) -> AgentState {
        match self {
            Self::NeedsYou => AgentState::Waiting,
            Self::Running | Self::Checking | Self::Starting => AgentState::Running,
            _ => AgentState::Idle,
        }
    }
}

impl CriterionState {
    pub(crate) fn agent_state(self) -> AgentState {
        match self {
            Self::YourCall => AgentState::Waiting,
            _ => AgentState::Idle,
        }
    }
}

impl RenderOnce for WorkersBlock {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        // Within a state the rows keep the order they were delegated in.
        self.rows.sort_by_key(|row| row.state.rank());
        let headline = workers_headline(&self.rows);
        let count: usize = self.rows.iter().map(|row| row.states().len()).sum();
        let label: SharedString = format!("Workers: {headline}").into();
        record_ax_label(&label);
        let mut body = v_flex().w_full();
        for (i, row) in self.rows.iter().enumerate() {
            let open_label: SharedString = format!("Open {} beside this session", row.title).into();
            let handler = self.on_action.clone();
            let id = row.id.clone();
            let open = icon_button(ElementId::from((self.id.clone(), SharedString::from(format!("open-{}", row.id)))), IconName::External)
                .ghost()
                .muted()
                .accessibility_label(open_label)
                .on_click(move |_, w, cx| {
                    if let Some(h) = handler.as_ref() {
                        h(WorkersAction::OpenBeside(id.clone()), w, cx);
                    }
                });
            body = body.child(
                h_flex()
                    .w_full()
                    .h(px(scale::H_MD))
                    .px(px(scale::SP_3))
                    .gap(px(scale::SP_3))
                    .items_center()
                    .when(i > 0, |d| d.border_t_1().border_color(p.line))
                    .child(mark((self.id.clone(), SharedString::from(format!("mark-{}", row.id))), row.state.agent_state()))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Body, cx).text_color(p.fg).child(row.title.clone()))
                    .child(div().flex_none().w(px(PROVIDER_W)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(row.provider.clone()))
                    .child(div().flex_none().w(px(STATE_W)).truncate().text_role(TextRole::Caption, cx).text_color(row.state.color(&p)).child(row.state.word()))
                    .child(div().flex_none().w(px(ELAPSED_W)).flex().justify_end().text_role(TextRole::Caption, cx).text_color(p.ink_4).child(row.elapsed.clone()))
                    .child(open),
            );
        }
        let rows = self.rows.len();
        let body = match self.max_rows.filter(|most| rows > *most) {
            None => body.into_any_element(),
            Some(most) => {
                let scroll = window.use_keyed_state((self.id.clone(), "scroll"), cx, |_, _| gpui::ScrollHandle::new()).read(cx).clone();
                div()
                    .relative()
                    .child(div().id((self.id.clone(), "rows")).debug_selector(|| "workers-rows".to_owned()).max_h(px(scale::H_MD) * most as f32).overflow_y_scroll().track_scroll(&scroll).child(body))
                    .child(Scrollbar::vertical(&scroll).id((self.id.clone(), "scrollbar")).mode(ScrollbarMode::Always))
                    .into_any_element()
            }
        };
        let handler = self.on_action.clone();
        transcript_card(self.id.clone(), self.open)
            .header(div().flex_none().text_role(TextRole::Body, cx).text_color(p.ink).child(if count == 1 { "1 worker".to_string() } else { format!("{count} workers") }))
            .children_header(self.preview.then(|| crate::data::preview_tag((self.id.clone(), "preview"), "Workers")))
            .header(div().flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(match self.cost {
                Some(cost) => format!("{headline} \u{b7} {cost}"),
                None => headline,
            }))
            .body(body)
            .unmount_when_closed()
            .on_toggle(move |_, w, cx| {
                if let Some(h) = handler.as_ref() {
                    h(WorkersAction::Toggle, w, cx);
                }
            })
    }
}

/// How a criterion ended, as the summary words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriterionState {
    /// Proven met.
    Met,
    /// Proven not met.
    NotMet,
    /// Nothing proves it.
    NotProven,
    /// The person judges it.
    YourCall,
}

impl CriterionState {
    /// The state's word.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Met => "Met",
            Self::NotMet => "Not met",
            Self::NotProven => "Not proven",
            Self::YourCall => "Yours to judge",
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Met => p.success,
            Self::NotMet => p.danger,
            Self::NotProven | Self::YourCall => p.warning,
        }
    }
}

/// One criterion's line: its words, its state, and what proved it.
#[derive(Debug, Clone, PartialEq)]
pub struct CriterionLine {
    /// The criterion, as frozen.
    pub text: SharedString,
    /// How it ended.
    pub state: CriterionState,
    /// `the check`, `the reviewer`, `nothing checks it`.
    pub by: SharedString,
}

impl CriterionLine {
    /// `by the reviewer`; with nothing that proved it, why not, as it is
    /// (`no check ran`).
    fn proof_words(&self) -> SharedString {
        match self.state {
            CriterionState::NotProven => self.by.clone(),
            _ => format!("by {}", self.by).into(),
        }
    }
}

/// One task's part of the summary.
#[derive(Debug, Clone, PartialEq)]
pub struct CriteriaTask {
    /// The task's title.
    pub title: SharedString,
    /// Its provider's name.
    pub provider: SharedString,
    /// Its criteria.
    pub lines: Vec<CriterionLine>,
}

/// The per-criterion summary card. Build with [`criteria_card`].
#[derive(IntoElement)]
pub struct CriteriaCard {
    id: ElementId,
    tasks: Vec<CriteriaTask>,
    open: bool,
    on_toggle: Option<ToggleHandler>,
}

/// What a [`CriteriaCard`]'s header does.
type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The summary over `tasks`: each task, then each of its criteria with its
/// state and what proved it. Open, and fixed open until
/// [`CriteriaCard::on_toggle`] gives its header something to do.
pub fn criteria_card(id: impl Into<ElementId>, tasks: Vec<CriteriaTask>) -> CriteriaCard {
    CriteriaCard { id: id.into(), tasks, open: true, on_toggle: None }
}

impl CriteriaCard {
    /// Folded to its header line (the headline stays), or open.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The header folds and unfolds the card (owner, 20 Dec 2026): the host
    /// flips what it passes to [`CriteriaCard::open`].
    pub fn on_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

/// How many criteria stand in each state, the kinds that have any: "13
/// criteria met · 1 not met · 28 nobody has judged". Never a score out of the
/// whole: what nobody judged is not a criterion the work failed.
pub(crate) fn criteria_headline(tasks: &[CriteriaTask]) -> String {
    let all: Vec<&CriterionLine> = tasks.iter().flat_map(|t| t.lines.iter()).collect();
    let kinds = [
        (CriterionState::Met, "met"),
        (CriterionState::NotMet, "not met"),
        (CriterionState::YourCall, "for you to judge"),
        (CriterionState::NotProven, "nobody has judged"),
    ];
    let mut parts: Vec<String> = Vec::new();
    for (state, words) in kinds {
        let count = all.iter().filter(|line| line.state == state).count();
        if count > 0 {
            // The first part says what is counted.
            let noun = match (parts.is_empty(), count) {
                (true, 1) => " criterion",
                (true, _) => " criteria",
                _ => "",
            };
            parts.push(format!("{count}{noun} {words}"));
        }
    }
    parts.join(" · ")
}

impl RenderOnce for CriteriaCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let headline = criteria_headline(&self.tasks);
        record_ax_label(&headline);
        let mut body = v_flex().w_full().px(px(scale::SP_3)).py(px(scale::SP_2)).gap(px(scale::SP_3));
        for (t, task) in self.tasks.iter().enumerate() {
            let mut block = v_flex().w_full().gap(px(scale::SP_1)).child(
                h_flex()
                    .gap(px(scale::SP_2))
                    .child(div().text_role(TextRole::Body, cx).text_color(p.ink).child(task.title.clone()))
                    .child(div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(task.provider.clone())),
            );
            for (l, line) in task.lines.iter().enumerate() {
                block = block.child(
                    h_flex()
                        .debug_selector(|| "criteria-line".to_owned())
                        .w_full()
                        .gap(px(scale::SP_2))
                        .items_center()
                        .pl(px(scale::SP_3))
                        .child(mark((self.id.clone(), SharedString::from(format!("mark-{t}-{l}"))), line.state.agent_state()))
                        .child(div().flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg).child(line.text.clone()))
                        .child(div().flex_none().text_role(TextRole::Caption, cx).text_color(line.state.color(&p)).child(line.state.word()))
                        .child(div().flex_none().text_role(TextRole::Caption, cx).text_color(p.ink_4).child(line.proof_words())),
                );
            }
            body = body.child(block);
        }
        let card = transcript_card(self.id.clone(), self.open || self.on_toggle.is_none())
            .header(div().flex_none().text_role(TextRole::Body, cx).text_color(p.ink).child("Delegated work"))
            .header(div().debug_selector(|| "criteria-headline".to_owned()).flex_1().min_w(px(0.0)).truncate().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(headline))
            .body(body)
            .unmount_when_closed();
        match self.on_toggle {
            Some(toggle) => card.on_toggle(move |_, w, cx| toggle(w, cx)),
            None => card.chevron(false).hover_tint(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Host(Vec<WorkerRow>, usize);

    impl gpui::Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().w(px(700.0)).child(workers_block("block", self.0.clone(), true).max_rows(self.1))
        }
    }

    /// Harness plan 101 F12: a long list is capped at whole rows and
    /// scrolls, so its last row is never cut; a short one is as tall as its
    /// rows.
    #[gpui::test]
    fn a_long_list_is_capped_at_whole_rows(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let rows = |n: usize| (0..n).map(|i| WorkerRow { id: format!("w{i}").into(), ..row(WorkerState::Running) }).collect::<Vec<_>>();
        let (host, cx) = cx.add_window_view(|_, _| Host(rows(14), 6));
        cx.run_until_parked();
        let list = cx.debug_bounds("workers-rows").expect("the list scrolls");
        assert_eq!(list.size.height, px(6.0 * scale::H_MD));
        host.update(cx, |host, cx| {
            host.0 = rows(6);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("workers-rows").is_none(), "six rows need no scroll");
    }

    fn row(state: WorkerState) -> WorkerRow {
        WorkerRow { id: "w".into(), title: "t".into(), provider: "Codex".into(), state, elapsed: "1m".into(), tasks: Vec::new() }
    }

    #[test]
    fn unchecked_criteria_are_not_four_failed_checks() {
        let line = |state| CriterionLine { text: "Test coverage".into(), state, by: "no check ran".into() };
        let mut tasks = [CriteriaTask {
            title: "Review".into(), provider: "Local".into(),
            lines: (0..4).map(|_| line(CriterionState::NotProven)).collect(),
        }];
        assert_eq!(criteria_headline(&tasks), "4 criteria nobody has judged");
        tasks[0].lines[1] = line(CriterionState::YourCall);
        assert_eq!(criteria_headline(&tasks), "1 criterion for you to judge · 3 nobody has judged");
        tasks[0].lines[0] = line(CriterionState::NotMet);
        assert_eq!(criteria_headline(&tasks), "1 criterion not met · 1 for you to judge · 2 nobody has judged");
        tasks[0].lines[2] = line(CriterionState::Met);
        assert_eq!(criteria_headline(&tasks), "1 criterion met · 1 not met · 1 for you to judge · 1 nobody has judged");
    }

    mod folding {
        use super::super::*;
        use gpui::{Context, Modifiers};
        use std::cell::Cell;

        struct Host(Rc<Cell<bool>>);

        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let line = CriterionLine { text: "Tests pass".into(), state: CriterionState::Met, by: "the check".into() };
                let tasks = vec![CriteriaTask { title: "Add it".into(), provider: "Codex".into(), lines: vec![line] }];
                let open = self.0.clone();
                let host = cx.entity();
                div().w(px(600.0)).child(criteria_card("summary", tasks).open(open.get()).on_toggle(move |_, cx| {
                    open.set(!open.get());
                    host.update(cx, |_, cx| cx.notify());
                }))
            }
        }

        /// Owner 20 Dec 2026: the summary folds to its header and opens again.
        #[gpui::test]
        fn the_header_folds_and_unfolds_the_summary(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
            let open = Rc::new(Cell::new(true));
            let (_host, cx) = cx.add_window_view(|_, _| Host(open.clone()));
            cx.run_until_parked();
            assert!(cx.debug_bounds("criteria-line").is_some(), "open, the criteria show");
            let header = cx.debug_bounds("criteria-headline").expect("the headline draws").center();
            cx.simulate_click(header, Modifiers::none());
            assert!(!open.get(), "a click on the header folds it");
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("criteria-headline").map(|b| b.center()), Some(header), "folded, the headline stays where it was");
            cx.simulate_click(header, Modifiers::none());
            assert!(open.get(), "and a second opens it again");
        }
    }

    #[test]
    fn the_headlines_count_states_and_criteria() {
        assert_eq!(workers_headline(&[row(WorkerState::Running), row(WorkerState::Running), row(WorkerState::Passed)]), "2 working · 1 passed");
        // A finished chain is one row of several tasks.
        let chain = WorkerRow { tasks: vec![WorkerState::Passed, WorkerState::Stopped, WorkerState::Passed], ..row(WorkerState::Stopped) };
        assert_eq!(workers_headline(&[chain.clone(), row(WorkerState::Passed)]), "3 passed · 1 stopped");
        // A-066: finished with nothing proven is not "passed".
        assert_eq!(workers_headline(&[row(WorkerState::Unchecked)]), "1 finished, not checked");
        assert!(WorkerState::Unchecked.settled());
        // A review's hold is an ending of its own, never a pass.
        assert_eq!(workers_headline(&[row(WorkerState::Passed), row(WorkerState::Held)]), "1 hold · 1 passed");
        assert!(WorkerState::Held.settled() && WorkerState::Accepted.settled());
        assert_eq!(chain.states().len(), 3);
        let line = |state| CriterionLine { text: "x".into(), state, by: "the check".into() };
        let tasks = vec![CriteriaTask { title: "a".into(), provider: "Codex".into(), lines: vec![line(CriterionState::Met), line(CriterionState::NotProven)] }];
        assert_eq!(criteria_headline(&tasks), "1 criterion met · 1 nobody has judged");
        assert!(WorkerState::NeedsYou.settled() && !WorkerState::Checking.settled());
    }
}
