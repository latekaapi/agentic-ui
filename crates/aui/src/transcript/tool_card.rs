//! Tool call cards: one header for every tool — the
//! status glyph (a success check, a danger ✕, or the spinner), the verb in
//! the foreground, the target in mono muted, and at the right the result and
//! the duration in faint mono and the chevron — and a body per tool: shell
//! output and a read file on the Well, the unified diff on the card's own
//! Raised, search hits, web results, the browser strip with its click ring,
//! the sub-agent's lines and the MCP parameters. No buttons: the header is
//! the toggle, and a long body's "N more lines" row expands it in place.

use aui_motion::{looping, Loop};
use aui_tokens::TextRole;
use aui_protocol::{Block, DiffKind, DiffStat, ToolBody, ToolStatus, Turn};
use aui_tokens::{scale, ActiveAui, AuiStyled, Easing, Palette};
use gpui::{div, prelude::*, px, relative, App, ElementId, IntoElement, SharedString, StyledText, Window};
use gpui_kit::base::{h_flex, v_flex};
use std::cell::RefCell;

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::{link, record_ax_label, spinner, LinkStyle};
use crate::icons::{icon, IconName};
use crate::transcript::ansi::{ansi_runs, ansi_spans};
use crate::transcript::caps::{cap_expanded, cut_preview_line, one_line, Remainder};
use crate::transcript::selectable::{intersect_range, line_span_event, selectable_text, SelectionKey, SpanEvent};
use crate::transcript::quiet_row::{status_check, status_cross, STATUS_GLYPH};
use crate::transcript::{markdown, transcript_card, ProseStyle};

/// Output on the Well: padding 10 / 12, mono, line 20.
const OUT_PAD_Y: f32 = 10.0;
const OUT_PAD_X: f32 = 12.0;
const OUT_LH: f32 = scale::LH_RATIO_DIFF;
/// Shell output folds after this many lines (the card shows six, then `14 more lines`).
/// The six are always the LAST lines — the tail — whether the command is
/// still running or settled, so a live card follows the fresh output instead
/// of pinning the head.
pub(crate) const SHELL_FOLD: usize = 6;
/// Search and MCP bodies cap at the same height as the generic item card's
/// expanded body, so no long result is ever taller than ~40 lines inline.
pub(crate) const SEARCH_BODY_CAP: usize = 40;
/// Lines of `result_json` shown before the `N more lines` fold row.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) const MCP_BODY_CAP: usize = 40;
/// The "N more lines" row: 24 px, caption muted, an 11 px chevron.
const MORE_H: f32 = 24.0;
const MORE_GAP: f32 = 6.0;
const MORE_GLYPH: f32 = 11.0;
/// The unified diff: 6 / 0 padding; rows `36 / 20 / 1fr` with an 8 gap,
/// padded 0 / 12 / 0 / 8.
const DIFF_PAD_Y: f32 = 6.0;
const DIFF_LH: f32 = scale::LH_RATIO_CODE;
const DIFF_OLD_W: f32 = 36.0;
const DIFF_NEW_W: f32 = 20.0;
const DIFF_GAP: f32 = 8.0;
const DIFF_PAD_LEFT: f32 = 8.0;
const DIFF_PAD_RIGHT: f32 = 12.0;
/// Search hits and the MCP list.
const HITS_PAD_Y: f32 = 8.0;
const HITS_PAD_X: f32 = 12.0;
const HITS_LH: f32 = scale::LH_RATIO_HITS;
/// Web rows: a 14 px favicon tile, radius 3.
const WEB_PAD_Y: f32 = 8.0;
const WEB_PAD_X: f32 = 12.0;
const WEB_GAP: f32 = 6.0;
const FAVICON: f32 = 14.0;
const FAVICON_RADIUS: f32 = 3.0;
/// The browser card: a kept picture whole, in its own shape, at most 220 px
/// tall; without one a 70 px strip with the 18 px click ring (2 px
/// foreground, 1 px 40 % black outside). Radius 6, margins 8 / 10; the
/// action in a dark cap.
const SHOT_MARGIN_Y: f32 = 8.0;
const SHOT_MARGIN_X: f32 = 10.0;
const SHOT_H: f32 = 70.0;
const SHOT_MAX_H: f32 = 220.0;
const SHOT_RADIUS: f32 = 6.0;
const RING: f32 = 18.0;
const RING_STROKE: f32 = 2.0;
const RING_X: f32 = 0.6;
const RING_Y: f32 = 0.4;
const RING_PERIOD: std::time::Duration = std::time::Duration::from_millis(1600);
const SHOT_LABEL_LEFT: f32 = 10.0;
const SHOT_LABEL_BOTTOM: f32 = 8.0;
const SHOT_LABEL_PAD_Y: f32 = 2.0;
const SHOT_LABEL_PAD_X: f32 = 6.0;
/// Delegated: two columns, who 64 px muted, the text; caption; 10 / 12.
const SUB_PAD_Y: f32 = 10.0;
const SUB_PAD_X: f32 = 12.0;
const SUB_WHO_W: f32 = 64.0;
/// MCP: key column 92 px.
const MCP_KEY_W: f32 = 92.0;

/// What the card's header and fold rows ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCardIntent {
    /// Toggle the body (the header).
    Toggle,
    /// Show the whole body in place (the "N more lines" row).
    Unfold,
}

type IntentHandler = std::rc::Rc<dyn Fn(ToolCardIntent, &mut Window, &mut App)>;
type LinkHandler = std::rc::Rc<dyn Fn(String, &mut Window, &mut App)>;

/// A click handler bound to one [`ToolCardIntent`], ready for `on_click`.
type IntentClick = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// A tool call card. Build with [`tool_card`].
#[derive(IntoElement)]
pub struct ToolCard {
    id: ElementId,
    verb: SharedString,
    target: SharedString,
    status: ToolStatus,
    duration: Option<SharedString>,
    body: ToolBody,
    diff_stat: Option<DiffStat>,
    open: bool,
    unfolded: bool,
    flat: bool,
    no_match: bool,
    on_intent: Option<IntentHandler>,
    on_link: Option<LinkHandler>,
    on_target: Option<LinkHandler>,
    select: Option<OutSelect>,
}

type OutSpanHandler = std::rc::Rc<dyn Fn(SpanEvent, &mut Window, &mut App)>;

/// The output Well as one selectable cell ([`ToolCard::selectable_output`]).
#[derive(Clone)]
struct OutSelect {
    key: SelectionKey,
    range: Option<std::ops::Range<usize>>,
    color: Option<gpui::Hsla>,
    strength: f32,
    on_span: Option<OutSpanHandler>,
}

/// A card for one tool call.
pub fn tool_card(id: impl Into<ElementId>, verb: impl Into<SharedString>, target: impl Into<SharedString>, status: ToolStatus, body: ToolBody) -> ToolCard {
    ToolCard {
        id: id.into(),
        verb: verb.into(),
        target: target.into(),
        status,
        duration: None,
        body,
        diff_stat: None,
        open: true,
        unfolded: false,
        flat: false,
        no_match: false,
        on_intent: None,
        on_link: None,
        on_target: None,
        select: None,
    }
}

impl ToolCard {
    /// The duration shown in the header, formatted by [`format_duration`]
    /// once per card rather than once per frame.
    pub fn duration_ms(mut self, ms: Option<u64>) -> Self {
        self.duration = ms.map(format_duration);
        self
    }

