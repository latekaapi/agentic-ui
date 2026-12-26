//! Transcript: markers, user and assistant turns with streaming reveal,
//! thinking block, activity group, tool cards and bodies, approval,
//! question / plan / todo, code and diff blocks, summary / error / status
//! rows (cards 30–38).

mod activity;
#[cfg(test)]
mod hotpath_bench;
mod ansi;
mod approval;
mod caps;
mod card;
mod code;
mod controls;
mod handoff;
mod find;
mod item;
mod markdown;
mod markdown_stream;
mod memo;
mod marker;
mod plan;
mod question;
mod selectable;
mod status;
mod summary;
mod workers;
mod goal;
mod syntax;
mod thinking;
mod todo;
mod tool_card;
mod tool_group;
mod turn_fold;
mod prose;
mod quiet_row;
mod quote_bar;
mod turns;

pub use crate::data::{arm_ax_probe, record_ax_label, take_ax_labels};
pub use activity::{activity_group, ActivityGroup};
pub(crate) use card::transcript_card;
pub use quiet_row::{quiet_row, quiet_status_row, QuietRow, QUIET_ROW_BLEED, quiet_row_h};
pub use thinking::{thinking_block, ThinkingBlock};
pub use prose::{prose, ProseStyle};
pub(crate) use prose::{caret_top_in_line, CARET_H, CARET_MARGIN_LEFT, CARET_W};
pub use markdown::{code_file_candidate, CodeLinkProbe, document_find_selection, document_selected_text, document_source_lines, markdown, markdown_fences, message_select_all, parse_markdown, parse_markdown_settled, parsed_markdown, Block, Block as MarkdownBlock, LinkHandler, LinkTarget, ListItem, ListMarker, Markdown, MarkdownFence, Span, Span as MarkdownSpan, TableAlign};
pub(crate) use markdown::{
    last_block_runs, markdown_selected_text, markdown_selected_text_settled,
    message_selected_text, message_selected_text_settled,
};
pub use markdown_stream::MarkdownStream;
pub use find::{markdown_find, FindMark, MarkdownMatch};
pub use selectable::{MessageSelection, SelectionEndpoint, SelectionKey, SpanEvent, SpanSession, TextSelection};
pub(crate) use selectable::{SelectionHandler, SpanHandler};
pub use marker::{marker_row, HandOff, MarkerRow};
pub use quote_bar::{quote_bar, quote_bar_top, selection_bar};
pub(crate) use quote_bar::QUOTE_BAR_H;
pub use turns::{assistant_turn, quote_code, quote_location, quote_meta, quote_meta_with_note, quote_note, quote_source_line, format_age, AnnotationBatch, AnnotationNote, turn_span_selected_text, user_turn, AssistantTurn, AssistantTurnAction, UserTurn, UserTurnAction, COPY_HOLD, TURN_RAIL_H};
pub(crate) use ansi::{parse_ansi, AnsiSpan};
pub use tool_card::{
    output_text, arm_chip_probe, format_duration, take_drawn_chips, tool_card, ToolCard, ToolCardIntent,
};
pub use tool_group::{
    tool_group, ToolGroup, ToolGroupData, ToolGroupIntent,
};
pub use turn_fold::{
    live_activity_row, turn_fold, turn_fold_elapsed, LiveActivityRow, TurnFold, TurnFoldIntent,
};
pub use approval::{approval_card, ApprovalCard};
pub use handoff::{
    provider_icon, default_handoff_steps, handoff_card, handoff_confirm, handoff_marker,
    handoff_confirm_destination, HandoffCard, HandoffIntent, HandoffStep, HandoffStepState,
    HANDOFF_CONFIRM_WIDTH, HANDOFF_FRESH_NOTE,
};
pub use question::{answered_row, question_card, settled_question_text, AnsweredRow, QuestionCard, QuestionOutcome, Wizard};
pub use item::{
    generic_item_card, goal_card, GenericItemCard, GenericItemIntent, GoalCard,
};
pub use plan::{plan_card, PlanCard};
pub use todo::{todo_list, TodoList};
pub use code::{code_block, diff_block, CodeBlock, CodeBlockAction, DiffBlock, DiffBlockAction, DiffNote};
pub(crate) use syntax::syntax_runs_in;
pub use summary::{summary_card, SummaryAction, SummaryCard};
pub use goal::{goal_offer, goal_pill, GoalAction, GoalOffer, GoalOfferAction, GoalPill, GoalPillModel, GoalPillState};
pub use workers::{criteria_card, own_task_card, workers_block, workers_headline, CriteriaCard, CriteriaTask, CriterionLine, CriterionState, OwnTask, OwnTaskCard, TaskScreens, WorkerRow, WorkerState, WorkersAction, WorkersBlock};
pub use status::{error_card, jump_pill, needs_you_banner, retry_row, status_row, ErrorCard, JumpPill, NeedsYouBanner, RetryRow, StatusLead, StatusRow};
