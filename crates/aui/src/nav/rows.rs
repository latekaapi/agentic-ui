//! The sidebar's row model: the grouped sessions flattened into the rows of
//! a gpui `list`, so the sidebar screen ([`crate::screens::sidebar`]) lays
//! out O(visible) rows instead of every session, plus the helpers a host
//! uses to keep its `ListState` in step and to reveal a session.
//!
//! # What gpui-pre 0.3.3 `ListState` offers (verified against
//! # `src/elements/list.rs` of the vendored crate)
//!
//! - **Variable heights: yes.** Each item is measured on its own
//!   (`layout_as_root` per item, heights kept in a `SumTree`), so a group
//!   header row, a one-line session row, a two-line meta row, the 28 px fold
//!   row and the date header can all share one list. The one contract (stated
//!   at the top of `list.rs`): elements outside the scrolled area must not
//!   change height without telling the list via [`splice`](gpui::ListState::splice)
//!   or [`reset`](gpui::ListState::reset). A width change already invalidates
//!   every cached height for free (the list's `prepaint` drops all
//!   measurements when the viewport width moves). Callers whose rows are all
//!   one height should look at `UniformList` instead; the sidebar is not that
//!   (meta and activity lines wrap rows to two or three lines).
//! - **Construction:** [`new`](gpui::ListState::new) takes
//!   `(item_count, alignment, overdraw)`. Overdraw is the runway, in pixels,
//!   above and below the viewport whose items are measured though not
//!   painted: the forward pass stops at `viewport + overdraw` and a second
//!   loop measures back into the leading overdraw. The sidebar passes
//!   [`SIDEBAR_OVERDRAW`]; see [`sidebar_list_state`].
//! - **Model sync:** [`reset`](gpui::ListState::reset) replaces the whole
//!   model (drops the scroll offset and ignores scroll events until the next
//!   paint); [`splice`](gpui::ListState::splice) swaps `old_range` for
//!   `count` fresh unmeasured items and repairs the logical scroll top
//!   (an offset inside the swapped range re-anchors to the range start, one
//!   after it shifts by the delta). There is also
//!   `remeasure_items(range)`, which keeps the count and the scroll position
//!   and only drops cached heights — the right call when a row's text grows
//!   without rows being added or removed.
//! - **Scrolling:** [`scroll_by`](gpui::ListState::scroll_by) walks the
//!   height tree by pixels (clamped at zero; a negative delta leaves
//!   tail-follow mode); [`logical_scroll_top`](gpui::ListState::logical_scroll_top)
//!   returns the `(item_ix, offset_in_item)` the tree walk landed on;
//!   [`scroll_to`](gpui::ListState::scroll_to) jumps to an absolute offset
//!   (clamped into the model). Neither the programmatic calls nor `reset`
//!   fire the scroll handler.
//! - **Reveal:** [`scroll_to_reveal_item`](gpui::ListState::scroll_to_reveal_item)
//!   is minimum-move ("nearest"): an item above the viewport scrolls to the
//!   top edge, one below scrolls just enough to bring its bottom edge in,
//!   and a fully visible item leaves the offset untouched. It reads the last
//!   laid-out viewport height, so it only steers correctly once the list has
//!   laid out; [`ensure_row_visible`] wraps it with that caveat documented.
//! - **Notifications:** [`set_scroll_handler`](gpui::ListState::set_scroll_handler)
//!   fires only on wheel scrolling (the list's own bubble-phase wheel
//!   listener), reporting the visible range, the count, and whether the list
//!   is scrolled — programmatic `scroll_by` drains do not call it.
//! - **Measuring modes:** the default builds only the visible window plus
//!   overdraw each frame; `measure_all` instead measures every item on the
//!   first frame (correct scrollbar from frame one, linear upfront cost);
//!   `with_uniform_item_height` seeds every item with a height hint so the
//!   scrollbar is about right until real heights replace it. The sidebar
//!   uses the default: with 200 sessions only the visible ~15–25 rows plus
//!   the overdraw runway are built per frame.
//! - **Probes:** `bounds_for_item(ix)` (window bounds once rendered),
//!   `item_is_above_viewport` / `item_is_below_viewport` (viewport-relative
//!   answers, `None` before layout), and `viewport_bounds`.
//!
//! # Keeping the list in step
//!
//! 1. **Own the state.** Keep one `ListState` beside the sidebar model and
//!    hand a clone to the screen every frame. Build it with
//!    [`sidebar_list_state`].
//! 2. **Sync on model change.** Flatten with [`flatten_sidebar`] and keep
//!    `state.item_count() == rows.len()`: after a regroup or filter call
//!    `state.reset(rows.len())`; after a local insert/remove call
//!    `state.splice(range, count)`; after a text-only change that may move
//!    row heights call `remeasure_items(range)`.
//! 3. **Reveal.** Map the session with [`row_index_for_session`] and steer
//!    with [`ensure_row_visible`]. A session held back behind a fold has no
//!    row: expand first, then reveal. Before the first layout the viewport
//!    height is unknown, so call it for the frames until the row reports
//!    visible.

