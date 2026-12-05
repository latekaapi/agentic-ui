//! Card 23's data: the three groupings of the same sessions — status,
//! project (with nested children) and date. The sidebar screen
//! ([`crate::screens::sidebar`]) draws them; [`crate::nav::flatten_sidebar`]
//! turns one into the rows of its virtual list.

use gpui::SharedString;

use crate::nav::SessionSummary;

/// A status group: `Needs you 1`, `Running 3`, `Done 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusGroup {
    /// Stable id, reported by the toggle handler.
    pub(crate) id: SharedString,
    /// The 12 px / 600 label.
    pub(crate) label: SharedString,
    /// The mono count after the label.
    pub(crate) count: SharedString,
    /// Open: the chevron points down and the rows are visible.
    pub(crate) open: bool,
    /// The rows under the header.
    pub sessions: Vec<SessionSummary>,
}

impl StatusGroup {
    /// An open group with `sessions` under it.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        count: impl Into<SharedString>,
        sessions: Vec<SessionSummary>,
    ) -> Self {
        Self { id: id.into(), label: label.into(), count: count.into(), open: true, sessions }
    }

    /// Closes the group.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn closed(mut self) -> Self {
        self.open = false;
        self
    }
}

/// What a project group row's hover tray asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupAction {
    /// The `Plus` button: start a session in this project.
    New,
    /// The `Dots` button: open this project's menu.
    Menu,
    /// The "Show N more" / "Show less" row: show the rows the caller held
    /// back, or hide them again.
    ToggleMore,
}

/// A project group: the `.pj` row and the sessions (and their children) below.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectGroup {
    /// Stable id, reported by the toggle handler.
    pub id: SharedString,
    /// The project name.
    pub name: SharedString,
    /// The mono count at the right.
    pub count: SharedString,
    /// Open: folder-open icon, chevron rotated, rows visible.
    pub open: bool,
    /// Muted (`Archived`, `Other workspaces`): fg-muted at weight 500, and the
    /// folder glyph stays even when a mark is set.
    pub muted: bool,
    /// The project's mark: its initial and label colour, drawn in the
    /// leading box when set. Unset by default: the row is plain.
    pub mark: Option<(SharedString, gpui::Hsla)>,
    /// The trailing mono text before the count (the branch).
    pub trailing: Option<SharedString>,
    /// The rolled-up agent state: the strongest state among the group's
    /// sessions, which the caller ranks. The sidebar draws it in the
    /// header's trailing slot while the group is closed (an open group's
    /// rows each show their own).
    pub state: Option<aui_tokens::AgentState>,
    /// The rolled-up unread: some session in the group finished unread and
    /// nothing stronger is happening there ([`Self::state`] idle).
    pub unread: bool,
    /// Draw the collapse chevron in the leading box (off: the row is a plain
    /// label whose first glyph starts at the leading centre).
    pub chevron: bool,
    /// Kept for compatibility; no longer needed to see the mark:
    /// [`Self::current`] alone draws it.
    pub current_bar: bool,
    /// The rows under the project row.
    pub sessions: Vec<SessionSummary>,
    /// A folded group: `(held_back, expanded)`. When `held_back > 0` a
    /// "Show N more" / "Show less" row follows the sessions; the library
    /// never decides how many rows to show — the caller passes the rows it
    /// wants visible and the count it held back.
    pub fold: Option<(usize, bool)>,
    /// The project the open session belongs to: the name reads like every
    /// other project, and a 2 px accent bar sits at the row's left edge —
    /// beside the rolled-up state bar when one is set, never instead of it.
    /// One group at a time; the caller decides which.
    pub current: bool,
}

impl ProjectGroup {
    /// A closed, unmuted project.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, count: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            count: count.into(),
            open: false,
            muted: false,
            mark: None,
            trailing: None,
            state: None,
            unread: false,
            chevron: false,
            current_bar: false,
            sessions: Vec::new(),
            fold: None,
            current: false,
        }
    }

    /// Opens the project and gives it its sessions.
    pub fn open(mut self, sessions: Vec<SessionSummary>) -> Self {
        self.open = true;
        self.sessions = sessions;
        self
    }

    /// Mutes the row (`Archived`, `Other workspaces`).
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    /// Draws the project's mark in the leading box. Unset by default: the
    /// row is plain.
    #[expect(dead_code)]
    pub(crate) fn mark(mut self, initial: impl Into<SharedString>, colour: gpui::Hsla) -> Self {
        self.mark = Some((initial.into(), colour));
        self
    }

    /// Sets the trailing mono text before the count (the branch).
    pub fn trailing(mut self, text: impl Into<SharedString>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// Sets the rolled-up agent state (see [`Self::state`]).
    pub fn state(mut self, state: aui_tokens::AgentState) -> Self {
        self.state = Some(state);
        self
    }

    /// Marks the rolled-up unread (see [`Self::unread`]).
    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    /// Folds a long group: `hidden` rows are held back and `expanded`
    /// picks the row's label ("Show {hidden} more" / "Show less").
    /// The caller passes the rows it wants visible in [`Self::open`] and
    /// the count it held back here; clicking the row reports
    /// [`GroupAction::ToggleMore`].
    pub fn folded(mut self, hidden: usize, expanded: bool) -> Self {
        self.fold = Some((hidden, expanded));
        self
    }

    /// Marks this as the project the open session belongs to. The name is
    /// unchanged; the 2 px accent mark draws from this alone.
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Draws the collapse chevron in the leading box; the label follows at
    /// [`NAV_LABEL_X`]. Off by default: the row is a plain label starting
    /// at the leading centre.
    #[expect(dead_code)]
    pub(crate) fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    /// Kept for compatibility; the mark draws from [`Self::current`] alone,
    /// so new callers can leave this off.
    #[expect(dead_code)]
    pub(crate) fn current_bar(mut self, current_bar: bool) -> Self {
        self.current_bar = current_bar;
        self
    }
}

/// A date group: the `.dg` label header with its hairline rule, and the flat
/// rows under it.
#[derive(Debug, Clone, PartialEq)]
pub struct DateGroup {
    /// `Today`, `Yesterday`, `This week`.
    pub label: SharedString,
    /// The rows under the header.
    pub sessions: Vec<SessionSummary>,
}

impl DateGroup {
    /// A date group.
    pub fn new(label: impl Into<SharedString>, sessions: Vec<SessionSummary>) -> Self {
        Self { label: label.into(), sessions }
    }
}

/// How the sidebar groups its sessions. The variant carries the groups,
/// because each grouping has its own header shape.
#[derive(Debug, Clone, PartialEq)]
pub enum Grouping {
    /// Collapsible status groups with a chevron header.
    Status(Vec<StatusGroup>),
    /// Project rows with nested sessions and child sessions.
    Project(Vec<ProjectGroup>),
    /// Flat rows under date label headers.
    Date(Vec<DateGroup>),
}
