//! Workbench: the right pane's parts — terminal tabs and dock, the page's
//! nav row and annotator, changes and diffs, the file tree, code and
//! markdown views, and the pane's own chrome.

mod browser;
mod changes;
mod code_view;
mod files;
mod line_select;
mod output_view;
mod page;
mod pane;
mod terminal_dock;

pub use browser::{note_field, note_popover, Annotation, AnnotatorAction, BrowserAction, NoteAction, NotePopover};
pub use terminal_dock::{terminal_dock, terminal_tabs, TermTab, TerminalDock, TerminalDockAction, TerminalTabs, TerminalTabsAction};
/// The segmented control moved to [`crate::data`]; re-exported here because
/// the app imports it from this path.
pub use crate::data::{segmented, Segmented};
pub use files::{file_tree, FileNode, FileTree, FileTreeAction, FileTreeMenu, GitBadge};
pub use changes::{
    ahead_behind, base_and_head, base_picker, branch_label, draft_checkbox, form_field, well_input, change_letter, change_row, diff_fold, changes_caption, commit_foot, commit_frame, commit_message_view,
    diff_body, diff_quote, diff_rows, hook_failed_note, hunk_new_start, hunk_old_range, pr_card, primary_action, split_path, text_action, unchanged_between, ChangeRow,
    DiffBody, DiffQuote, DiffSide, PrState, CHANGE_FOLDER_MIN_WIDTH,
};
pub use line_select::{clamp_lines, line_bar_top, line_quote_bar, line_range, line_selection_bar, press_range, selected_lines, LineSelectGeometry, LineSpan, SelectLinesHandler};
pub use code_view::{code_skeleton, code_view, markdown_view, reveal_top_row, selectable_markdown_view, CodeView, DocumentHost, REVEAL_LEAD_LINES};
pub use output_view::{group_thousands, image_facts, image_missing, image_view, output_fetching, output_title, output_view, OutputView, OUTPUT_LINE_CAP};
pub use page::{
    address_field_frame, address_frame, agent_pill, annotate_outline, annotate_pin, no_page_state, notes_panel, notes_panel_with, NotePick, page_address, page_error_state,
    page_address_left, page_menu, page_nav_compact, page_nav_narrow, page_nav_row, page_nav_row_with, recent_menu_width, PageMenuTools, recent_pages_chevron, RECENT_MENU_TOP, recent_pages_menu, split_url, PageNavAction, PageNavExtras, PageNote, RecentClose, RecentRow, RecentSelect, PAGE_NAV_COMPACT, PAGE_NAV_H, PAGE_NAV_NARROW,
};
pub use pane::{
    pane_action, pane_controls, PANE_CONTROLS_W, pane_strip, pane_subheader, pane_tabs, pane_toggle, pushed_row, pushed_row_with, secondary_action, skeleton_bar, skeleton_rows,
    state_block, strip_moving, strip_position, strip_visible, filter_bar, field_border, PaneControls, PaneStrip, PaneTab, PaneTabs, PushedRow, StateBlock,
    STRIP_GAP, STRIP_SLIDE,
};
