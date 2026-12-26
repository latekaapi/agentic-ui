//! `.wt` — the worktree / session row in every state.
//!
//! Inline rename in the sidebar keeps its 30 px row: the host builds the
//! field with [`dense_field`] (or the same chain by hand). The composer-grade
//! field is what
//! blows the row up — its 10 px / 8 px paddings and border need ~36 px in a
//! 30 px row — so the rename field is borderless and chromeless at the
//! row-title size with a fixed single-line height, and the 1 px focus border
//! lives on the wrapper instead of the component:
//!
//! ```ignore
//! div()
//!     .w_full()
//!     .h(px(22.0))
//!     .px(px(6.0))
//!     .rounded(px(scale::R_SM))
//!     .border_1()
//!     .border_color(if focused { p.accent } else { p.line })
//!     .bg(p.surface_1)
//!     .child(dense_field(&rename_state))
//! ```
//!
//! 22 px of wrapper in 4 px of row padding is exactly the 30 px row, so
//! siblings never move while a rename is open.

use aui_icons::{icon, provider_mark, IconName};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{
    div, prelude::*, px, AnyElement, App, Div, ElementId, Entity, IntoElement, SharedString,
    Window,
};
use gpui_kit::base::input::TextareaState;
use gpui_kit::component::input::Textarea;
use gpui_kit::base::{h_flex, v_flex};

use crate::interact::paint::{PaintHover, PaintStates, StatePaint};
use crate::data::{icon_button, spinner, status_dot, tag, ButtonSize};
use crate::nav::{ActivityKind, Byline, MetaItem, RowStatusKind, SessionSummary};
use crate::util::indexed_child;

/// `.wt{grid-template-columns:14px 1fr auto;gap:2px 8px;padding:9px 10px;margin:2px 8px}`.
/// Inside a flex column (the sidebar) CSS keeps both margins, 4 px apart;
/// inside block flow (card 20's list) they collapse to 2 px — see
/// [`SessionRow::collapse_margins`].
const DOT_COL: f32 = 14.0;
const COL_GAP: f32 = 8.0;
const ROW_GAP: f32 = 2.0;
const PAD_Y: f32 = 9.0;
const PAD_X: f32 = 10.0;
const MARGIN_Y: f32 = 2.0;
/// `.wt .dot{margin-top:5px}`.
const DOT_TOP: f32 = 5.0;
/// `.wt .t{margin-top:3px}`.
const TIME_TOP: f32 = 3.0;
/// `.wt .meta{gap:6px}`.
const META_GAP: f32 = 6.0;
/// `.wt .meta .trunc{max-width:170px}`.
const BRANCH_MAX: f32 = 170.0;
/// Provider marks on the meta line are 13 px and overlap by 4 px.
const META_MARK: f32 = 13.0;
const MARK_OVERLAP: f32 = 4.0;
/// Activity glyphs: spinner 10 px, shield 11 px.
const ACTIVITY_SPINNER: f32 = 10.0;
const ACTIVITY_ICON: f32 = 11.0;
/// The pin at the start of a pinned session's meta line: 11 px fg-muted.
const PIN_META: f32 = 11.0;
/// `.acts{right:8px;top:6px;gap:2px;padding:1px}` and its 4 px slide.
const ACTS_RIGHT: f32 = 8.0;
const ACTS_TOP: f32 = 6.0;
const ACTS_GAP: f32 = 2.0;
const ACTS_PAD: f32 = 1.0;
const ACTS_GLYPH: f32 = 12.0;
/// `.unread{left:2px;width:3px;height:16px;border-radius:2px}`.
const UNREAD_LEFT: f32 = 2.0;
const UNREAD_W: f32 = 3.0;
const UNREAD_H: f32 = 16.0;
const UNREAD_R: f32 = 2.0;
/// `.child{margin-left:22px;padding-left:6px}` with a 1 px rail; `.child .wt{padding-left:8px}`.
const CHILD_INDENT: f32 = 22.0;
const CHILD_PAD: f32 = 6.0;
const CHILD_ROW_PAD_LEFT: f32 = 8.0;

/// The hover actions on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    /// Open the terminal.
    Terminal,
    /// Open the browser.
    Browser,
    /// Pin the session.
    Pin,
    /// Rename the session in place.
    Rename,
    /// Archive the session (confirm first; the app owns the flow).
    Archive,
    /// More…
    More,
    /// Show the commands the session started that still run (the row's
    /// "N commands"): the host opens its tasks view. Never in a tray; the
    /// sidebar screen's trailing slot sends it.
    Tasks,
    /// Show the web pages the session owns (the row's "N pages"): the host
    /// opens them. Never in a tray; the sidebar screen's trailing slot
    /// sends it.
    Pages,
    /// Fork the session from one of its turns (the row menu; the host
    /// offers it only where the session's provider can fork).
    Fork,
    /// Continue the session on another provider: the hand-off (the row
    /// menu; the host offers it only on a session with turns).
    ContinueIn,
    /// Show the session's folder in the file manager (the row menu).
    Reveal,
    /// Delete the session, after a confirm that says what goes (the row
    /// menu; the host offers it only where a session can be deleted).
    Delete,
    /// The host's own row `n` of
    /// [`RowMenuOffers::host_rows`](crate::screens::sidebar::RowMenuOffers):
    /// what only the open session has (the header's ⋯ — Run, Undo last
    /// turn, …), drawn after the session menu's rows. Never in a tray.
    Host(u8),
}