    /// Server-authored `+N`/`−N` counts for the header, drawn without a
    /// [`ToolBody::Edit`] diff: the provider's whole-patch summary. `None`
    /// (the default) draws no chips. When both this and an `Edit` diff are
    /// present the summary wins and the body draws no second pair.
    pub fn diff_stat(mut self, stat: Option<DiffStat>) -> Self {
        self.diff_stat = stat;
        self
    }

    /// Whether the body is shown.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Whether a long body shows all of itself (after its "N more lines"
    /// row was pressed): the host keeps the flag, as it keeps `open`.
    pub fn unfolded(mut self, unfolded: bool) -> Self {
        self.unfolded = unfolded;
        self
    }

    /// The command was a search or a comparison that found nothing, which
    /// such a command says by failing: a grey "no match", not an error.
    pub fn no_match(mut self, no_match: bool) -> Self {
        self.no_match = no_match;
        self
    }

    /// Draws the card as a row inside another card (a tool group's call):
    /// no surface of its own, a 7 % rule above it.
    pub(crate) fn flat(mut self, flat: bool) -> Self {
        self.flat = flat;
        self
    }

    /// Intent handler.
    pub fn on_intent(mut self, f: impl Fn(ToolCardIntent, &mut Window, &mut App) + 'static) -> Self {
        self.on_intent = Some(std::rc::Rc::new(f));
        self
    }

    /// Makes a shell or read body's output selectable as one cell, `key`
    /// (D6 follow-up; a selection "inside a single code block or
    /// Well output is a code quote"). Offsets are bytes over
    /// [`output_text`] — the ANSI-stripped lines joined by newlines, folded
    /// lines included — so they stay put when the body unfolds. `range` is
    /// the visible selection there; `on_span` gets the line events remapped
    /// to the whole output, as a fence's lines do.
    pub fn selectable_output(
        mut self,
        key: SelectionKey,
        range: Option<std::ops::Range<usize>>,
        color: Option<gpui::Hsla>,
        on_span: impl Fn(SpanEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.select = Some(OutSelect { key, range, color, strength: 1.0, on_span: Some(std::rc::Rc::new(on_span)) });
        self
    }

    /// The output selection's tint at `strength` (0–1), for a host that
    /// flashes a remembered span (a sent quote's source) fading out.
    pub fn output_selection_strength(mut self, strength: f32) -> Self {
        if let Some(select) = &mut self.select {
            select.strength = strength;
        }
        self
    }

    /// A web result's title was pressed: the handler gets its URL; or a
    /// Browser card's kept screenshot was: it gets the picture's path.
    /// Without one the titles are plain text and the picture only shows.
    pub fn on_link(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(std::rc::Rc::new(f));
        self
    }
}

impl ToolCard {
    /// The header's target (a read's path, say) was pressed (A-032): the
    /// handler gets the target as drawn. With one the target is a link,
    /// whose press never folds the card; without one it is plain text.
    pub fn on_target(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_target = Some(std::rc::Rc::new(f));
        self
    }
}

/// `12.4 s`, `1m 12s`, `1h 02m`, `0.3 s`.
///
/// Rounded to tenths *before* the branch: 59 999 ms reads `1m 00s`, not the
/// `60.0 s` a raw comparison would print.
pub fn format_duration(ms: u64) -> SharedString {
    let tenths = (ms + 50) / 100;
    if tenths >= 600 {
        past_a_minute(tenths / 10).into()
    } else {
        format!("{}.{} s", tenths / 10, tenths % 10).into()
    }
}

/// A minute or more, in whole seconds: `2m 14s`, then `1h 02m`. Every
/// duration in the transcript spells it this way.
pub(crate) fn past_a_minute(s: u64) -> String {
    if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, s % 3600 / 60)
    }
}

/// `+N` / `−N` chip labels for a server-authored [`DiffStat`], drawn with the
/// same tag component and success/danger colours as the [`ToolBody::Edit`]
/// arm so the two paths are indistinguishable. The minus is U+2212, as there.
fn diff_stat_tags(stat: &DiffStat) -> (String, String) {
    (format!("+{}", stat.added), format!("−{}", stat.removed))
}

/// File-count label for a server-authored [`DiffStat`]: `{n} files`, in the
/// same mono fg-muted style the `Read`/`Search` arms use for `{n} lines` /
/// `{n} hits`. Drawn only when the patch spans more than one file.
fn diff_stat_files_label(stat: &DiffStat) -> Option<String> {
    if stat.files > 1 {
        Some(format!("{} files", stat.files))
    } else {
        None
    }
}

/// Whether the [`ToolBody::Edit`] arm draws its own chips: never when a
/// server-authored stat is present, so the header shows exactly one pair.
fn edit_draws_chips(diff_stat: Option<&DiffStat>) -> bool {
    diff_stat.is_none()
}

