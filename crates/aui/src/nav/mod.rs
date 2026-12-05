//! Sidebar: session rows in every state, the collapsed rail, the three
//! groupings (status / project / date) and their flattened rows, the
//! view-options menu and the hover detail card (cards 20–23, spec §2).

mod detail;
mod folder_drop;
mod parts;
mod project_mark;
mod rail;
mod session_row;
mod types;
mod view_menu;
mod grouping;
mod rows;

pub use detail::{
    anchored_session_detail, anchored_session_detail_at_sidebar, clamp_detail_title, detail_keys, session_detail, session_detail_side_origin,
    SessionDetail, SessionDetailData, SESSION_DETAIL_ASK_LINES, SESSION_DETAIL_ATTENTION_LINES, SESSION_DETAIL_DELAY,
    SESSION_DETAIL_GAP, SESSION_DETAIL_MAX_H, SESSION_DETAIL_TITLE_CHARS, SESSION_DETAIL_TITLE_LINES, SESSION_DETAIL_WIDTH,
};
pub use folder_drop::{folder_drop_card, FolderDropCard};
pub use project_mark::{project_mark, ProjectMark};
pub use parts::{chevron, chevron_sized, nav_item, NavItem, LEADING_BOX, NAV_GUTTER, NAV_LABEL_X};
pub use session_row::{context_line_kind, dense_field, project_branch_text, row_trailing_kind, second_line_kind, session_row, ContextLineKind, RowAction, RowTrailing, SecondLineKind, SessionRow, DENSE_FIELD_H};
pub use types::{Activity, ActivityKind, Byline, MetaItem, RowStatus, RowStatusKind, SessionSummary};
pub use rail::{rail, Rail, RailItem, RAIL_WIDTH};
pub use view_menu::{view_menu, view_submenu, view_submenu_rows, MenuRow, ViewMenu, ViewSubmenu};
pub use grouping::{DateGroup, GroupAction, Grouping, ProjectGroup, StatusGroup};
pub use rows::{ensure_row_visible, flatten_sidebar, row_index_for_session, row_session, sidebar_list_state, SessionScope, SidebarRow, SIDEBAR_OVERDRAW};