impl RowAction {
    /// The full tray, which is what a row draws when the caller names no
    /// subset.
    pub(crate) const ALL: [RowAction; 4] = [RowAction::Terminal, RowAction::Browser, RowAction::Pin, RowAction::More];

    fn glyph(self) -> IconName {
        match self {
            RowAction::Terminal => IconName::Terminal,
            RowAction::Browser => IconName::Globe,
            RowAction::Pin => IconName::Pin,
            RowAction::Rename => IconName::Edit,
            RowAction::Archive => IconName::Archive,
            RowAction::More => IconName::Dots,
            RowAction::Tasks => IconName::Terminal,
            RowAction::Pages => IconName::Globe,
            RowAction::Fork => IconName::Branch,
            RowAction::ContinueIn => IconName::ArrowRight,
            RowAction::Reveal => IconName::Folder,
            RowAction::Delete => IconName::Trash,
            RowAction::Host(_) => IconName::Dots,
        }
    }

    fn name(self) -> &'static str {
        match self {
            RowAction::Terminal => "terminal",
            RowAction::Browser => "browser",
            RowAction::Pin => "pin",
            RowAction::Rename => "rename",
            RowAction::Archive => "archive",
            RowAction::More => "more",
            RowAction::Tasks => "tasks",
            RowAction::Pages => "pages",
            RowAction::Fork => "fork",
            RowAction::ContinueIn => "continue-in",
            RowAction::Reveal => "reveal",
            RowAction::Delete => "delete",
            RowAction::Host(_) => "host",
        }
    }
}

/// Height of the dense rename field: the compact row is 30 px with 4 px of
/// vertical padding, so the field gets 20 px inside a 22 px bordered wrapper.
pub(crate) const DENSE_FIELD_H: f32 = 20.0;

/// The dense single-line field for an inline sidebar rename: the row-title
/// size, no appearance and no border, fixed to one line. Wrap it in the 22 px
/// bordered box from the module docs so the focus ring lives on the wrapper
/// and the row keeps its 30 px while a rename is open.
pub fn dense_field(state: &Entity<TextareaState>, cx: &App) -> Textarea {
    Textarea::new(state)
        .appearance(false)
        .bordered(false)
        .role_size(TextRole::Body, cx)
        .h(px(DENSE_FIELD_H))
}

/// The tooltip on a row's pin button: `Pin`, or `Unpin` once pinned.
struct RowTip(SharedString);

impl gpui::Render for RowTip {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let p = cx.aui().colors;
        div()
            .px(px(scale::SP_3))
            .py(px(scale::SP_2))
            .rounded(px(scale::R_SM))
            .bg(p.overlay)
            .border_1()
            .border_color(p.line_strong)
            .shadow(p.floating_shadow())
            .text_color(p.ink)
            .ui(TextRole::Caption, cx)
            .whitespace_nowrap()
            .child(self.0.clone())
    }
}

/// The pin at the start of a pinned session's meta line.
fn pin_mark(p: &aui_tokens::Palette) -> AnyElement {
    icon(IconName::Pin).size(px(PIN_META)).color(p.fg_muted).into_any_element()
}

/// The `.acts` hover tray: the actions, shown while the row is hovered (a
/// [`HOVER_GROUP`](crate::interact::HOVER_GROUP) refinement, no keyed state).
///
/// Shared by both rows so a rename affordance looks the same wherever it is.
/// On a pinned session the pin button flips to unpin: it draws `PinOff`
/// with an "Unpin" tooltip, and still reports [`RowAction::Pin`].
#[allow(clippy::too_many_arguments)]
fn action_tray(
    id: &ElementId,
    session_id: &SharedString,
    actions: &[RowAction],
    pinned: bool,
    on_action: &Option<ActionHandler>,
    cx: &mut App,
) -> Div {
    let p = cx.aui().colors;
    let tray = h_flex()
        .absolute()
        .right(px(ACTS_RIGHT))
        .top(px(ACTS_TOP))
        .gap(px(ACTS_GAP))
        .p(px(ACTS_PAD))
        .rounded(px(scale::R_SM))
        .bg(p.surface_2)
        .reveal_on_hover(false);
    // Rows open on press: a press on the shown tray must not reach the row,
    // or the pin (pencil, archive) would re-open the session before its own
    // click lands. A hidden tray takes no presses at all.
    let mut tray = tray.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
    for action in actions {
        let action = *action;
        let unpin = action == RowAction::Pin && pinned;
        let glyph = if unpin { IconName::PinOff } else { action.glyph() };
        let mut b = icon_button((id.clone(), action.name()), glyph).ghost().size(ButtonSize::Xs).icon_size(px(ACTS_GLYPH));
        if let Some(on_action) = on_action.clone() {
            let key = session_id.clone();
            // The tray sits inside the row, and gpui fires every `on_click`
            // up the tree in the bubble phase: without this the pin (or the
            // pencil, or the archive box) also selected the row, and a
            // select is a full re-open of the session. The action is the
            // whole click.
            b = b.on_click(move |_, w, cx| {
                cx.stop_propagation();
                on_action(&key, action, w, cx)
            });
        }
        if action != RowAction::Pin {
            tray = tray.child(b);
            continue;
        }
        // The pin names what it will do: "Pin", or "Unpin" once pinned.
        let tip: SharedString = if unpin { "Unpin".into() } else { "Pin".into() };
        tray = tray.child(
            div().id((id.clone(), SharedString::from(format!("{}-tip", action.name())))).tooltip(move |_, cx| cx.new(|_| RowTip(tip.clone())).into()).child(b),
        );
    }
    tray
}