// Test probe for the `+N`/`−N` header chips: gpui offers no text query and
// tags paint no quads, so a test arms this, draws a card in a real window,
// and reads back the labels the render committed — the chip analogue of
// `Window::painted_quads`. Arming records; it changes nothing drawn.
thread_local! {
    static CHIP_PROBE_ARMED: RefCell<bool> = const { RefCell::new(false) };
    static DRAWN_CHIPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Arms (`true`) or disarms the chip probe. Disarmed — the default — nothing
/// is recorded and rendering is byte-for-byte what it was.
pub fn arm_chip_probe(armed: bool) {
    CHIP_PROBE_ARMED.with(|flag| *flag.borrow_mut() = armed);
}

/// Drains the chip labels recorded since the last call, in draw order.
pub fn take_drawn_chips() -> Vec<String> {
    DRAWN_CHIPS.with(|chips| std::mem::take(&mut *chips.borrow_mut()))
}

/// Records one drawn chip label when the probe is armed; a no-op otherwise.
fn record_chip(label: &str) {
    if CHIP_PROBE_ARMED.with(|flag| *flag.borrow()) {
        DRAWN_CHIPS.with(|chips| chips.borrow_mut().push(label.to_owned()));
    }
}

impl RenderOnce for ToolCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let handler = self.on_intent.clone();
        let emit = move |intent: ToolCardIntent| -> IntentClick {
            let handler = handler.clone();
            Box::new(move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                if let Some(h) = &handler {
                    h(intent, w, cx)
                }
            })
        };

        // A finished screenshot that kept its picture is not a card: one
        // quiet line and a small thumbnail that opens the picture (owner,
        // 18 Dec 2026: the accordion with a large picture was heavy).
        if let ToolBody::Browser { screenshot: Some(path), .. } = &self.body {
            if self.status == ToolStatus::Success {
                if let Some(thumb) = shot_thumbnail(&p, &id, &self.verb, &self.target, path, self.on_link.clone(), cx) {
                    return thumb;
                }
            }
        }
        let glyph: gpui::AnyElement = match self.status {
            ToolStatus::Pending | ToolStatus::Running => spinner((id.clone(), "spinner")).size(px(STATUS_GLYPH)).fluid(cx).into_any_element(),
            ToolStatus::Success => status_check(p.success).into_any_element(),
            ToolStatus::Error if self.no_match => status_check(p.fg_muted).into_any_element(),
            ToolStatus::Error | ToolStatus::Cancelled => status_cross(p.danger).into_any_element(),
        };
        let mut card = transcript_card(id.clone(), self.open)
            .flat(self.flat)
            .header(glyph)
            .header(div().whitespace_nowrap().child(self.verb.clone()))
            .header(match self.on_target.clone() {
                Some(open) => {
                    let target = self.target.to_string();
                    link((id.clone(), "target"), one_line(&self.target), LinkStyle::UnderlineOnHover, &p, move |_, w, cx| {
                        cx.stop_propagation();
                        open(target.clone(), w, cx)
                    })
                    .debug_selector(|| "tool-card-target".to_owned())
                    .min_w(px(0.0))
                    .truncate()
                    .mono(TextRole::Caption, cx)
                    .text_color(p.fg_muted)
                    .into_any_element()
                }
                None => div().min_w(px(0.0)).truncate().mono(TextRole::Caption, cx).text_color(p.fg_muted).child(one_line(&self.target)).into_any_element(),
            })
            .header(div().flex_1());

        // The right cluster, gap 8: the result, then the duration, in faint
        // mono; `exit N` in danger.
        let mut right = h_flex().flex_none().gap(px(scale::SP_3)).mono(TextRole::Caption, cx).text_color(p.ink_4);
        let mut show_duration = true;
        let chips = |right: gpui::Div, added: String, removed: String| {
            record_chip(&added);
            record_chip(&removed);
            right.child(h_flex().gap(px(scale::SP_2)).child(div().text_color(p.success).child(added)).child(div().text_color(p.danger).child(removed)))
        };
        // Server-authored counts, drawn without the patch body. They cover
        // every file in the patch while a rendered `Diff` may be one file,
        // so when both are present these win and the `Edit` arm below draws
        // no second pair.
        if let Some(stat) = &self.diff_stat {
            let (added, removed) = diff_stat_tags(stat);
            right = chips(right, added, removed);
            if let Some(files) = diff_stat_files_label(stat) {
                right = right.child(files);
            }
        }
        match &self.body {
            ToolBody::Shell { exit_code, live, .. } => match (live, exit_code) {
                // A finished call is not live, whatever its body still says.
                (true, _) if matches!(self.status, ToolStatus::Pending | ToolStatus::Running) => right = right.child("live"),
                (true, _) | (false, None) => {}
                (false, Some(0)) => right = right.child("exit 0"),
                (false, Some(_)) if self.no_match => right = right.child("no match"),
                (false, Some(code)) => right = right.child(div().text_color(p.danger).child(format!("exit {code}"))),
            },
            // A read that failed read no lines: its body is the reason.
            ToolBody::Read { .. } if self.status == ToolStatus::Error => {}
            ToolBody::Read { lines, .. } => {
                right = right.child(if *lines == 1 { "1 line".to_owned() } else { format!("{lines} lines") });
                show_duration = false;
            }
            ToolBody::Edit { diff } => {
                // Never a second pair: when `diff_stat` is present the chips
                // above already show the whole-patch counts, which can
                // legitimately disagree with this possibly single-file diff.
                if edit_draws_chips(self.diff_stat.as_ref()) {
                    right = chips(right, format!("+{}", diff.added), format!("−{}", diff.removed));
                }
            }
            ToolBody::Search { hits } => right = right.child(if hits.len() == 1 { "1 hit".to_owned() } else { format!("{} hits", hits.len()) }),
            ToolBody::Browser { action, .. } => right = right.child(action.clone()),
            ToolBody::Web { .. } | ToolBody::SubAgent { .. } | ToolBody::Mcp { .. } | ToolBody::None => {}
        }
        if show_duration {
            if let Some(text) = self.duration.clone() {
                right = right.child(text);
            }
        }
        card = card.header(right);

        let unfolded = self.unfolded;
        let body: Option<gpui::AnyElement> = match &self.body {
            body if body_is_empty(body) => None,
            // A command that printed nothing has a header alone: an
            // empty Well read as something that failed to draw.
            ToolBody::Shell { output_lines, .. } if output_lines.is_empty() => None,
            ToolBody::Shell { output_lines, .. } => Some(well_body(&p, &id, output_lines, true, unfolded, self.select.as_ref(), emit.clone(), cx).into_any_element()),
            ToolBody::Read { output_lines, .. } if !output_lines.is_empty() => Some(well_body(&p, &id, output_lines, false, unfolded, self.select.as_ref(), emit.clone(), cx).into_any_element()),
            ToolBody::Read { .. } | ToolBody::None => None,
            ToolBody::Edit { diff } => Some(diff_body(&p, diff, unfolded, emit.clone(), cx).into_any_element()),
            ToolBody::Search { hits } => Some(search_body(&p, hits, unfolded, emit.clone(), cx).into_any_element()),
            ToolBody::Web { results, hidden } => Some(web_body(&p, &id, results, *hidden, self.on_link.clone(), cx).into_any_element()),
            ToolBody::Browser { caption, screenshot, .. } => {
                // The click ring pulses only while the call is still in
                // flight; a finished capture is a settled placeholder and
                // must not hold the frame loop open (see `browser_body`).
                let live = matches!(self.status, ToolStatus::Pending | ToolStatus::Running);
                Some(browser_body(&p, &id, screenshot.as_deref(), caption.as_deref(), live, self.on_link.clone(), window, cx).into_any_element())
            }
            ToolBody::SubAgent { turns } => Some(sub_agent_body(&p, &id, turns, cx).into_any_element()),
            ToolBody::Mcp { params, result_json } => Some(mcp_body(&p, params, result_json, unfolded, emit.clone(), cx).into_any_element()),
        };
        // A card with nothing under its header has nothing to open: no
        // chevron, no click.
        let Some(body) = body else { return card.chevron(false).hover_tint(false).into_any_element() };
        let toggle = emit(ToolCardIntent::Toggle);
        card.body(body).on_toggle(move |e, w, cx| toggle(e, w, cx)).into_any_element()
    }
}

/// Whether a body would draw as an empty strip under its header: a web
/// search whose pages are not listed, a sub-agent that has said nothing yet,
/// a search with no hits, a tool call handed and answered nothing.
fn body_is_empty(body: &ToolBody) -> bool {
    match body {
        ToolBody::Web { results, hidden } => results.is_empty() && *hidden == 0,
        ToolBody::Search { hits } => hits.is_empty(),
        ToolBody::SubAgent { turns } => turns.iter().all(|turn| sub_agent_line(turn).1.is_empty()),
        ToolBody::Mcp { params, result_json } => params.is_empty() && result_json.trim().is_empty(),
        _ => false,
    }
}

/// Who spoke in a sub-agent's turn, and their words.
fn sub_agent_line(turn: &Turn) -> (String, String) {
    match turn {
        Turn::User { text, .. } => ("You".to_owned(), text.clone()),
        Turn::Assistant { blocks, meta, .. } => {
            let text = blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text, .. } => Some(text.trim()),
                    _ => None,
                })
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            (if meta.model.is_empty() { "Agent".to_owned() } else { meta.model.clone() }, text)
        }
    }
}

/// The "N more lines" row under a long body: 24 px on the body's own
/// ground, caption muted, an 11 px chevron; it expands the body in place.
fn more_row(p: &Palette, label: String, emit: impl Fn(ToolCardIntent) -> IntentClick, cx: &App) -> impl IntoElement {
    let unfold = emit(ToolCardIntent::Unfold);
    let name = format!("Show {label}");
    record_ax_label(&name);
    h_flex()
        .id("more")
        .w_full()
        .h(px(MORE_H))
        .px(px(OUT_PAD_X))
        .gap(px(MORE_GAP))
        .ui(TextRole::Caption, cx)
        .paint_states(StatePaint::new().tint(false).ink(p.fg_muted, p.ink), p)
        .cursor_pointer()
        .role(gpui::Role::Button)
        .aria_label(name)
        .on_click(move |e, w, cx| unfold(e, w, cx))
        .child(icon(IconName::ChevronDown).size(px(MORE_GLYPH)))
        .child(label)
}

