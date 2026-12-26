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
    anchored_session_detail_at_sidebar, detail_keys, session_detail, SessionDetail, SessionDetailData,
    SESSION_DETAIL_DELAY, SESSION_DETAIL_GAP,
};
pub use folder_drop::{folder_drop_card, FolderDropCard};
pub use project_mark::{project_mark, ProjectMark};
pub use parts::{nav_item, NavItem};
pub(crate) use parts::{chevron, chevron_sized};
pub use session_row::{context_line_kind, dense_field, project_branch_text, row_trailing_kind, session_row, ContextLineKind, RowAction, RowTrailing, SessionRow};
pub use types::{Activity, ActivityKind, Byline, FinishedFold, LeadFold, MetaItem, RowStatus, RowStatusKind, SessionSummary};
pub use rail::{Rail, RailItem};
pub use view_menu::{view_menu, view_submenu_rows, MenuRow, ViewMenu, ViewSubmenu};
pub use grouping::{DateGroup, GroupAction, Grouping, ProjectGroup, StatusGroup};
pub use rows::{ensure_row_visible, flatten_sidebar, row_index_for_session, sidebar_list_state, SessionScope, SidebarRow};
pub(crate) use rows::{nested_rows, row_finished, row_session};