type SelectHandler = std::rc::Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type ActionHandler = std::rc::Rc<dyn Fn(&SharedString, RowAction, &mut Window, &mut App)>;
/// The full session row. Build with [`session_row`].
#[derive(IntoElement)]
pub struct SessionRow {
    id: ElementId,
    session: SessionSummary,
    selected: bool,
    nested: bool,
    margin_x: f32,
    row_gap: f32,
    branch_max: f32,
    activity_max: Option<f32>,
    show_actions: bool,
    actions: Option<Vec<RowAction>>,
    margin_bottom: f32,
    on_select: Option<SelectHandler>,
    on_action: Option<ActionHandler>,
}

/// A row for `session`. Children are rendered beneath it, nested.
pub fn session_row(id: impl Into<ElementId>, session: SessionSummary) -> SessionRow {
    SessionRow {
        id: id.into(),
        session,
        selected: false,
        nested: false,
        margin_x: 0.0,
        row_gap: ROW_GAP,
        branch_max: BRANCH_MAX,
        activity_max: None,
        show_actions: true,
        actions: None,
        margin_bottom: MARGIN_Y,
        on_select: None,
        on_action: None,
    }
}

impl SessionRow {
    /// Selected: surface-3 ground.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Horizontal margin (8 inside a sidebar, 0 inside a padded list).
    #[expect(dead_code)]
    pub(crate) fn margin_x(mut self, margin: f32) -> Self {
        self.margin_x = margin;
        self
    }

    /// Gap between the row's lines (2 in card 20, 3 in the shell and sidebar).
    pub(crate) fn row_gap(mut self, gap: f32) -> Self {
        self.row_gap = gap;
        self
    }

    /// Max width of the truncated branch tag.
    pub(crate) fn branch_max(mut self, max: f32) -> Self {
        self.branch_max = max;
        self
    }

    /// Max width of the activity sentence (defaults to the branch max).
    #[expect(dead_code)]
    pub(crate) fn activity_max(mut self, max: f32) -> Self {
        self.activity_max = Some(max);
        self
    }

    /// Whether the hover action tray exists.
    pub(crate) fn show_actions(mut self, show: bool) -> Self {
        self.show_actions = show;
        self
    }

    /// Which actions the tray carries; `RowAction::ALL` when unset.
    pub fn actions(mut self, actions: Vec<RowAction>) -> Self {
        self.actions = Some(actions);
        self
    }

    /// For rows in block flow, where CSS collapses adjacent 2 px margins into
    /// one: keeps the top margin only.
    pub fn collapse_margins(mut self) -> Self {
        self.margin_bottom = 0.0;
        self
    }

    /// Row click.
    pub(crate) fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(std::rc::Rc::new(f));
        self
    }

    /// Hover-action click.
    pub(crate) fn on_action(mut self, f: impl Fn(&SharedString, RowAction, &mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(std::rc::Rc::new(f));
        self
    }

    fn nested(mut self) -> Self {
        self.nested = true;
        self
    }
}

/// Which second line the compact row draws for a summary: the row model
/// behind the uniform two-line height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum SecondLineKind {
    /// Nothing to show: empty space keeping the two-line height.
    Empty,
    /// The legacy meta tags (and activity sentence), one truncating line.
    Meta,
    /// Muted placeholder text.
    Placeholder,
    /// One line of preview text.
    Preview,
    /// Last ask plus last result on the one second line.
    Byline,
}

/// Which second line `summary` draws. An explicit [`Byline`] wins the slot;
/// otherwise the legacy meta tags show, or empty space when there are none —
/// so every row keeps its second line whatever the caller passes.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn second_line_kind(summary: &SessionSummary) -> SecondLineKind {
    match &summary.byline {
        Some(Byline::Placeholder(_)) => SecondLineKind::Placeholder,
        Some(Byline::Preview(_)) => SecondLineKind::Preview,
        Some(Byline::TwoLines { .. }) => SecondLineKind::Byline,
        None if has_legacy_second_line(summary) => SecondLineKind::Meta,
        None => SecondLineKind::Empty,
    }
}