/// The [`SHELL_FOLD`] tail of `lines`: the last lines, oldest first, so a
/// live card follows fresh output. Fewer than the fold shows everything.
pub(crate) fn shell_visible_lines(lines: &[String]) -> &[String] {
    let skip = lines.len().saturating_sub(SHELL_FOLD);
    &lines[skip..]
}

/// The first [`SEARCH_BODY_CAP`] hits and the overflow count named by the
/// fold row.
pub(crate) fn search_visible_hits(hits: &[aui_protocol::SearchHit]) -> (&[aui_protocol::SearchHit], usize) {
    let hidden = hits.len().saturating_sub(SEARCH_BODY_CAP);
    let shown = &hits[..hits.len() - hidden];
    (shown, hidden)
}

/// The visible `result_json`: the first [`MCP_BODY_CAP`] lines and 6,000
/// characters, with the [`Remainder`] naming what the fold row reports as
/// `N more lines` or `M more characters`. A minified single-line payload is
/// cut, never pretty-printed.
pub(crate) fn mcp_visible_text(result_json: &str) -> (String, Remainder) {
    cap_expanded(result_json)
}

/// One search hit's snippet, cut like a preview line so a huge match cannot
/// widen the body: at most 160 characters, with an ellipsis marking the cut.
pub(crate) fn search_capped_snippet(snippet: &str) -> String {
    cut_preview_line(snippet)
}

/// A line's text and runs as the Well draws it: ANSI stripped into runs
/// for shell output, one mono run for a read. An empty line is a space.
fn out_text(p: &Palette, line: &str, ansi: bool) -> (String, Vec<gpui::TextRun>) {
    let mono = |len: usize, color| vec![gpui::TextRun { len, font: gpui::font(scale::FONT_MONO), color, background_color: None, underline: None, strikethrough: None }];
    if ansi {
        let (t, runs) = ansi_runs(&ansi_spans(line), p, scale::FONT_MONO);
        if t.is_empty() {
            return (" ".to_string(), mono(1, p.ink));
        }
        if runs.is_empty() || runs.iter().map(|r| r.len).sum::<usize>() != t.len() {
            let len = t.len();
            return (t, mono(len, p.ink));
        }
        (t, runs)
    } else {
        let text = if line.is_empty() { " ".to_string() } else { line.to_string() };
        let len = text.len();
        (text, mono(len, p.ink))
    }
}

/// The output as one text: each line's drawn (ANSI-stripped) text, joined
/// by newlines — what a selection's offsets count over, and what a host
/// copies or quotes from ([`ToolCard::selectable_output`]).
pub fn output_text(lines: &[String], ansi: bool) -> String {
    lines
        .iter()
        .map(|line| if ansi { ansi_runs(&ansi_spans(line), &aui_tokens::dark(), scale::FONT_MONO).0 } else { line.clone() })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line of output on the Well; selectable when the card is. An empty
/// line draws a space but owns no bytes, so `line_len` is its real length.
#[allow(clippy::too_many_arguments)]
fn out_line(p: &Palette, id: &ElementId, index: usize, line: &str, ansi: bool, line_start: usize, line_len: usize, select: Option<&OutSelect>) -> impl IntoElement {
    let (text, runs) = out_text(p, line, ansi);
    let empty = line_len == 0;
    let body: gpui::AnyElement = match select {
        Some(sel) => {
            let local = sel.range.as_ref().and_then(|range| intersect_range(range, line_start, line_len));
            let mut element = selectable_text((id.clone(), SharedString::from(format!("out-{index}"))), sel.key.clone(), text).runs(runs).selection(local);
            let color = sel.color.unwrap_or(p.selection);
            element = element.selection_color(color.alpha(color.a * sel.strength.clamp(0.0, 1.0)));
            if let Some(emit) = sel.on_span.clone() {
                let key = sel.key.clone();
                element = element.on_span_event(move |event, window, cx| emit(line_span_event(event, &key, line_start, empty), window, cx));
            }
            element.into_any_element()
        }
        None => StyledText::new(text).with_runs(runs).into_any_element(),
    };
    div().w_full().overflow_hidden().whitespace_nowrap().child(body)
}

/// Output lines on the Well: the [`SHELL_FOLD`] tail unless `unfolded`,
/// then the "N more lines" row.
#[allow(clippy::too_many_arguments)]
fn well_body(p: &Palette, id: &ElementId, lines: &[String], ansi: bool, unfolded: bool, select: Option<&OutSelect>, emit: impl Fn(ToolCardIntent) -> IntentClick, cx: &App) -> impl IntoElement {
    let skip = if unfolded { 0 } else { lines.len() - shell_visible_lines(lines).len() };
    // Each line's start over the whole output (folded lines included), so
    // a selection keeps its offsets when the body unfolds.
    let mut start = 0usize;
    let mut starts = Vec::with_capacity(lines.len());
    for line in lines {
        let drawn = if ansi { ansi_runs(&ansi_spans(line), p, scale::FONT_MONO).0.len() } else { line.len() };
        starts.push((start, drawn));
        start += drawn + 1;
    }
    let mut out = v_flex().w_full().py(px(OUT_PAD_Y)).px(px(OUT_PAD_X)).mono(TextRole::Caption, cx).line_height(relative(OUT_LH)).text_color(p.ink);
    for (index, line) in lines.iter().enumerate().skip(skip) {
        let (line_start, line_len) = starts[index];
        out = out.child(out_line(p, id, index, line, ansi, line_start, line_len, select));
    }
    let mut body = v_flex().w_full().bg(p.well).child(out);
    if !unfolded && lines.len() > SHELL_FOLD {
        body = body.child(more_row(p, format!("{} more lines", lines.len() - SHELL_FOLD), emit, cx));
    }
    body
}

fn diff_body(p: &Palette, diff: &aui_protocol::Diff, unfolded: bool, emit: impl Fn(ToolCardIntent) -> IntentClick, cx: &App) -> impl IntoElement {
    let mut body = v_flex().w_full().py(px(DIFF_PAD_Y)).mono(TextRole::Caption, cx).line_height(relative(DIFF_LH)).text_color(p.ink);
    let hunks = if unfolded { &diff.hunks[..] } else { &diff.hunks[..diff.hunks.len().min(1)] };
    for hunk in hunks {
        for line in &hunk.lines {
            let bg = match line.kind {
                DiffKind::Add => Some(p.diff_add),
                DiffKind::Del => Some(p.diff_del),
                DiffKind::Context => None,
            };
            let number = |n: Option<u32>, w: f32| div().flex_none().w(px(w)).flex().justify_end().text_color(p.ink_4).child(n.map(|n| n.to_string()).unwrap_or_default());
            let mut row = h_flex().w_full().items_start().gap(px(DIFF_GAP)).pl(px(DIFF_PAD_LEFT)).pr(px(DIFF_PAD_RIGHT));
            if let Some(bg) = bg {
                row = row.bg(bg);
            }
            body = body.child(
                row.child(number(line.old_no, DIFF_OLD_W))
                    .child(number(line.new_no, DIFF_NEW_W))
                    .child(div().flex_1().min_w(px(0.0)).whitespace_nowrap().overflow_hidden().child(line.text.clone())),
            );
        }
    }
    let more_hunks = diff.hunks.len().saturating_sub(1);
    let mut col = v_flex().w_full().child(body);
    if !unfolded && more_hunks > 0 {
        col = col.child(more_row(p, if more_hunks == 1 { "1 more hunk".to_owned() } else { format!("{more_hunks} more hunks") }, emit, cx));
    }
    col
}

fn search_body(p: &Palette, hits: &[aui_protocol::SearchHit], unfolded: bool, emit: impl Fn(ToolCardIntent) -> IntentClick, cx: &App) -> impl IntoElement {
    let (shown, hidden) = if unfolded { (hits, 0) } else { search_visible_hits(hits) };
    let mut body = v_flex().w_full().py(px(HITS_PAD_Y)).px(px(HITS_PAD_X)).mono(TextRole::Caption, cx).line_height(relative(HITS_LH)).text_color(p.ink);
    for hit in shown {
        // `path:line snippet` as one line: the path muted, the match in the
        // foreground. The snippet is char-capped first, so a huge match
        // cannot widen the body.
        let head = format!("{}:{} ", hit.path, hit.line);
        let snippet = search_capped_snippet(&hit.snippet);
        let text = format!("{head}{snippet}");
        let runs = vec![
            gpui::TextRun { len: head.len(), font: gpui::font(scale::FONT_MONO), color: p.fg_muted, background_color: None, underline: None, strikethrough: None },
            gpui::TextRun { len: snippet.len(), font: gpui::font(scale::FONT_MONO), color: p.ink, background_color: None, underline: None, strikethrough: None },
        ];
        body = body.child(div().w_full().overflow_hidden().whitespace_nowrap().child(StyledText::new(text).with_runs(runs)));
    }
    let mut col = v_flex().w_full().child(body);
    if hidden > 0 {
        col = col.child(more_row(p, format!("{hidden} more hits"), emit, cx));
    }
    col
}

fn web_body(p: &Palette, id: &ElementId, results: &[aui_protocol::WebResult], hidden: usize, on_link: Option<LinkHandler>, cx: &App) -> impl IntoElement {
    let mut body = v_flex().w_full().py(px(WEB_PAD_Y)).px(px(WEB_PAD_X)).gap(px(WEB_GAP)).ui(TextRole::Body, cx).text_color(p.ink);
    for (index, r) in results.iter().enumerate() {
        let title_id = (id.clone(), SharedString::from(format!("web-{index}")));
        let title = if let Some(open) = on_link.clone() {
            let url = r.url.clone();
            link(title_id, r.title.clone(), LinkStyle::UnderlineOnHover, p, move |_, w, cx| {
                cx.stop_propagation();
                open(url.clone(), w, cx)
            })
            .min_w(px(0.0))
            .truncate()
            .into_any_element()
        } else {
            div().id(title_id).min_w(px(0.0)).truncate().child(r.title.clone()).into_any_element()
        };
        body = body.child(
            h_flex()
                .w_full()
                .gap(px(scale::SP_3))
                .child(div().flex_none().size(px(FAVICON)).rounded(px(FAVICON_RADIUS)).bg(crate::util::raised_lit(p, p.surface_3)).border_1().border_color(p.line))
                .child(title)
                .child(div().flex_none().text_color(p.fg_muted).child(r.domain.clone())),
        );
    }
    if hidden > 0 {
        body = body.child(div().text_color(p.ink_4).child(format!("+{hidden} more")));
    }
    body
}

/// The phase the click ring rests at once the capture is done, and the one
/// reduced motion holds it at: the ring fully expanded and nearly faded out.
const RING_REST: f32 = 1.0;

/// A picture file's size in pixels, read once for as long as the file stays
/// as it is: what draws it takes the picture's shape before the picture has
/// loaded, so the text around it never jumps.
pub(crate) fn picture_size(path: &std::path::Path) -> Option<(f32, f32)> {
    type Sizes = std::collections::BTreeMap<std::path::PathBuf, (Option<std::time::SystemTime>, (f32, f32))>;
    static SIZES: std::sync::Mutex<Sizes> = std::sync::Mutex::new(Sizes::new());
    let written = std::fs::metadata(path).ok()?.modified().ok();
    let mut sizes = SIZES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, size)) = sizes.get(path).filter(|(at, _)| *at == written) {
        return Some(*size);
    }
    let (w, h) = image::image_dimensions(path).ok().filter(|(w, h)| *w > 0 && *h > 0)?;
    let size = (w as f32, h as f32);
    sizes.insert(path.to_owned(), (written, size));
    Some(size)
}

