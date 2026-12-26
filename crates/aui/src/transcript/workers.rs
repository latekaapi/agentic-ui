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
const STATE_W: f32 = 148.0;
const ELAPSED_W: f32 = 52.0;
/// How much of its title's place a note may take.
const NOTE_SHARE: f32 = 0.45;
/// The least of a row its title and note keep.
const TITLE_SHARE: f32 = 0.25;

/// Where a worker's task stands, as the block words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    /// Its `after` tasks have not passed.
    Waiting,
    /// It asked its lead something and stands still until it hears.
    WaitsForLead,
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
    /// Its check ran and passed, and nobody has reviewed what the check does
    /// not say.
    NotReviewed,
    /// It finished, and someone who judged it found a criterion not met.
    NotMet,
    /// It was changed after a review held it, and no review has read the
    /// change.
    AwaitingReview,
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
            Self::WaitsForLead => "Waits for its lead",
            Self::Starting => "Starting",
            Self::Running => "Working",
            Self::Checking => "Checking",
            Self::Passed => "Passed",
            Self::Accepted => "Accepted",
            Self::Held => "Hold",
            Self::Unchecked => "Finished, not checked",
            Self::NotReviewed => "Not reviewed",
            Self::NotMet => "Finished, not met",
            Self::AwaitingReview => "Waiting for a new review",
            Self::Failed => "Failed",
            Self::NeedsYou => "Needs you",
            Self::Stopped => "Stopped",
            Self::Landed => "Landed",
        }
    }

    /// Done with: nothing more happens without someone.
    pub fn settled(self) -> bool {
        matches!(self, Self::Passed | Self::Accepted | Self::Held | Self::Unchecked | Self::NotReviewed | Self::NotMet | Self::AwaitingReview | Self::Failed | Self::NeedsYou | Self::Stopped | Self::Landed)
    }

    /// Where a row in this state stands in the list: what needs someone,
    /// then what works, then what is done with.
    fn rank(self) -> u8 {
        match self {
            Self::NeedsYou => 0,
            Self::Failed | Self::Held | Self::NotMet | Self::AwaitingReview => 1,
            Self::Running | Self::Checking | Self::Starting => 2,
            Self::Waiting | Self::WaitsForLead => 3,
            Self::Unchecked | Self::NotReviewed => 4,
            Self::Passed | Self::Accepted => 5,
            Self::Stopped => 6,
            Self::Landed => 7,
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Passed | Self::Accepted | Self::Landed => p.success,
            Self::Failed | Self::Held | Self::NotMet => p.danger,
            Self::NeedsYou | Self::AwaitingReview => p.warning,
            Self::Running | Self::Checking | Self::Starting => p.accent,
            Self::Waiting | Self::WaitsForLead | Self::Stopped | Self::Unchecked | Self::NotReviewed => p.fg_muted,
        }
    }
}

/// One worker's row.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerRow {
    /// The worker's session id: what the row's actions report. Empty while it
    /// has none (its folder is being set up): the row then opens nothing.
    pub id: SharedString,
    /// The task's title.
    pub title: SharedString,
    /// The provider's name ("Codex").
    pub provider: SharedString,
    /// Where its task stands.
    pub state: WorkerState,
    /// What there is to say beside the state: what it waits for, why it
    /// stopped, what a review found. Empty for a row that only works.
    pub note: SharedString,
    /// How long it has run: `4m`, `1h 2m`.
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
    cost_tip: Option<SharedString>,
    on_action: Option<Handler>,
}