impl SecondLineKind {
    /// Slot height in lines: one in every state, so a row is always its
    /// title plus this line — two lines tall, dots on their rhythm.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn lines(self) -> u8 {
        1
    }

    /// Every state ellipsizes at the row's width…
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn truncate(self) -> bool {
        true
    }

    /// …and none wraps onto another line.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn wraps(self) -> bool {
        false
    }

    /// Ink for the slot's plain text: the placeholder sits a step dimmer
    /// (ink-4, the search-field placeholder tone); everything else reads in
    /// the usual second-line fg-muted. The byline's ask runs a step brighter at
    /// fg-muted while its result uses this.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn ink(self, palette: &aui_tokens::Palette) -> gpui::Hsla {
        match self {
            SecondLineKind::Placeholder => palette.ink_4,
            _ => palette.fg_muted,
        }
    }
}

/// Whether the legacy meta tags (or activity) give the row a second line:
/// the repo/branch tags, meta items, provider marks, the pin, or the
/// activity sentence. Mirrors the render below, so the kind and the row
/// cannot disagree about when the legacy line exists.
#[cfg_attr(not(test), expect(dead_code))]
fn has_legacy_second_line(s: &SessionSummary) -> bool {
    s.repo.is_some() || s.branch.is_some() || !s.meta.is_empty() || !s.providers.is_empty() || s.pinned || s.activity.is_some()
}

/// The meta line: tags, marks and extra items, one line, truncating.
fn meta_line(p: &aui_tokens::Palette, role: TextRole, items: Vec<gpui::AnyElement>, cx: &App) -> Div {
    h_flex().w_full().min_w(px(0.0)).overflow_hidden().gap(px(META_GAP)).ui(role, cx).text_color(p.fg_muted).whitespace_nowrap().children(items)
}

fn meta_items(p: &aui_tokens::Palette, s: &SessionSummary, branch_max: f32) -> Vec<gpui::AnyElement> {
    let mut items: Vec<gpui::AnyElement> = Vec::new();
    if let Some(repo) = &s.repo {
        items.push(tag(repo.clone()).into_any_element());
    }
    if let Some(branch) = &s.branch {
        items.push(tag(branch.clone()).truncate(branch_max).into_any_element());
    }
    for item in &s.meta {
        items.push(match item {
            MetaItem::Text(t) => div().child(t.clone()).into_any_element(),
            MetaItem::Tag(t) => tag(t.clone()).into_any_element(),
            MetaItem::Danger(t) => div().text_color(p.danger).child(t.clone()).into_any_element(),
            MetaItem::Warning(t) => div().text_color(p.warning).child(t.clone()).into_any_element(),
        });
    }
    if !s.providers.is_empty() {
        let mut marks = h_flex().flex_none();
        for (i, provider) in s.providers.iter().enumerate() {
            let mark = provider_mark(*provider).size(px(META_MARK));
            marks = marks.child(if i == 0 { div().child(mark) } else { div().ml(px(-MARK_OVERLAP)).child(mark) });
        }
        items.push(marks.into_any_element());
    }
    items
}

fn activity_line(p: &aui_tokens::Palette, id: &ElementId, s: &SessionSummary, role: TextRole, max: Option<f32>, cx: &App) -> Option<Div> {
    let activity = s.activity.as_ref()?;
    let (color, glyph): (gpui::Hsla, Option<gpui::AnyElement>) = match activity.kind {
        ActivityKind::Working => (p.fg_muted, Some(spinner((id.clone(), "activity-spinner")).size(px(ACTIVITY_SPINNER)).into_any_element())),
        ActivityKind::Waiting => (p.warning, Some(icon(IconName::Shield).size(px(ACTIVITY_ICON)).color(p.warning).into_any_element())),
        ActivityKind::Failed => (p.danger, None),
        ActivityKind::Plain => (p.fg_muted, None),
    };
    let mut text = div().min_w(px(0.0)).truncate().child(activity.text.clone());
    if let Some(max) = max {
        text = text.max_w(px(max));
    }
    Some(meta_line(p, role, Vec::new(), cx).text_color(color).children(glyph).child(text))
}

/// Option B's context line: which second line the compact row draws.
///
/// Priority: [`SessionSummary::attention`] (the approval command or pending
/// question) first, then the [`Byline`] two-liner / preview / placeholder,
/// then `project · branch`, then the legacy meta tags, else empty space —
/// and the line keeps its height in every state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextLineKind {
    /// The approval command or pending question, verbatim.
    Attention,
    /// Muted placeholder text.
    Placeholder,
    /// One line of preview text.
    Preview,
    /// Last ask plus last result on the one line.
    Byline,
    /// `project · branch` (or whichever half exists).
    Project,
    /// The legacy meta tags (and activity sentence), one truncating line.
    Meta,
    /// Nothing to show: empty space keeping the line height.
    Empty,
}