/// How tall and wide a picture `size` is drawn: its own shape, never larger
/// than it is, at most [`SHOT_MAX_H`] tall. The card's width clips the rest
/// of a very wide one, which keeps its shape ([`browser_body`]).
fn shot_box((w, h): (f32, f32)) -> (f32, f32) {
    let scale = (SHOT_MAX_H / h).min(1.0);
    (w * scale, h * scale)
}

/// A finished screenshot's thumbnail sits on the row's own line: one
/// control row tall ([`scale::H_XS`]) and at most this wide.
const THUMB_MAX_H: f32 = scale::H_XS;
const THUMB_MAX_W: f32 = 36.0;
/// Hovering the thumbnail shows the picture larger, at most this big.
const PEEK_MAX_W: f32 = 360.0;
const PEEK_MAX_H: f32 = 240.0;

/// The picture's shape inside `max_w` × `max_h`, never enlarged.
fn fit_box((w, h): (f32, f32), max_w: f32, max_h: f32) -> (f32, f32) {
    let scale = (max_h / h).min(max_w / w).min(1.0);
    (w * scale, h * scale)
}

/// The thumbnail's box: the picture's shape inside [`THUMB_MAX_W`] ×
/// [`THUMB_MAX_H`], never enlarged.
fn thumb_box(size: (f32, f32)) -> (f32, f32) {
    fit_box(size, THUMB_MAX_W, THUMB_MAX_H)
}

/// A rounded picture with a hairline over it, `w` × `h`.
fn picture_tile(p: &Palette, path: &std::path::Path, (w, h): (f32, f32), radius: f32) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(p.surface_3)
        .child(div().absolute().inset_0().child(gpui::img(path.to_owned()).object_fit(gpui::ObjectFit::Cover).size_full()))
        .child(div().absolute().inset_0().rounded(px(radius)).border_1().border_color(p.line))
}

/// The hover preview of a screenshot thumbnail: the picture larger, on the
/// tooltip's floating surface (owner, 20 Dec 2026).
struct ShotPeek {
    path: std::path::PathBuf,
    size: (f32, f32),
}

impl gpui::Render for ShotPeek {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let p = cx.aui().colors;
        div()
            .debug_selector(|| "tool-card-thumb-peek".to_owned())
            .p(px(scale::SP_2))
            .rounded(px(scale::R_6))
            .bg(p.overlay)
            .border_1()
            .border_color(p.line_strong)
            .shadow(p.floating_shadow())
            .child(picture_tile(&p, &self.path, fit_box(self.size, PEEK_MAX_W, PEEK_MAX_H), scale::R_XS))
    }
}

/// A finished screenshot: one line, the verb, the target muted, and the
/// picture as a tiny thumbnail at the end of the line (owner, 20 Dec 2026:
/// the thumbnail under the line looked undesigned). Hovering the thumbnail
/// shows the picture larger; clicking it opens the picture where the host
/// shows images. `None` when the picture is gone: the card stands in, as
/// before.
fn shot_thumbnail(p: &Palette, id: &ElementId, verb: &SharedString, target: &SharedString, path: &str, on_link: Option<LinkHandler>, cx: &App) -> Option<gpui::AnyElement> {
    let path = std::path::PathBuf::from(path);
    let size = picture_size(&path)?;
    let peek_path = path.clone();
    let mut tile = picture_tile(p, &path, thumb_box(size), scale::R_XS)
        .id((id.clone(), "thumb"))
        .debug_selector(|| "tool-card-thumb".to_owned())
        .tooltip(move |_, cx| cx.new(|_| ShotPeek { path: peek_path.clone(), size }).into())
        .tooltip_show_delay(crate::data::TIP_DELAY);
    if let Some(open) = on_link {
        let label = "Open the screenshot";
        record_ax_label(label);
        let target = path.to_string_lossy().into_owned();
        tile = tile.cursor_pointer().role(gpui::Role::Button).aria_label(label).on_click(move |_, w, cx| {
            cx.stop_propagation();
            open(target.clone(), w, cx)
        });
    }
    Some(
        h_flex()
            .id(id.clone())
            .debug_selector(|| "tool-card-shot-line".to_owned())
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(scale::SP_3))
            .ui(TextRole::Body, cx)
            .text_color(p.fg_muted)
            .child(div().flex_none().whitespace_nowrap().child(verb.clone()))
            .when(!target.is_empty(), |line| line.child(div().min_w_0().truncate().mono(TextRole::Mono, cx).text_color(p.ink_4).child(one_line(target))))
            .child(tile)
            .into_any_element(),
    )
}