/// The block over `rows`; `open` false folds it to its one header line
/// (what it does by itself once every worker has settled).
pub fn workers_block(id: impl Into<ElementId>, rows: Vec<WorkerRow>, open: bool) -> WorkersBlock {
    WorkersBlock { id: id.into(), preview: false, rows, open, max_rows: None, cost: None, cost_tip: None, on_action: None }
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

    /// What the figure of [`Self::cost`] counts and leaves out, on hover.
    pub fn cost_tip(mut self, words: impl Into<SharedString>) -> Self {
        self.cost_tip = Some(words.into());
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
        let caption = |words: &SharedString, ink: Hsla| div().truncate().text_role(TextRole::Caption, cx).text_color(ink).child(words.clone());
        for (i, row) in self.rows.iter().enumerate() {
            let open_label: SharedString = format!("Open {} beside this session", row.title).into();
            let handler = self.on_action.clone();
            let id = row.id.clone();
            // Rows with no session yet still need ids of their own.
            let key = if row.id.is_empty() { format!("row-{i}") } else { row.id.to_string() };
            let open = icon_button(ElementId::from((self.id.clone(), SharedString::from(format!("open-{key}")))), IconName::External)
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
                    .child(mark((self.id.clone(), SharedString::from(format!("mark-{key}"))), row.state.agent_state()))
                    // The title and its note share what the columns leave, so
                    // a note never moves them; it gives way to the title.
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(gpui::relative(TITLE_SHARE))
                            .gap(px(scale::SP_3))
                            .items_center()
                            .child(div().debug_selector(|| "worker-title".to_owned()).flex_1().min_w_0().truncate().text_role(TextRole::Body, cx).text_color(p.fg).child(row.title.clone()))
                            .when(!row.note.is_empty(), |d| {
                                d.child(caption(&row.note, p.fg_muted).id((self.id.clone(), SharedString::from(format!("note-{key}")))).debug_selector(|| "worker-note".to_owned()).min_w_0().max_w(gpui::relative(NOTE_SHARE)).tooltip(crate::data::tip(row.note.clone())))
                            }),
                    )
                    // The provider gives way first where the row is narrow.
                    .child(caption(&row.provider, p.fg_muted).min_w_0().w(px(PROVIDER_W)))
                    .child(caption(&row.state.word().into(), row.state.color(&p)).flex_none().w(px(STATE_W)))
                    .child(caption(&row.elapsed, p.ink_4).debug_selector(|| "worker-elapsed".to_owned()).flex_none().w(px(ELAPSED_W)).text_right())
                    // One with no session keeps the button's place, so the
                    // columns stand.
                    .child(if row.id.is_empty() { div().flex_none().size(px(scale::BTN_H_DENSE)).into_any_element() } else { open.into_any_element() }),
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
            .header(
                div()
                    .id((self.id.clone(), "headline"))
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_role(TextRole::Caption, cx)
                    .text_color(p.fg_muted)
                    .when_some(self.cost_tip, |d, words| d.tooltip(crate::data::tip(words)))
                    .child(match self.cost {
                        Some(cost) => format!("{headline} \u{b7} {cost}"),
                        None => headline,
                    }),
            )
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
    /// A review found it not met, and the work has changed since: no review
    /// has read the change.
    AwaitingReview,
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
            Self::AwaitingReview => "Waiting for a new review",
            Self::NotProven => "Not proven",
            Self::YourCall => "Yours to judge",
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Met => p.success,
            Self::NotMet => p.danger,
            Self::NotProven | Self::YourCall | Self::AwaitingReview => p.warning,
        }
    }
}