/// Which context line `summary` draws. Presence wins over content: an
/// explicitly set [`Byline`] or `attention` keeps its kind even when empty,
/// so the kind and the row cannot disagree.
pub fn context_line_kind(summary: &SessionSummary) -> ContextLineKind {
    if summary.attention.is_some() {
        return ContextLineKind::Attention;
    }
    match &summary.byline {
        Some(Byline::Placeholder(_)) => ContextLineKind::Placeholder,
        Some(Byline::Preview(_)) => ContextLineKind::Preview,
        Some(Byline::TwoLines { .. }) => ContextLineKind::Byline,
        None if summary.repo.is_some() || summary.branch.is_some() => ContextLineKind::Project,
        None if has_non_project_legacy(summary) => ContextLineKind::Meta,
        None => ContextLineKind::Empty,
    }
}

impl ContextLineKind {
    /// Slot height in lines: one in every state, so a Two-density row is
    /// its title plus this context line — two lines tall.
    pub fn lines(self) -> u8 {
        1
    }

    /// Every state ellipsizes at the row's width…
    pub fn truncate(self) -> bool {
        true
    }

    /// …and none wraps onto another line.
    pub fn wraps(self) -> bool {
        false
    }
}

/// Legacy second-line content other than `repo` / `branch`: meta items,
/// provider marks, the pin, or the activity sentence. Checked after the
/// `project · branch` arm of [`context_line_kind`], so the two cannot both
/// claim a row that only carries tags.
fn has_non_project_legacy(s: &SessionSummary) -> bool {
    !s.meta.is_empty() || !s.providers.is_empty() || s.pinned || s.activity.is_some()
}

/// `project · branch` for the context line: whichever half the caller set,
/// joined with a middot, or `None` when neither exists.
pub fn project_branch_text(summary: &SessionSummary) -> Option<SharedString> {
    match (&summary.repo, &summary.branch) {
        (Some(repo), Some(branch)) => Some(format!("{repo} · {branch}").into()),
        (Some(repo), None) => Some(repo.clone()),
        (None, Some(branch)) => Some(branch.clone()),
        (None, None) => None,
    }
}

/// What the compact row's trailing slot draws: the caller's relative time,
/// or the state verb when the session waits on the person or has failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTrailing {
    /// The caller's relative time (`49m`), muted.
    Age,
    /// Waiting on the person, in the warning colour.
    NeedsApproval,
    /// Failed, in the danger colour.
    Failed,
}

/// Which trailing slot `summary` draws. Failure wins over waiting; anything
/// else reads the age. Mirrors the render, so the kind and the row cannot
/// disagree.
pub fn row_trailing_kind(summary: &SessionSummary) -> RowTrailing {
    let failed = summary.state == aui_tokens::AgentState::Failed
        || summary.status.as_ref().is_some_and(|s| s.kind == RowStatusKind::Failed);
    if failed {
        return RowTrailing::Failed;
    }
    let waiting = summary.state == aui_tokens::AgentState::Waiting
        || summary
            .status
            .as_ref()
            .is_some_and(|s| matches!(s.kind, RowStatusKind::NeedsApproval | RowStatusKind::Asked));
    if waiting {
        return RowTrailing::NeedsApproval;
    }
    RowTrailing::Age
}

impl RowTrailing {
    /// The slot's words: the age, or the state verb.
    pub fn text(self, summary: &SessionSummary) -> SharedString {
        match self {
            RowTrailing::Age => summary.elapsed.clone(),
            RowTrailing::NeedsApproval => SharedString::from("Needs approval"),
            RowTrailing::Failed => SharedString::from("Failed"),
        }
    }

    /// The slot's ink: muted for the age, the state colour otherwise.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn ink(self, palette: &aui_tokens::Palette) -> gpui::Hsla {
        match self {
            RowTrailing::Age => palette.fg_muted,
            RowTrailing::NeedsApproval => palette.warning,
            RowTrailing::Failed => palette.danger,
        }
    }
}