use gpui::{px, ListAlignment, ListState, SharedString};

use crate::nav::{Grouping, SessionSummary};

/// The measured-but-unpainted runway above and below the sidebar viewport.
///
/// About four rows a side at the shared 30 px row metric: enough that a fast
/// wheel burst never shows unmeasured rows, small enough that a frame still
/// builds O(visible) rows. Scroll tuning, not a visual size.
pub(crate) const SIDEBAR_OVERDRAW: f32 = 120.0;

/// Build the caller-owned [`ListState`] for a sidebar of `item_count` rows:
/// top-aligned, with the `SIDEBAR_OVERDRAW` runway.
pub fn sidebar_list_state(item_count: usize) -> ListState {
    ListState::new(item_count, ListAlignment::Top, px(SIDEBAR_OVERDRAW))
}

/// Which sessions a [`SidebarRow::Session`] points at: a status or project
/// group's, the pinned rows lifted ahead of a date grouping, or a date
/// bucket's (`dated` counts only buckets that still have rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionScope {
    /// A status group's session.
    Status,
    /// A project group's session.
    Project,
    /// A pinned session lifted into the leading group of a date grouping.
    Pinned,
    /// A date bucket's session; `dated` is the bucket's index among the
    /// buckets that still have rows.
    Date {
        /// Index among non-empty buckets.
        dated: usize,
    },
}

/// One flattened row of a sidebar grouping. Build with [`flatten_sidebar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarRow {
    /// The caption label row; emitted first when the view has a caption.
    Caption,
    /// A collapsible status header; `group` indexes the status groups.
    StatusHeader {
        /// Index into the status groups.
        group: usize,
    },
    /// A project group head; `group` indexes the project groups.
    ProjectHead {
        /// Index into the project groups.
        group: usize,
    },
    /// The leading `Pinned` header of a date grouping (only when a pinned
    /// session exists).
    PinnedHeader,
    /// A date bucket header; `group` indexes all buckets, `dated` the ones
    /// that still have rows (the key suffix).
    DateHeader {
        /// Index into all date buckets.
        group: usize,
        /// Index among buckets that still have rows.
        dated: usize,
    },
    /// One session; `group`/`session` index the source grouping (`session`
    /// always indexes the bucket's own vec, pinned or not — the row's
    /// position in the flattened vec carries which section it is in).
    Session {
        /// Which section of the grouping this row belongs to.
        scope: SessionScope,
        /// Group or bucket index in the source grouping.
        group: usize,
        /// Session index in the group's own vec.
        session: usize,
    },
    /// A row nested under its lead (a worker, a branch), right after the
    /// lead's own row: `child` indexes the lead's `children`.
    Child {
        /// Group or bucket index in the source grouping.
        group: usize,
        /// The lead's index in the group's own vec.
        session: usize,
        /// Index in the lead's children.
        child: usize,
    },
    /// The line of a lead's finished workers, among its nested rows.
    Finished {
        /// Group or bucket index in the source grouping.
        group: usize,
        /// The lead's index in the group's own vec.
        session: usize,
    },
    /// A project's "Show N more" / "Show less" row; `group` indexes the
    /// project groups.
    Fold {
        /// Index into the project groups.
        group: usize,
    },
}