/// The least of a criterion's line its own words get.
const TEXT_SHARE: f32 = 0.4;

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
    /// (`no check ran`). One the person judges says nothing more than that:
    /// "Yours to judge by you" said it twice.
    fn proof_words(&self) -> SharedString {
        match self.state {
            CriterionState::NotProven => self.by.clone(),
            CriterionState::YourCall => SharedString::default(),
            CriterionState::AwaitingReview => format!("held before by {}", self.by).into(),
            _ => format!("by {}", self.by).into(),
        }
    }

    /// Its line: the criterion, its state, and what proved it. A reviewer's
    /// finding can be long: it is cut at the card's edge, all of it on hover,
    /// and never takes the criterion's own words away.
    fn row(&self, id: impl Into<ElementId>, p: &Palette, cx: &App) -> gpui::Div {
        let id = id.into();
        let proof = self.proof_words();
        h_flex()
            .debug_selector(|| "criteria-line".to_owned())
            .w_full()
            .gap(px(scale::SP_2))
            .items_center()
            .pl(px(scale::SP_3))
            .child(mark(id.clone(), self.state.agent_state()))
            .text_role(TextRole::Caption, cx)
            .child(div().debug_selector(|| "criteria-text".to_owned()).flex_1().min_w(gpui::relative(TEXT_SHARE)).truncate().text_color(p.fg).child(self.text.clone()))
            .child(div().flex_none().text_color(self.state.color(p)).child(self.state.word()))
            .child(
                div()
                    .id((id, "proof"))
                    .debug_selector(|| "criteria-proof".to_owned())
                    .min_w_0()
                    .truncate()
                    .text_color(p.ink_4)
                    .tooltip(crate::data::tip(proof.clone()))
                    .child(proof),
            )
    }
}

/// The task a worker's session works on, as that session shows it: what
/// decides whether its work passes was only on its lead's screen.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnTask {
    /// The lead session's title.
    pub lead: SharedString,
    /// Where the task stands.
    pub state: WorkerState,
    /// What it has used of its budget ("340k of 2M tokens, 31 of 120 minutes").
    pub used: SharedString,
    /// Named passages, each whole: the brief, its scope, why it stopped.
    pub notes: Vec<(SharedString, SharedString)>,
    /// Its criteria, and how each stands.
    pub lines: Vec<CriterionLine>,
}

/// A worker's own task, folded to one line or open. Build with
/// [`own_task_card`].
#[derive(IntoElement)]
pub struct OwnTaskCard {
    id: ElementId,
    task: OwnTask,
    open: bool,
    on_toggle: Option<ToggleHandler>,
    on_lead: Option<ToggleHandler>,
}

/// `task` as the card over a worker's composer.
pub fn own_task_card(id: impl Into<ElementId>, task: OwnTask, open: bool) -> OwnTaskCard {
    OwnTaskCard { id: id.into(), task, open, on_toggle: None, on_lead: None }
}