#[allow(clippy::too_many_arguments)]
fn browser_body(p: &Palette, id: &ElementId, screenshot: Option<&str>, caption: Option<&str>, live: bool, on_link: Option<LinkHandler>, window: &mut Window, cx: &mut App) -> impl IntoElement {
    // The ring pulses on the ease-out curve every 1.6 s — but only while the
    // call is live. `looping` requests a frame on every render for as long as
    // it is mounted, so a settled browser card left pulsing would keep the
    // window redrawing for as long as it is on screen; a finished capture
    // holds the resting phase instead, exactly as reduced motion does.
    let phase = if live {
        looping((id.clone(), "click-ring"), Loop::eased(RING_PERIOD, Easing::OUT).resting(RING_REST), window, cx)
    } else {
        RING_REST
    };
    let ring = if live { RING * (0.6 + 0.4 * phase) } else { RING };
    // A kept picture opens where the host shows images (the card's link
    // handler gets its path), like a web result's title does.
    let shot = screenshot.map(std::path::PathBuf::from).filter(|path| path.is_file());
    let mut tile = div().id((id.clone(), "shot")).relative();
    let shown = shot.as_deref().and_then(picture_size).map(shot_box);
    tile = match shown {
        Some((w, h)) => tile.w(px(w)).max_w_full().h(px(h)),
        None => tile.h(px(SHOT_H)),
    };
    let pictured = shot.is_some();
    if let (Some(path), Some(open)) = (shot.clone(), on_link) {
        let label = "Open the screenshot";
        record_ax_label(label);
        tile = tile.cursor_pointer().role(gpui::Role::Button).aria_label(label).on_click(move |_, w, cx| {
            cx.stop_propagation();
            open(path.to_string_lossy().into_owned(), w, cx)
        });
    }
    div().w_full().py(px(SHOT_MARGIN_Y)).px(px(SHOT_MARGIN_X)).child(
        tile
            .rounded(px(SHOT_RADIUS))
            .overflow_hidden()
            .bg(p.surface_3)
            // The page's picture when the call kept one; the flat fill is the
            // stand-in without one.
            .children(shot.map(|path| {
                div().absolute().inset_0().child(gpui::img(path).object_fit(gpui::ObjectFit::Cover).rounded(px(SHOT_RADIUS)).size_full())
            }))
            .child(div().absolute().inset_0().rounded(px(SHOT_RADIUS)).border_1().border_color(p.line))
            // The ring stands for a click on the stand-in. Over a real
            // picture it pointed at nothing.
            .children((!pictured).then(|| {
                div()
                    .absolute()
                    .left(relative(RING_X))
                    .top(relative(RING_Y))
                    .ml(px(-(ring - RING) / 2.0))
                    .mt(px(-(ring - RING) / 2.0))
                    .size(px(ring))
                    .rounded_full()
                    .border(px(RING_STROKE))
                    .border_color(p.ink)
            }))
            .children(caption.map(|caption| {
                div()
                    .absolute()
                    .left(px(SHOT_LABEL_LEFT))
                    .bottom(px(SHOT_LABEL_BOTTOM))
                    .py(px(SHOT_LABEL_PAD_Y))
                    .px(px(SHOT_LABEL_PAD_X))
                    .rounded(px(scale::R_XS))
                    .bg(p.media_scrim)
                    .ui(TextRole::Micro, cx)
                    .text_color(p.media_ink)
                    .child(caption.to_string())
            })),
    )
}

/// The sub-agent's own lines, two columns: who (64 px, muted) and what was
/// said, in caption. Nothing nests: no bubbles, no inner cards.
/// What a sub-agent wrote, as it wrote it: its answer is markdown like any
/// other, at the card's own size.
fn sub_agent_body(p: &Palette, id: &ElementId, turns: &[Turn], cx: &App) -> impl IntoElement {
    let mut body = v_flex().w_full().py(px(SUB_PAD_Y)).px(px(SUB_PAD_X)).gap(px(scale::SP_2)).ui(TextRole::Caption, cx).text_color(p.ink);
    let style = ProseStyle { ink: p.ink, code_ink: p.ink, code_bg: p.surface_3, role: TextRole::Caption, paragraph_gap: scale::SP_2 };
    for (index, turn) in turns.iter().enumerate() {
        let (who, text) = sub_agent_line(turn);
        if text.is_empty() {
            continue;
        }
        body = body.child(
            h_flex()
                .w_full()
                .items_start()
                .child(div().flex_none().w(px(SUB_WHO_W)).truncate().text_color(p.fg_muted).child(who))
                .child(div().flex_1().min_w(px(0.0)).child(markdown(ElementId::from((id.clone(), format!("words-{index}"))), text, style))),
        );
    }
    body
}