impl RenderOnce for SessionRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let s = self.session;

        let dot = div().flex_none().w(px(DOT_COL)).mt(px(DOT_TOP)).child(status_dot((id.clone(), "dot"), s.state).pulse(s.pulse));
        let name_role = TextRole::Body;
        let name = div().flex_1().min_w(px(0.0)).ui(name_role, cx).medium().text_color(p.ink).truncate().child(s.name.clone());
        let time = div()
            .flex_none()
            .mt(px(TIME_TOP))
            .mono(TextRole::Caption, cx)
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(p.fg_muted)
            .hide_on_hover(!self.show_actions)
            .child(s.elapsed.clone());

        let mut lines = v_flex().flex_1().min_w(px(0.0)).gap(px(self.row_gap));
        lines = lines.child(h_flex().w_full().items_start().gap(px(COL_GAP)).child(name).child(time));
        let mut items = meta_items(&p, &s, self.branch_max);
        if s.pinned {
            items.insert(0, pin_mark(&p));
        }
        if !items.is_empty() {
            lines = lines.child(meta_line(&p, TextRole::Caption, items, cx));
        }
        // `.meta .trunc{max-width}` applies to the activity sentence too.
        let activity_max = self.activity_max.or(Some(self.branch_max));
        if let Some(activity) = activity_line(&p, &id, &s, TextRole::Caption, activity_max, cx) {
            lines = lines.child(activity);
        }

        let mut row = h_flex()
            .id(id.clone())
            .relative()
            .w_full()
            .items_start()
            .gap(px(COL_GAP))
            .py(px(PAD_Y))
            .pl(px(if self.nested { CHILD_ROW_PAD_LEFT } else { PAD_X }))
            .pr(px(PAD_X))
            .mt(px(MARGIN_Y))
            .mb(px(self.margin_bottom))
            .mx(px(self.margin_x))
            .rounded(px(scale::R_MD))
            .paint_states(StatePaint::new().selected(self.selected).pressable(false), &p)
            .hover_group()
            .cursor_pointer()
            .child(dot)
            .child(lines);

        if s.unread {
            row = row.child(
                div()
                    .absolute()
                    .left(px(UNREAD_LEFT))
                    .top(gpui::relative(0.5))
                    .mt(px(-UNREAD_H / 2.0))
                    .w(px(UNREAD_W))
                    .h(px(UNREAD_H))
                    .rounded(px(UNREAD_R))
                    .bg(p.accent),
            );
        }

        if self.show_actions {
            let actions = self.actions.clone().unwrap_or_else(|| RowAction::ALL.to_vec());
            row = row.child(action_tray(&id, &s.id, &actions, s.pinned, &self.on_action, cx));
        }

        if let Some(on_select) = self.on_select.clone() {
            let key = s.id.clone();
            // On press, not release, as Zed does: the session swaps a click's
            // 60-120 ms earlier (perf audit 2026-10-16).
            row = row.on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| on_select(&key, w, cx));
        }

        if s.children.is_empty() {
            return row.into_any_element();
        }
        let mut children = v_flex()
            .ml(px(CHILD_INDENT))
            .pl(px(CHILD_PAD))
            .border_l_1()
            .border_color(p.line);
        for (i, child) in s.children.into_iter().enumerate() {
            let child_id: ElementId = indexed_child(&id, "child-", i);
            let mut r = session_row(child_id, child)
                .nested()
                .row_gap(self.row_gap)
                .branch_max(self.branch_max)
                .show_actions(self.show_actions);
            r.margin_bottom = self.margin_bottom;
            if let Some(h) = self.on_select.clone() {
                r = r.on_select(move |k, w, cx| h(k, w, cx));
            }
            if let Some(h) = self.on_action.clone() {
                r = r.on_action(move |k, a, w, cx| h(k, a, w, cx));
            }
            children = children.child(r);
        }
        v_flex().mx(px(self.margin_x)).child(row.mx(px(0.0))).child(children).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aui_tokens::{Palette, ThemeKind};

    fn summary(id: &str) -> SessionSummary {
        SessionSummary::new(id, id, aui_tokens::AgentState::Idle, "1h")
    }

    /// The four second-line states, as the gallery's sidebar card shows them:
    /// title only, placeholder, one-line preview, two-line byline.
    fn four_states() -> [SessionSummary; 4] {
        [
            summary("blank"),
            summary("titling").placeholder("Working…"),
            summary("preview").preview("Fixed the flaky checkout test"),
            summary("byline").byline("tighten address validation", "patched the validator"),
        ]
    }

    /// Every state reserves exactly one second line, so each row is its title
    /// plus this line — two lines tall, dots on their rhythm — whether the
    /// caller passes `Some(text)`, `None`, or empty.
    #[test]
    fn every_state_reserves_exactly_one_second_line() {
        let kinds: Vec<SecondLineKind> = four_states().iter().map(second_line_kind).collect();
        assert_eq!(
            kinds,
            vec![SecondLineKind::Empty, SecondLineKind::Placeholder, SecondLineKind::Preview, SecondLineKind::Byline],
            "each state maps to its own kind"
        );
        for kind in kinds {
            assert_eq!(kind.lines(), 1, "{kind:?} keeps one second line");
        }
        // `None`, empty and blank all read as empty space, never a collapsed row.
        assert_eq!(second_line_kind(&summary("none")), SecondLineKind::Empty);
        assert_eq!(second_line_kind(&summary("empty").preview("")), SecondLineKind::Preview);
        assert_eq!(second_line_kind(&summary("empty2").placeholder("")), SecondLineKind::Placeholder);
        assert_eq!(second_line_kind(&summary("empty3").byline("", "")), SecondLineKind::Byline);
    }

    /// Legacy callers that pass only the meta preview keep their line: tags,
    /// the pin, and the activity sentence all still count as a second line.
    #[test]
    fn legacy_meta_tags_keep_their_second_line() {
        assert_eq!(second_line_kind(&summary("repo").repo("acme-web")), SecondLineKind::Meta);
        assert_eq!(
            second_line_kind(&summary("meta").meta(MetaItem::Text("PR #2491 open".into()))),
            SecondLineKind::Meta
        );
        assert_eq!(
            second_line_kind(&summary("activity").activity(ActivityKind::Working, "running tests")),
            SecondLineKind::Meta
        );
        assert_eq!(second_line_kind(&summary("pinned").pinned()), SecondLineKind::Meta);
        // An explicit byline wins the slot over legacy tags.
        assert_eq!(
            second_line_kind(&summary("both").meta(MetaItem::Text("PR #2491 open".into())).preview("new words")),
            SecondLineKind::Preview
        );
    }

    /// The line ellipsizes at the row's width and never wraps onto another
    /// line — in every state, and for a byline far longer than any sidebar
    /// width the round-5 work supports (240–520 px).
    #[test]
    fn the_second_line_truncates_and_never_wraps() {
        let long = "tighten address validation and add coverage for non-US postal codes across every checkout form";
        let states = [
            summary("blank"),
            summary("titling").placeholder(format!("{long}…")),
            summary("preview").preview(long),
            summary("byline").byline(long, long),
        ];
        for s in &states {
            let kind = second_line_kind(s);
            assert!(kind.truncate(), "{kind:?} ellipsizes at the row's width");
            assert!(!kind.wraps(), "{kind:?} never wraps to a third line");
        }
    }

    /// The placeholder reads dimmer than ordinary preview text, in both
    /// themes: ink-4 against the second line's usual fg-muted.
    #[test]
    fn placeholder_is_dimmer_than_preview_in_both_themes() {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let p: Palette = Palette::for_kind(theme);
            assert_eq!(SecondLineKind::Placeholder.ink(&p), p.ink_4, "placeholder ink in {theme:?}");
            assert_eq!(SecondLineKind::Preview.ink(&p), p.fg_muted, "preview ink in {theme:?}");
            assert_eq!(SecondLineKind::Byline.ink(&p), p.fg_muted, "byline result ink in {theme:?}");
            assert_ne!(
                SecondLineKind::Placeholder.ink(&p),
                SecondLineKind::Preview.ink(&p),
                "placeholder differs from preview in {theme:?}"
            );
        }
    }

    /// Option B's context priority: attention first, then the byline the
    /// owner kept, then preview, then `project · branch`, then legacy meta,
    /// else empty space that still holds the line.
    #[test]
    fn context_line_priority_is_attention_byline_preview_project_meta_empty() {
        assert_eq!(context_line_kind(&summary("none")), ContextLineKind::Empty);
        assert_eq!(
            context_line_kind(&summary("meta").meta(MetaItem::Text("PR #2491 open".into()))),
            ContextLineKind::Meta
        );
        assert_eq!(context_line_kind(&summary("proj").repo("acme-web").branch("main")), ContextLineKind::Project);
        assert_eq!(context_line_kind(&summary("proj-only").branch("main")), ContextLineKind::Project);
        assert_eq!(context_line_kind(&summary("prev").preview("Fixed it")), ContextLineKind::Preview);
        assert_eq!(context_line_kind(&summary("ph").placeholder("Working…")), ContextLineKind::Placeholder);
        assert_eq!(context_line_kind(&summary("bl").byline("ask", "result")), ContextLineKind::Byline);
        // Attention wins over everything on the context line.
        assert_eq!(
            context_line_kind(&summary("att").byline("ask", "result").preview("x").repo("p").attention("sudo apt install notifierd")),
            ContextLineKind::Attention
        );
        // The byline survives: TwoLines still wins over preview-shaped and
        // project-shaped fallbacks.
        assert_eq!(
            context_line_kind(&summary("both").preview("new words").byline("ask", "result")),
            ContextLineKind::Byline
        );
        assert_eq!(
            context_line_kind(&summary("bp").repo("acme-web").byline("ask", "result")),
            ContextLineKind::Byline
        );
        // `project · branch` joins with a middot.
        assert_eq!(project_branch_text(&summary("none")), None);
        assert_eq!(
            project_branch_text(&summary("pb").repo("acme-web").branch("feature/checkout-flow-v2")),
            Some("acme-web · feature/checkout-flow-v2".into())
        );
    }

    /// Option B's status vocabulary: the caller supplies the variable words,
    /// the library owns the sentence, colour and weight.
    #[test]
    fn status_vocabulary_and_colours_come_from_tokens() {
        use crate::nav::{RowStatus, RowStatusKind};
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let p: Palette = Palette::for_kind(theme);
            let text = |kind: RowStatusKind, detail: &str| RowStatus::new(kind, detail).text();
            assert_eq!(text(RowStatusKind::Working, "14m"), "Working · 14m");
            assert_eq!(text(RowStatusKind::NeedsApproval, ""), "Needs approval");
            assert_eq!(text(RowStatusKind::Asked, "Which bucket for staging?"), "Asked: \"Which bucket for staging?\"");
            assert_eq!(text(RowStatusKind::Settled, "12m · 5 turns"), "Settled · 12m · 5 turns");
            assert_eq!(text(RowStatusKind::Failed, "1h"), "Failed · 1h");
            assert_eq!(text(RowStatusKind::WaitsForLead, ""), "Waits for its lead");
            assert_eq!(text(RowStatusKind::NoReply, ""), "No reply yet");
            assert_eq!(text(RowStatusKind::NoReply, "2d"), "No reply yet · 2d");
            assert_eq!(RowStatus::new(RowStatusKind::Working, "14m").ink(&p), p.accent_ink, "working ink in {theme:?}");
            assert_eq!(
                RowStatus::new(RowStatusKind::NeedsApproval, "").ink(&p),
                p.warning,
                "approval ink in {theme:?}"
            );
            assert_eq!(RowStatus::new(RowStatusKind::Asked, "q").ink(&p), p.warning, "asked ink in {theme:?}");
            assert_eq!(RowStatus::new(RowStatusKind::Settled, "x").ink(&p), p.fg_muted, "settled ink in {theme:?}");
            assert_eq!(RowStatus::new(RowStatusKind::Failed, "x").ink(&p), p.danger, "failed ink in {theme:?}");
            assert_eq!(RowStatus::new(RowStatusKind::NoReply, "").ink(&p), p.fg_muted, "no-reply ink in {theme:?}");
        }
    }

    /// Every row state the sidebar shows: working, waiting on approval,
    /// waiting with a question, settled, failed, quiet, and blank.
    fn all_states() -> Vec<SessionSummary> {
        use crate::nav::RowStatusKind;
        vec![
            summary("working").repo("acme-web").branch("feature/checkout-flow-v2").status(RowStatusKind::Working, "14m"),
            summary("approval").attention("sudo apt install notifierd").status(RowStatusKind::NeedsApproval, ""),
            summary("asked").preview("Refresh the session tokens").status(RowStatusKind::Asked, "Which bucket for staging?"),
            summary("settled")
                .byline("Draft the cart recovery email", "Drafted three variants")
                .status(RowStatusKind::Settled, "12m · 5 turns"),
            summary("failed").byline("Add the observability tiles", "2 tests failed").status(RowStatusKind::Failed, "1h"),
            summary("empty").repo("acme-internal").branch("fix/webhook-retry").status(RowStatusKind::NoReply, "2d"),
            summary("blank"),
        ]
    }

    /// The trailing slot carries the age, or the state verb in the state
    /// colour: "Needs approval" when waiting, "Failed" when failed.
    /// Failure wins when both apply; the age reads muted.
    #[test]
    fn trailing_slot_carries_age_or_state() {
        use crate::nav::RowStatusKind;
        use aui_tokens::AgentState;
        // The idle row reads its own age, muted.
        let idle = summary("idle");
        assert_eq!(row_trailing_kind(&idle), RowTrailing::Age);
        assert_eq!(RowTrailing::Age.text(&idle), SharedString::from("1h"));
        // Waiting (by state or by status) reads "Needs approval".
        let waiting = SessionSummary::new("w", "w", AgentState::Waiting, "3h");
        assert_eq!(row_trailing_kind(&waiting), RowTrailing::NeedsApproval);
        assert_eq!(row_trailing_kind(&summary("asked").status(RowStatusKind::Asked, "q?")), RowTrailing::NeedsApproval);
        assert_eq!(row_trailing_kind(&summary("appr").status(RowStatusKind::NeedsApproval, "")), RowTrailing::NeedsApproval);
        assert_eq!(RowTrailing::NeedsApproval.text(&waiting), SharedString::from("Needs approval"));
        // Failed (by state or by status) reads "Failed", even when waiting.
        let failed = SessionSummary::new("f", "f", AgentState::Failed, "1d");
        assert_eq!(row_trailing_kind(&failed), RowTrailing::Failed);
        assert_eq!(row_trailing_kind(&summary("fs").status(RowStatusKind::Failed, "1h")), RowTrailing::Failed);
        assert_eq!(
            row_trailing_kind(&SessionSummary::new("fw", "fw", AgentState::Waiting, "1h").status(RowStatusKind::Failed, "x")),
            RowTrailing::Failed,
            "failure wins over waiting"
        );
        assert_eq!(RowTrailing::Failed.text(&failed), SharedString::from("Failed"));
        // Ink: muted age, warning wait, danger failure — in both themes.
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let p: Palette = Palette::for_kind(theme);
            assert_eq!(RowTrailing::Age.ink(&p), p.fg_muted, "age ink in {theme:?}");
            assert_eq!(RowTrailing::NeedsApproval.ink(&p), p.warning, "waiting ink in {theme:?}");
            assert_eq!(RowTrailing::Failed.ink(&p), p.danger, "failed ink in {theme:?}");
        }
    }

    /// The context line keeps its line in every state — title plus context,
    /// each truncating, none wrapping — including the empty states that hold
    /// their line as blank space.
    #[test]
    fn context_line_truncates_and_never_wraps_in_every_state() {
        for s in &all_states() {
            let context = context_line_kind(s);
            assert_eq!(context.lines(), 1, "{context:?} keeps one context line");
            assert!(context.truncate(), "{context:?} ellipsizes at the row's width");
            assert!(!context.wraps(), "{context:?} never wraps");
        }
    }
}