/// Flatten a grouping into its rows, in render order: the caption first when
/// `caption` is set, then per group the header/head plus — for open groups
/// only — the sessions and (project only) the fold row when rows are held
/// back. Closed groups contribute only their header/head, so open/close
/// snaps.
///
/// Date groupings lift pinned sessions into a leading `Pinned` section ahead
/// of the buckets; a session the caller held back behind a fold is not in
/// the model and has no row.
pub fn flatten_sidebar(grouping: &Grouping, caption: bool) -> Vec<SidebarRow> {
    fn nest(rows: &mut Vec<SidebarRow>, group: usize, session: usize, lead: &SessionSummary) {
        rows.extend(nested_rows(lead).into_iter().map(|child| match child {
            Some(child) => SidebarRow::Child { group, session, child },
            None => SidebarRow::Finished { group, session },
        }));
    }
    let mut rows = Vec::new();
    if caption {
        rows.push(SidebarRow::Caption);
    }
    match grouping {
        Grouping::Status(groups) => {
            for (g, group) in groups.iter().enumerate() {
                rows.push(SidebarRow::StatusHeader { group: g });
                if group.open {
                    for s in 0..group.sessions.len() {
                        rows.push(SidebarRow::Session { scope: SessionScope::Status, group: g, session: s });
                    }
                }
            }
        }
        Grouping::Project(groups) => {
            for (g, group) in groups.iter().enumerate() {
                rows.push(SidebarRow::ProjectHead { group: g });
                if group.open {
                    for (s, session) in group.sessions.iter().enumerate() {
                        rows.push(SidebarRow::Session { scope: SessionScope::Project, group: g, session: s });
                        nest(&mut rows, g, s, session);
                    }
                    if group.fold.map(|(hidden, _)| hidden > 0).unwrap_or(false) {
                        rows.push(SidebarRow::Fold { group: g });
                    }
                }
            }
        }
        Grouping::Date(groups) => {
            let mut pinned: Vec<(usize, usize)> = Vec::new();
            let mut dated: Vec<usize> = Vec::new();
            for (g, group) in groups.iter().enumerate() {
                let mut rest_empty = true;
                for (s, session) in group.sessions.iter().enumerate() {
                    if session.pinned {
                        pinned.push((g, s));
                    } else {
                        rest_empty = false;
                    }
                }
                if !rest_empty {
                    dated.push(g);
                }
            }
            if !pinned.is_empty() {
                rows.push(SidebarRow::PinnedHeader);
                for (g, s) in pinned {
                    rows.push(SidebarRow::Session { scope: SessionScope::Pinned, group: g, session: s });
                    nest(&mut rows, g, s, &groups[g].sessions[s]);
                }
            }
            for (dated_ix, g) in dated.iter().enumerate() {
                rows.push(SidebarRow::DateHeader { group: *g, dated: dated_ix });
                for (s, session) in groups[*g].sessions.iter().enumerate() {
                    if !session.pinned {
                        rows.push(SidebarRow::Session {
                            scope: SessionScope::Date { dated: dated_ix },
                            group: *g,
                            session: s,
                        });
                        nest(&mut rows, *g, s, session);
                    }
                }
            }
        }
    }
    rows
}

/// The rows under a lead: its children by index, and `None` where the line of
/// its finished workers stands, before the ones it lists.
pub(crate) fn nested_rows(lead: &SessionSummary) -> Vec<Option<usize>> {
    let mut rows: Vec<Option<usize>> = (0..lead.children.len()).map(Some).collect();
    if let Some(finished) = lead.fold.and_then(|fold| fold.finished) {
        rows.insert(rows.len().saturating_sub(finished.listed), None);
    }
    rows
}

/// The lead whose finished workers `row` stands for.
pub(crate) fn row_finished<'a>(row: &SidebarRow, grouping: &'a Grouping) -> Option<&'a SessionSummary> {
    let SidebarRow::Finished { group, session } = row else { return None };
    match grouping {
        Grouping::Status(_) => None,
        Grouping::Project(groups) => groups.get(*group)?.sessions.get(*session),
        Grouping::Date(groups) => groups.get(*group)?.sessions.get(*session),
    }
}

/// The session a row stands for, a nested one included; `None` for a head,
/// a header and a fold.
pub(crate) fn row_session<'a>(row: &SidebarRow, grouping: &'a Grouping) -> Option<&'a SessionSummary> {
    let at = |group: usize, session: usize| match grouping {
        Grouping::Status(groups) => groups.get(group)?.sessions.get(session),
        Grouping::Project(groups) => groups.get(group)?.sessions.get(session),
        Grouping::Date(groups) => groups.get(group)?.sessions.get(session),
    };
    match row {
        SidebarRow::Session { group, session, .. } => at(*group, *session),
        SidebarRow::Child { group, session, child } => at(*group, *session)?.children.get(*child),
        _ => None,
    }
}