impl OwnTaskCard {
    /// The header folds and unfolds it: the host flips `open`.
    pub fn on_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// The way back to the lead, a link at the foot of the open card.
    pub fn on_lead(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_lead = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for OwnTaskCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let OwnTask { lead, state, used, notes, lines } = self.task;
        record_ax_label(&format!("Task from {lead}: {}, {used}", state.word()));
        let mut body = v_flex().w_full().px(px(scale::SP_3)).py(px(scale::SP_2)).gap(px(scale::SP_3));
        for (name, words) in notes {
            body = body.child(
                v_flex()
                    .w_full()
                    .child(div().text_role(TextRole::Body, cx).text_color(p.fg_muted).child(name))
                    .child(div().w_full().whitespace_normal().text_role(TextRole::Body, cx).text_color(p.fg).child(words)),
            );
        }
        if !lines.is_empty() {
            let rows = lines.iter().enumerate().map(|(n, line)| line.row((self.id.clone(), SharedString::from(format!("mark-{n}"))), &p, cx)).collect::<Vec<_>>();
            body = body.child(v_flex().w_full().gap(px(scale::SP_1)).children(rows));
        }
        if let Some(open_lead) = self.on_lead {
            body = body.child(h_flex().child(div().debug_selector(|| "own-task-lead".to_owned()).child(crate::data::link((self.id.clone(), "lead"), "Open the lead", crate::data::LinkStyle::Muted, &p, move |_, w, cx| open_lead(w, cx)))));
        }
        let card = transcript_card(self.id.clone(), self.open)
            .header(div().flex_1().min_w(gpui::relative(TITLE_SHARE)).truncate().text_role(TextRole::Body, cx).text_color(p.ink).child(format!("Task from {lead}")))
            .header(div().flex_none().text_role(TextRole::Body, cx).text_color(state.color(&p)).child(state.word()))
            .header(div().id((self.id.clone(), "used")).min_w_0().truncate().text_role(TextRole::Body, cx).text_color(p.fg_muted).tooltip(crate::data::tip(used.clone())).child(used))
            .body(body)
            .unmount_when_closed();
        match self.on_toggle {
            Some(toggle) => card.on_toggle(move |_, w, cx| toggle(w, cx)),
            None => card,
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
    /// The screens captured of its work, when there are any.
    pub screens: Option<TaskScreens>,
}

/// The captures of a task's screens, one row of the summary.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskScreens {
    /// What [`CriteriaCard::on_screens`] is given: the host's own key.
    pub key: SharedString,
    /// How many, and who looked: "4 screens, 3 captured, 1 opened by a
    /// reviewer".
    pub words: SharedString,
}

/// The per-criterion summary card. Build with [`criteria_card`].
#[derive(IntoElement)]
pub struct CriteriaCard {
    id: ElementId,
    tasks: Vec<CriteriaTask>,
    open: bool,
    on_toggle: Option<ToggleHandler>,
    on_screens: Option<ScreensHandler>,
}

/// What a [`CriteriaCard`]'s header does.
type ToggleHandler = Rc<dyn Fn(&mut Window, &mut App)>;
/// What a task's Screens row does, given its key.
type ScreensHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The summary over `tasks`: each task, then each of its criteria with its
/// state and what proved it. Open, and fixed open until
/// [`CriteriaCard::on_toggle`] gives its header something to do.
pub fn criteria_card(id: impl Into<ElementId>, tasks: Vec<CriteriaTask>) -> CriteriaCard {
    CriteriaCard { id: id.into(), tasks, open: true, on_toggle: None, on_screens: None }
}

impl CriteriaCard {
    /// Open a task's captures, by [`TaskScreens::key`]: its Screens row
    /// becomes a link.
    pub fn on_screens(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_screens = Some(Rc::new(f));
        self
    }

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
        (CriterionState::AwaitingReview, "waiting for a new review"),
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
                block = block.child(line.row((self.id.clone(), SharedString::from(format!("mark-{t}-{l}"))), &p, cx));
            }
            if let Some(TaskScreens { key, words }) = task.screens.clone() {
                let name = match self.on_screens.clone() {
                    Some(open) => {
                        let id = (self.id.clone(), SharedString::from(format!("screens-{t}")));
                        crate::data::link(id, "Screens", crate::data::LinkStyle::Muted, &p, move |_, w, cx| open(&key, w, cx)).flex_none().into_any_element()
                    }
                    None => div().flex_none().child("Screens").into_any_element(),
                };
                block = block.child(
                    h_flex()
                        .debug_selector(|| "task-screens".to_owned())
                        .w_full()
                        // Under the criteria, past their marks.
                        .pl(px(scale::SP_5))
                        .gap(px(scale::SP_2))
                        .text_role(TextRole::Caption, cx)
                        .text_color(p.fg_muted)
                        .child(name)
                        .child(div().flex_1().min_w_0().truncate().child(words)),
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

    struct Host(Vec<WorkerRow>, usize, f32);

    impl gpui::Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().w(px(self.2)).child(workers_block("block", self.0.clone(), true).max_rows(self.1))
        }
    }