fn mcp_body(p: &Palette, params: &[(String, String)], result_json: &str, unfolded: bool, emit: impl Fn(ToolCardIntent) -> IntentClick, cx: &App) -> impl IntoElement {
    let mut body = v_flex().w_full().py(px(HITS_PAD_Y)).px(px(HITS_PAD_X)).ui(TextRole::Caption, cx).line_height(relative(HITS_LH)).text_color(p.ink);
    for (k, v) in params {
        body = body.child(
            h_flex()
                .w_full()
                .items_start()
                .child(div().flex_none().w(px(MCP_KEY_W)).truncate().text_color(p.fg_muted).child(k.clone()))
                .child(div().flex_1().min_w(px(0.0)).mono(TextRole::Caption, cx).child(v.clone())),
        );
    }
    let (shown, remainder) = if unfolded { (result_json.to_owned(), Remainder::default()) } else { mcp_visible_text(result_json) };
    if !shown.trim().is_empty() {
        body = body.child(div().w_full().pt(px(if params.is_empty() { 0.0 } else { scale::SP_2 })).mono(TextRole::Caption, cx).text_color(p.fg_muted).child(shown));
    }
    let mut col = v_flex().w_full().child(body);
    if let Some(cut) = remainder.label() {
        col = col.child(more_row(p, cut, emit, cx));
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    mod target_link {
        use super::super::tool_card;
        use aui_protocol::{ToolBody, ToolStatus};
        use gpui::{div, prelude::*, px, Context, Modifiers, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        struct Host(Rc<RefCell<Vec<String>>>);

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let got = self.0.clone();
                let body = ToolBody::Read { output_lines: vec!["print(1)".into()], lines: 1 };
                div().w(px(500.0)).child(tool_card("card", "Read", "src/tally.py", ToolStatus::Success, body).on_target(move |target, _, _| got.borrow_mut().push(target)))
            }
        }

        /// A-032 (9 Dec audit): a read's path in the header is a link the
        /// host opens; it was inert text.
        #[gpui::test]
        fn the_header_target_opens_through_the_host(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
            let got = Rc::new(RefCell::new(Vec::new()));
            let (_host, cx) = cx.add_window_view(|_, _| Host(got.clone()));
            cx.run_until_parked();
            let target = cx.debug_bounds("tool-card-target").expect("the target is a link");
            cx.simulate_click(target.center(), Modifiers::none());
            assert_eq!(*got.borrow(), vec!["src/tally.py".to_owned()]);
        }
    }

    mod screenshot_thumbnail {
        use super::super::{thumb_box, tool_card};
        use aui_protocol::{ToolBody, ToolStatus};
        use gpui::{div, prelude::*, px, Context, Modifiers, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        struct Host(Rc<RefCell<Vec<String>>>, String, ToolStatus);

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let got = self.0.clone();
                let body = ToolBody::Browser { action: String::new(), screenshot: Some(self.1.clone()), caption: None };
                div().w(px(600.0)).child(tool_card("shot", "Took a screenshot", "shot-1.png", self.2, body).on_link(move |target, _, _| got.borrow_mut().push(target)))
            }
        }

        fn picture() -> String {
            // One file a call: two tests at once wrote and read the same one.
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("aui-thumb-{}-{n}.png", std::process::id()));
            image::RgbImage::new(800, 500).save(&path).expect("writes the picture");
            path.to_string_lossy().into_owned()
        }

        /// Owner 18 Dec 2026: a finished screenshot is a small thumbnail,
        /// not a card to open, and the thumbnail opens the picture.
        #[gpui::test]
        fn a_finished_screenshot_is_a_thumbnail_that_opens_the_picture(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
            let got = Rc::new(RefCell::new(Vec::new()));
            let path = picture();
            let (_host, cx) = cx.add_window_view(|_, _| Host(got.clone(), path.clone(), ToolStatus::Success));
            cx.run_until_parked();
            let thumb = cx.debug_bounds("tool-card-thumb").expect("the thumbnail draws");
            assert_eq!((f32::from(thumb.size.width), f32::from(thumb.size.height)), (32.0, 20.0), "800 × 500 fits the line, 20 tall");
            let line = cx.debug_bounds("tool-card-shot-line").expect("the line draws");
            assert!(f32::from(line.size.height) <= 24.0, "one line, the thumbnail on it: {:?}", line.size);
            cx.simulate_click(thumb.center(), Modifiers::none());
            assert_eq!(*got.borrow(), vec![path]);
        }

        /// Owner 20 Dec 2026: hovering the thumbnail shows the picture larger.
        #[gpui::test]
        fn hovering_the_thumbnail_shows_the_picture_larger(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
            let (_host, cx) = cx.add_window_view(|_, _| Host(Rc::default(), picture(), ToolStatus::Success));
            cx.run_until_parked();
            let thumb = cx.debug_bounds("tool-card-thumb").expect("the thumbnail draws");
            assert!(cx.debug_bounds("tool-card-thumb-peek").is_none());
            cx.simulate_mouse_move(thumb.center(), None, Modifiers::none());
            cx.executor().advance_clock(crate::data::TIP_DELAY * 2);
            cx.run_until_parked();
            let peek = cx.debug_bounds("tool-card-thumb-peek").expect("the preview shows");
            assert!(peek.size.width > thumb.size.width * 4.0, "{peek:?} is the picture larger");
        }

        /// A capture still running keeps its card (the ring shows it working).
        #[gpui::test]
        fn a_running_screenshot_keeps_its_card(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
            let (_host, cx) = cx.add_window_view(|_, _| Host(Rc::default(), picture(), ToolStatus::Running));
            cx.run_until_parked();
            assert!(cx.debug_bounds("tool-card-thumb").is_none());
        }

        #[test]
        fn the_thumbnail_keeps_the_shape_and_never_grows() {
            assert_eq!(thumb_box((800.0, 500.0)), (32.0, 20.0));
            assert_eq!(thumb_box((1600.0, 400.0)), (36.0, 9.0));
            assert_eq!(thumb_box((30.0, 10.0)), (30.0, 10.0));
        }
    }

    mod selectable_output {
        use super::super::{output_text, tool_card};
        use crate::transcript::{SelectionKey, SpanEvent};
        use aui_protocol::{ToolBody, ToolStatus};
        use gpui::{div, point, prelude::*, px, Context, Modifiers, MouseButton, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        fn lines() -> Vec<String> {
            (0..10).map(|i| if i == 6 { "\u{1b}[32mok\u{1b}[0m line 6".to_string() } else { format!("line {i}") }).collect()
        }

        struct Host {
            got: Rc<RefCell<Vec<SpanEvent>>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let got = self.got.clone();
                let body = ToolBody::Shell { output_lines: lines(), exit_code: Some(0), live: false };
                div().w(px(500.0)).child(
                    tool_card("card", "Ran", "echo", ToolStatus::Success, body)
                        .selectable_output(SelectionKey::new("code0"), None, None, move |event, _, _| got.borrow_mut().push(event)),
                )
            }
        }

        /// A tool's output could not be selected,
        /// so no code quote came from it. Its lines are one selectable cell
        /// now; a press on the first shown line of a folded body reports an
        /// offset past the four hidden lines, over the ANSI-stripped text.
        #[gpui::test]
        fn a_press_in_the_output_reports_its_offset_over_the_whole_output(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let got = Rc::new(RefCell::new(Vec::new()));
            let host = got.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Host { got: host });
            vc.run_until_parked();
            let text = output_text(&lines(), true);
            assert!(text.contains("ok line 6") && !text.contains('\u{1b}'), "the drawn text, ANSI stripped");
            let first_shown = text.find("line 4").expect("line 4");
            // Find a row of output under the pointer: a press there is a span press.
            let mut offset = None;
            for y in (20..260).step_by(4) {
                got.borrow_mut().clear();
                vc.simulate_mouse_down(point(px(40.0), px(y as f32)), MouseButton::Left, Modifiers::default());
                vc.simulate_mouse_up(point(px(40.0), px(y as f32)), MouseButton::Left, Modifiers::default());
                vc.run_until_parked();
                if let Some(SpanEvent::Press { cell, offset: at }) = got.borrow().first().cloned() {
                    assert_eq!(cell, SelectionKey::new("code0"));
                    offset = Some(at);
                    break;
                }
            }
            let offset = offset.expect("a press on the output reports a span event");
            assert!(offset >= first_shown, "offset {offset} counts the hidden lines (line 4 starts at {first_shown})");
            assert!(offset < text.len());
        }
    }

    #[test]
    fn durations_under_a_minute_print_tenths_of_a_second() {
        assert_eq!(format_duration(0), "0.0 s");
        assert_eq!(format_duration(300), "0.3 s");
        assert_eq!(format_duration(999), "1.0 s");
        assert_eq!(format_duration(1_000), "1.0 s");
        assert_eq!(format_duration(12_400), "12.4 s");
        assert_eq!(format_duration(59_000), "59.0 s");
    }

    #[test]
    fn a_minute_and_over_prints_minutes_and_padded_seconds() {
        // Rounding decides the branch, so 59 999 ms is already a minute.
        assert_eq!(format_duration(59_999), "1m 00s");
        assert_eq!(format_duration(60_000), "1m 00s");
        assert_eq!(format_duration(61_000), "1m 01s");
        assert_eq!(format_duration(72_000), "1m 12s");
        assert_eq!(format_duration(3_600_000), "1h 00m");
    }

    #[test]
    fn the_seconds_branch_never_prints_sixty_seconds() {
        for ms in 59_900..=60_100 {
            let out = format_duration(ms);
            assert!(!out.starts_with("60.") && !out.starts_with("60 s"), "{ms} ms printed `{out}`");
        }
    }

    #[test]
    fn diff_stat_tags_use_ascii_plus_and_u2212_minus() {
        let (added, removed) = diff_stat_tags(&DiffStat { added: 8, removed: 3, files: 1 });
        assert_eq!(added, "+8");
        assert_eq!(removed, "−3");
        assert!(removed.starts_with('−'), "the minus must stay U+2212, as the Edit arm uses");
    }

    #[test]
    fn the_file_count_shows_only_for_multi_file_patches() {
        assert_eq!(diff_stat_files_label(&DiffStat { added: 8, removed: 3, files: 0 }), None);
        assert_eq!(diff_stat_files_label(&DiffStat { added: 8, removed: 3, files: 1 }), None);
        assert_eq!(diff_stat_files_label(&DiffStat { added: 20, removed: 7, files: 4 }).as_deref(), Some("4 files"));
    }

    #[test]
    fn a_body_with_nothing_in_it_is_not_drawn() {
        for body in [
            ToolBody::Web { results: Vec::new(), hidden: 0 },
            ToolBody::Search { hits: Vec::new() },
            ToolBody::SubAgent { turns: Vec::new() },
            ToolBody::Mcp { params: Vec::new(), result_json: " ".into() },
        ] {
            assert!(super::body_is_empty(&body), "{body:?}");
        }
        assert!(!super::body_is_empty(&ToolBody::Web { results: Vec::new(), hidden: 3 }));
        assert!(!super::body_is_empty(&ToolBody::Mcp { params: vec![("a".into(), "b".into())], result_json: String::new() }));
    }

    #[test]
    fn a_stat_card_with_no_body_shows_the_server_counts() {
        let card = tool_card("t", "Edited", "a.rs", ToolStatus::Success, ToolBody::None).diff_stat(Some(DiffStat { added: 8, removed: 3, files: 1 }));
        // The builder stores the stat the header chips read...
        let stat = card.diff_stat.as_ref().expect("diff_stat builder stores the stat");
        let (added, removed) = diff_stat_tags(stat);
        assert_eq!((added.as_str(), removed.as_str()), ("+8", "−3"));
        assert_eq!(diff_stat_files_label(stat), None);
        // ...and with no `Edit` body there is no second source of chips.
        assert!(!matches!(card.body, ToolBody::Edit { .. }));
    }

    #[test]
    fn a_stat_card_with_an_edit_body_draws_exactly_one_pair() {
        let diff = aui_protocol::Diff { path: "a.rs".into(), hunks: Vec::new(), added: 2, removed: 1 };
        let card = tool_card("t", "Edited", "a.rs", ToolStatus::Success, ToolBody::Edit { diff })
            .diff_stat(Some(DiffStat { added: 20, removed: 7, files: 4 }));
        // The stat block draws its whole-patch pair...
        let stat = card.diff_stat.as_ref().expect("diff_stat builder stores the stat");
        let (added, removed) = diff_stat_tags(stat);
        assert_eq!((added.as_str(), removed.as_str()), ("+20", "−7"));
        assert_eq!(diff_stat_files_label(stat).as_deref(), Some("4 files"));
        // ...and the `Edit` arm stands down, so the header holds one pair.
        assert!(matches!(card.body, ToolBody::Edit { .. }));
        assert!(!edit_draws_chips(card.diff_stat.as_ref()));
    }

    #[test]
    fn an_edit_card_without_a_stat_still_draws_its_own_chips() {
        let diff = aui_protocol::Diff { path: "a.rs".into(), hunks: Vec::new(), added: 2, removed: 1 };
        let card = tool_card("t", "Edited", "a.rs", ToolStatus::Success, ToolBody::Edit { diff });
        assert_eq!(card.diff_stat, None);
        assert!(edit_draws_chips(card.diff_stat.as_ref()));
    }

    fn numbered_lines(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("line {i}")).collect()
    }

    fn search_hits(n: usize) -> Vec<aui_protocol::SearchHit> {
        (1..=n)
            .map(|i| aui_protocol::SearchHit {
                path: format!("src/file{i}.rs"),
                line: i as u32,
                snippet: format!("hit {i}"),
            })
            .collect()
    }

    #[test]
    fn shell_shows_the_last_six_lines() {
        // Twenty lines in, the head is gone and the tail stays in order.
        let lines = numbered_lines(20);
        assert_eq!(
            shell_visible_lines(&lines),
            &["line 15", "line 16", "line 17", "line 18", "line 19", "line 20"]
        );
    }

    #[test]
    fn shell_shorter_than_the_fold_shows_everything() {
        let lines = numbered_lines(4);
        assert_eq!(shell_visible_lines(&lines), &["line 1", "line 2", "line 3", "line 4"]);
        assert!(shell_visible_lines(&[]).is_empty());
        // Exactly the fold: nothing to fold away.
        assert_eq!(shell_visible_lines(&numbered_lines(SHELL_FOLD)).len(), SHELL_FOLD);
    }

    #[test]
    fn search_caps_at_forty_hits() {
        let hits = search_hits(100);
        let (shown, hidden) = search_visible_hits(&hits);
        assert_eq!(shown.len(), SEARCH_BODY_CAP);
        assert_eq!(shown[0].snippet, "hit 1");
        assert_eq!(hidden, 60);
    }

    #[test]
    fn search_shorter_than_the_cap_hides_nothing() {
        let hits = search_hits(2);
        let (shown, hidden) = search_visible_hits(&hits);
        assert_eq!(shown.len(), 2);
        assert_eq!(hidden, 0);
    }

    #[test]
    fn mcp_result_caps_at_forty_lines() {
        let json = (1..=100).map(|i| format!("{{\"i\":{i}}}")).collect::<Vec<_>>().join("\n");
        let (shown, remainder) = mcp_visible_text(&json);
        assert_eq!(shown.lines().count(), MCP_BODY_CAP);
        assert!(shown.starts_with("{\"i\":1}"));
        assert_eq!(remainder.lines, 60);
        assert_eq!(remainder.chars, 0);
    }

    #[test]
    fn mcp_minified_single_line_result_is_cut_not_reformatted() {
        // A 2,000-char minified line: no newlines, so only the char cap binds.
        let json = format!("{{\"data\":\"{}\"}}", "d".repeat(2_000));
        let (shown, remainder) = mcp_visible_text(&json);
        assert!(
            shown.chars().count() <= 6_000,
            "minified JSON shows {}, over the 6,000 cap",
            shown.chars().count()
        );
        assert!(!shown.contains('\n'), "the JSON must be cut, never pretty-printed");
        assert!(shown.starts_with("{\"data\":\"ddd"));
        assert_eq!(remainder.lines, 0);
        assert!(remainder.chars > 0);
    }

    #[test]
    fn mcp_short_result_hides_nothing() {
        let (shown, remainder) = mcp_visible_text("{\"id\":\"ACME-2491\"}");
        assert_eq!(shown, "{\"id\":\"ACME-2491\"}");
        assert!(remainder.is_empty());
    }

    #[test]
    fn search_snippet_with_a_huge_match_is_bounded() {
        assert_eq!(search_capped_snippet("hit 1"), "hit 1");
        let huge = "s".repeat(5_000);
        let capped = search_capped_snippet(&huge);
        assert!(capped.ends_with('…'), "the cut snippet must mark its cut");
        assert!(
            capped.chars().count() <= 161,
            "huge snippet shows {}, over the 160-char line cap",
            capped.chars().count()
        );
    }
}