/// The flattened index of `session_id`, or `None` when the session has no
/// row: an unknown id, or a session the caller held back behind a fold
/// (expand the fold and re-flatten first). Compare against
/// `state.item_count()` before revealing: the caller must have `reset` the
/// state to the flattened length already.
pub fn row_index_for_session(rows: &[SidebarRow], grouping: &Grouping, session_id: &SharedString) -> Option<usize> {
    rows.iter().position(|row| row_session(row, grouping).is_some_and(|session| session.id == *session_id))
}

/// Steer the list so row `ix` is visible, moving the least distance that
/// shows it whole: a row above the viewport lands on the top edge, one below
/// just clears the bottom edge, and a fully visible row changes nothing
/// (gpui's `scroll_to_reveal_item` "nearest" semantics).
///
/// The reveal reads the last laid-out viewport height, so before the first
/// layout it cannot know what is visible: call on selection change and for
/// the frames after, until the row reports visible. Out-of-range indices
/// clamp in the list instead of panicking.
pub fn ensure_row_visible(state: &ListState, ix: usize) {
    state.scroll_to_reveal_item(ix);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{DateGroup, ProjectGroup, StatusGroup};
    use aui_tokens::AgentState;

    fn session(id: &str) -> SessionSummary {
        SessionSummary::new(id, id, AgentState::Idle, "1h")
    }

    fn status_grouping() -> Grouping {
        Grouping::Status(vec![
            StatusGroup::new("needs-you", "Needs you", "1", vec![session("a")]),
            StatusGroup::new("running", "Running", "2", vec![session("b"), session("c")]).closed(),
            StatusGroup::new("done", "Done", "0", Vec::new()),
        ])
    }

    /// A worker or a branch is a row of its own, right under its
    /// lead, found by its id like any other.
    #[test]
    fn a_leads_children_are_rows_under_it() {
        let mut lead = session("lead");
        lead.children = vec![session("w-1"), session("w-2")];
        let grouping = Grouping::Project(vec![ProjectGroup::new("p", "p", "2").open(vec![lead, session("other")])]);
        let rows = flatten_sidebar(&grouping, false);
        let ids: Vec<Option<String>> = rows.iter().map(|row| row_session(row, &grouping).map(|s| s.id.to_string())).collect();
        assert_eq!(ids, [None, Some("lead".into()), Some("w-1".into()), Some("w-2".into()), Some("other".into())]);
        assert_eq!(row_index_for_session(&rows, &grouping, &"w-2".into()), Some(3));
    }

    /// The line of a lead's finished workers stands after the ones that go
    /// on, before the finished ones it lists; it is no session's row.
    #[test]
    fn finished_workers_are_one_line_until_it_is_opened() {
        use crate::nav::{FinishedFold, LeadFold};
        let shown = |children: &[&str], open: bool, listed: usize| {
            let mut lead = session("lead");
            lead.children = children.iter().map(|id| session(id)).collect();
            lead.fold = Some(LeadFold { open: true, running: 1, needs_you: 0, finished: Some(FinishedFold { count: 2, open, listed }) });
            let grouping = Grouping::Project(vec![ProjectGroup::new("p", "p", "1").open(vec![lead])]);
            let rows = flatten_sidebar(&grouping, false);
            rows.iter().skip(2).map(|row| match row_finished(row, &grouping) {
                Some(lead) => lead.fold.and_then(|fold| fold.finished).unwrap().words().to_string(),
                None => row_session(row, &grouping).unwrap().id.to_string(),
            }).collect::<Vec<_>>()
        };
        assert_eq!(shown(&["going"], false, 0), ["going", "2 finished"]);
        assert_eq!(shown(&["going", "a", "b"], true, 2), ["going", "2 finished", "a", "b"]);
    }

    /// Headers survive in order and a closed group contributes only its
    /// header.
    #[test]
    fn status_order_is_stable_and_closed_groups_contribute_only_their_header() {
        let rows = flatten_sidebar(&status_grouping(), false);
        assert_eq!(
            rows,
            vec![
                SidebarRow::StatusHeader { group: 0 },
                SidebarRow::Session { scope: SessionScope::Status, group: 0, session: 0 },
                SidebarRow::StatusHeader { group: 1 },
                SidebarRow::StatusHeader { group: 2 },
            ]
        );
    }

    /// A fold row follows the visible sessions only while rows are held back;
    /// a closed group shows its head alone.
    #[test]
    fn project_folds_follow_the_visible_sessions() {
        let grouping = Grouping::Project(vec![
            ProjectGroup::new("web", "web", "8").folded(5, false).open(vec![session("a"), session("b"), session("c")]),
            ProjectGroup::new("api", "api", "3").open(vec![session("d")]),
            ProjectGroup::new("old", "old", "2"),
        ]);
        let rows = flatten_sidebar(&grouping, false);
        assert_eq!(
            rows,
            vec![
                SidebarRow::ProjectHead { group: 0 },
                SidebarRow::Session { scope: SessionScope::Project, group: 0, session: 0 },
                SidebarRow::Session { scope: SessionScope::Project, group: 0, session: 1 },
                SidebarRow::Session { scope: SessionScope::Project, group: 0, session: 2 },
                SidebarRow::Fold { group: 0 },
                SidebarRow::ProjectHead { group: 1 },
                SidebarRow::Session { scope: SessionScope::Project, group: 1, session: 0 },
                SidebarRow::ProjectHead { group: 2 },
            ]
        );
    }

    /// Pinned sessions lift ahead of the buckets in bucket order; the
    /// `dated` key suffix counts only buckets that still have rows, so an
    /// emptied bucket leaves no gap in the keys.
    #[test]
    fn date_buckets_lift_pinned_first_and_number_only_nonempty_buckets() {
        let grouping = Grouping::Date(vec![
            DateGroup::new("Today", vec![session("a").pinned(), session("b")]),
            DateGroup::new("Yesterday", vec![session("c").pinned()]),
            DateGroup::new("This week", vec![session("d")]),
        ]);
        let rows = flatten_sidebar(&grouping, false);
        assert_eq!(
            rows,
            vec![
                SidebarRow::PinnedHeader,
                SidebarRow::Session { scope: SessionScope::Pinned, group: 0, session: 0 },
                SidebarRow::Session { scope: SessionScope::Pinned, group: 1, session: 0 },
                SidebarRow::DateHeader { group: 0, dated: 0 },
                SidebarRow::Session { scope: SessionScope::Date { dated: 0 }, group: 0, session: 1 },
                SidebarRow::DateHeader { group: 2, dated: 1 },
                SidebarRow::Session { scope: SessionScope::Date { dated: 1 }, group: 2, session: 0 },
            ]
        );
    }

    /// The caption is one leading row; an empty grouping flattens to nothing
    /// (or to the caption alone).
    #[test]
    fn caption_is_one_leading_row_and_empty_groupings_flatten_to_nothing() {
        let empty = Grouping::Project(Vec::new());
        assert!(flatten_sidebar(&empty, false).is_empty());
        assert_eq!(flatten_sidebar(&empty, true), vec![SidebarRow::Caption]);
        let rows = flatten_sidebar(&status_grouping(), true);
        assert_eq!(rows[0], SidebarRow::Caption);
        assert_eq!(rows.len(), 5);
    }

    /// The selected session maps to its flattened index; a session held back
    /// behind a fold has no row until the caller expands and re-flattens.
    #[test]
    fn session_index_finds_the_selected_row_and_misses_rows_behind_a_fold() {
        let grouping = Grouping::Project(vec![
            ProjectGroup::new("web", "web", "8").folded(1, false).open(vec![session("a"), session("b")]),
        ]);
        let rows = flatten_sidebar(&grouping, true);
        assert_eq!(row_index_for_session(&rows, &grouping, &"b".into()), Some(3));
        // Held back behind the fold: no row yet.
        assert_eq!(row_index_for_session(&rows, &grouping, &"held-back".into()), None);
        // Expanded, the caller passes every session and the row appears.
        let expanded = Grouping::Project(vec![
            ProjectGroup::new("web", "web", "8").folded(1, true).open(vec![session("a"), session("b"), session("held-back")]),
        ]);
        let expanded_rows = flatten_sidebar(&expanded, true);
        assert_eq!(row_index_for_session(&expanded_rows, &expanded, &"held-back".into()), Some(4));
        // Unknown ids never match.
        assert_eq!(row_index_for_session(&expanded_rows, &expanded, &"nope".into()), None);
    }

    /// The state helper builds a top-aligned list with the sidebar overdraw.
    #[test]
    fn list_state_helper_counts_and_starts_at_the_top() {
        let state = sidebar_list_state(203);
        assert_eq!(state.item_count(), 203);
        let top = state.logical_scroll_top();
        assert_eq!(top.item_ix, 0);
    }
}