    /// A worker whose folder is still being set up has no session: its row
    /// offers nothing to open, and two of them live side by side.
    #[gpui::test]
    fn a_row_with_no_session_yet_keeps_the_columns(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let named = |id: &'static str, state| WorkerRow { id: id.into(), title: "Phase A".into(), note: "waits for your yes to the setup".into(), ..row(state) };
        let (host, cx) = cx.add_window_view(|_, _| Host(vec![named("w", WorkerState::Starting)], 6, 700.0));
        cx.run_until_parked();
        let with = cx.debug_bounds("worker-elapsed").expect("the time");
        host.update(cx, |host, cx| {
            host.0 = vec![named("", WorkerState::Starting), named("", WorkerState::Starting)];
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("worker-elapsed").expect("the time").origin.x, with.origin.x);
    }

    /// Harness 101b item 3: what a row has to say beside its state keeps to
    /// its own place, cut short, and the columns hold still.
    #[gpui::test]
    fn a_rows_note_never_reaches_its_columns(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let noted = |note: &str| vec![WorkerRow { title: "Review Phase C on the phone and the desktop".into(), note: note.to_owned().into(), ..row(WorkerState::NeedsYou) }];
        let (host, cx) = cx.add_window_view(|_, _| Host(noted(""), 6, 700.0));
        cx.run_until_parked();
        let plain = cx.debug_bounds("worker-elapsed").expect("the time");
        assert!(cx.debug_bounds("worker-note").is_none(), "nothing to say, nothing drawn");
        host.update(cx, |host, cx| {
            host.0 = noted("spent 2.1M of 2M tokens, 3 commits, the check passes, and two files outside its scope wait for its lead");
            cx.notify();
        });
        cx.run_until_parked();
        let (note, elapsed) = (cx.debug_bounds("worker-note").expect("the note"), cx.debug_bounds("worker-elapsed").expect("the time"));
        let title = cx.debug_bounds("worker-title").expect("the title");
        assert!(title.size.width >= note.size.width, "{title:?} has less room than its note {note:?}");
        assert_eq!((elapsed.origin.x, elapsed.size.width), (plain.origin.x, px(ELAPSED_W)), "the columns hold still");
        assert!(note.right() + px(PROVIDER_W + STATE_W) <= elapsed.origin.x, "{note:?} runs under the columns before {elapsed:?}");
        // In a narrow card the provider's column gives way, not the time.
        host.update(cx, |host, cx| {
            host.2 = 440.0;
            cx.notify();
        });
        cx.run_until_parked();
        let (title, elapsed) = (cx.debug_bounds("worker-title").expect("the title"), cx.debug_bounds("worker-elapsed").expect("the time"));
        assert!(title.size.width > px(30.0) && elapsed.right() <= px(440.0 - scale::H_SM), "{title:?} and {elapsed:?} fit the card with its button");
    }

    struct Summary(Option<TaskScreens>, Rc<std::cell::RefCell<Vec<SharedString>>>);

    impl gpui::Render for Summary {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let opened = self.1.clone();
            let task = CriteriaTask { title: "Calm the trip sheet".into(), provider: "Codex".into(), lines: Vec::new(), screens: self.0.clone() };
            div().w(px(700.0)).child(criteria_card("summary", vec![task]).on_screens(move |key, _, _| opened.borrow_mut().push(key.clone())))
        }
    }

    /// A reviewer's long finding ran past the card's edge and left the
    /// criterion no room at all (harness, live, 25 Dec).
    #[gpui::test]
    fn a_long_proof_is_cut_and_leaves_the_criterion_its_words(cx: &mut gpui::TestAppContext) {
        struct Line(SharedString);
        impl gpui::Render for Line {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let line = CriterionLine { text: "At 390 wide the page has a heading that reads Calm walk.".into(), state: CriterionState::NotMet, by: self.0.clone() };
                div().w(px(700.0)).child(criteria_card("summary", vec![CriteriaTask { title: "Label".into(), provider: "Codex".into(), lines: vec![line], screens: None }]))
            }
        }
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let (host, cx) = cx.add_window_view(|_, _| Line("the reviewer (Look): P2, the capture and the live heading both leave out the second word although the diff has it, so look at the served revision again".into()));
        cx.run_until_parked();
        let at = |cx: &mut gpui::VisualTestContext, what| cx.debug_bounds(what).expect("drawn");
        let (text, proof, row) = (at(cx, "criteria-text"), at(cx, "criteria-proof"), at(cx, "criteria-line"));
        assert!(text.size.width >= row.size.width * 0.39 && proof.right() <= row.right() + px(0.5), "{text:?} {proof:?} in {row:?}");
        host.update(cx, |host, cx| {
            host.0 = "the check".into();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(at(cx, "criteria-text").size.width > text.size.width, "a short one gives its room to the words");
        assert!((at(cx, "criteria-proof").right() - row.right()).abs() < px(1.0), "at the edge, as before");
    }

    /// Harness plan 101 V4: a task with captures has a Screens row, and its
    /// link opens that task's.
    #[gpui::test]
    fn a_tasks_screens_open_by_their_key(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let opened = Rc::new(std::cell::RefCell::new(Vec::new()));
        let screens = TaskScreens { key: "task-7".into(), words: "2 screens, 2 captured, 0 opened by a reviewer".into() };
        let (host, cx) = cx.add_window_view(|_, _| Summary(Some(screens), opened.clone()));
        cx.run_until_parked();
        let row = cx.debug_bounds("task-screens").expect("the row");
        cx.simulate_click(row.origin + gpui::point(px(scale::SP_5 + 8.0), row.size.height / 2.0), gpui::Modifiers::default());
        assert_eq!(*opened.borrow(), ["task-7"]);
        host.update(cx, |host, cx| {
            host.0 = None;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("task-screens").is_none(), "nothing captured, no row");
    }

    /// Harness plan 101 F12: a long list is capped at whole rows and
    /// scrolls, so its last row is never cut; a short one is as tall as its
    /// rows.
    #[gpui::test]
    fn a_long_list_is_capped_at_whole_rows(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let rows = |n: usize| (0..n).map(|i| WorkerRow { id: format!("w{i}").into(), ..row(WorkerState::Running) }).collect::<Vec<_>>();
        let (host, cx) = cx.add_window_view(|_, _| Host(rows(14), 6, 700.0));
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
        WorkerRow { id: "w".into(), title: "t".into(), provider: "Codex".into(), state, note: "".into(), elapsed: "1m".into(), tasks: Vec::new() }
    }

    #[test]
    fn unchecked_criteria_are_not_four_failed_checks() {
        let line = |state| CriterionLine { text: "Test coverage".into(), state, by: "no check ran".into() };
        let mut tasks = [CriteriaTask {
            title: "Review".into(), provider: "Local".into(),
            lines: (0..4).map(|_| line(CriterionState::NotProven)).collect(),
            screens: None,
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
                let tasks = vec![CriteriaTask { title: "Add it".into(), provider: "Codex".into(), lines: vec![line], screens: None }];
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
        assert_eq!(workers_headline(&[row(WorkerState::Passed), row(WorkerState::NotMet)]), "1 finished, not met · 1 passed", "judged and short of it comes first");
        assert!(WorkerState::Unchecked.settled());
        assert_eq!(workers_headline(&[row(WorkerState::NotReviewed), row(WorkerState::AwaitingReview), row(WorkerState::WaitsForLead)]), "1 waiting for a new review \u{b7} 1 waits for its lead \u{b7} 1 not reviewed");
        assert!(WorkerState::NotReviewed.settled() && WorkerState::AwaitingReview.settled() && !WorkerState::WaitsForLead.settled());
        // A review's hold is an ending of its own, never a pass.
        assert_eq!(workers_headline(&[row(WorkerState::Passed), row(WorkerState::Held)]), "1 hold · 1 passed");
        assert!(WorkerState::Held.settled() && WorkerState::Accepted.settled());
        assert_eq!(chain.states().len(), 3);
        let line = |state| CriterionLine { text: "x".into(), state, by: "the check".into() };
        let tasks = vec![CriteriaTask { title: "a".into(), provider: "Codex".into(), lines: vec![line(CriterionState::Met), line(CriterionState::NotProven)], screens: None }];
        assert_eq!(criteria_headline(&tasks), "1 criterion met · 1 nobody has judged");
        assert!(WorkerState::NeedsYou.settled() && !WorkerState::Checking.settled());
    }
}
