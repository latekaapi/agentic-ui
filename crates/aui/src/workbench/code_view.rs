//! The file preview's code view (D6, docs/43 §2.5; canvas `D6Preview`,
//! `D6StatesFiles` "Preview · code, revealed"). On the sheet, no card: rows
//! 48 / 1fr with a 12 gap and 12 at the right, padding-top 12; the gutter in
//! faint mono 12.1 right-aligned; the code in mono 12.65 / 20; the
//! transcript's highlighter. A reveal (a `path#L…` link) bands its lines at
//! white 7 % (black 5 % in light) full width, numbers in the foreground, and
//! lands with the band three lines from the top.
//!
//! Long lines soft-wrap by default, as editors do (owner 2026-10-31: "some
//! max width and some wrapping"): at the view's own width, breaking after a
//! space or punctuation where it can (VS Code's break characters), else
//! mid-word. A continuation row sits under its line's own indentation, its
//! gutter is empty (the number is on the first row only), and a band covers
//! every row of a banded line. [`CodeView::soft_wrap`]`(false)` is the old
//! behaviour: one row per line, the list scrolling sideways.
//!
//! Lines select when the host asks ([`CodeView::on_select_lines`], docs/82
//! 7.1; see [`super::line_select`]): every row of a selected line takes the
//! selection tint, and the host hangs the quote bar over them.
//!
//! Every file is a virtual list: only the visible rows are built. The host
//! splits the text once when the file loads and passes the lines in an `Arc`,
//! so a render never re-splits or clones the file; the wrapped rows are kept
//! per (file, columns) and rebuilt only when either changes.

use crate::util::ScrollAxisLock as _;
use aui_tokens::TextRole;
use std::ops::Range;
use std::sync::Arc;

use aui_tokens::{scale, ActiveAui, AuiStyled};
use gpui::{
    canvas, div, prelude::*, px, uniform_list, App, ElementId, IntoElement, ListHorizontalSizingBehavior, ScrollStrategy, SharedString, StyledText,
    TextRun, UniformListScrollHandle, Window,
};
use gpui_kit::base::h_flex;

use crate::transcript::syntax_runs_in;
use super::line_select::{note_line, selectable_row, DragState, LineSelectGeometry, SelectLinesHandler};

/// The gutter's width and the gap after it.
const GUTTER_W: f32 = 48.0;
const GUTTER_GAP: f32 = 12.0;
/// Space at the right of the longest line; above the first.
const PAD_RIGHT: f32 = 12.0;
const PAD_TOP: f32 = 12.0;
const LINE_H: f32 = 20.0;
/// A reveal lands with its band this many lines below the top.
pub(crate) const REVEAL_LEAD_LINES: usize = 3;
/// Frames a reveal keeps asking for before settling anyway.
const SCROLL_ATTEMPTS: usize = 10;
/// Fewer columns than this and the view does not wrap at all (a pane
/// dragged to a sliver would otherwise stack one character per row).
const MIN_WRAP_COLS: usize = 16;

/// The pane's code view. Build with [`code_view`].
#[derive(IntoElement)]
pub struct CodeView {
    id: ElementId,
    lines: Arc<Vec<String>>,
    language: Option<SharedString>,
    band: Option<Range<u32>>,
    reveal_token: u64,
    scroll: Option<UniformListScrollHandle>,
    wrap: bool,
    width_hint: Option<f32>,
    selected: Option<Range<usize>>,
    on_select: Option<SelectLinesHandler>,
    geometry: Option<LineSelectGeometry>,
}

/// A code view over `lines` (the file split once, newlines stripped).
pub fn code_view(id: impl Into<ElementId>, lines: Arc<Vec<String>>) -> CodeView {
    CodeView { id: id.into(), lines, language: None, band: None, reveal_token: 0, scroll: None, wrap: true, width_hint: None, selected: None, on_select: None, geometry: None }
}

/// The row a reveal of `band` scrolls to the top: three lines above the
/// band's first line (line numbers start at 1), clamped to the file.
pub(crate) fn reveal_top_row(band: &Range<u32>, total: usize) -> usize {
    let first = band.start.saturating_sub(1) as usize;
    first.saturating_sub(REVEAL_LEAD_LINES).min(total.saturating_sub(1))
}

/// A line as the view draws it: tabs as four spaces.
fn expand_tabs(line: &str) -> String {
    line.replace('\t', "    ")
}

/// One visual row of a wrapped file: `line` (0-based) and the byte range of
/// its tab-expanded text the row shows, with the continuation indent (in
/// columns) a row after the first sits under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WrapRow {
    /// The file line, 0-based.
    pub(crate) line: usize,
    /// Byte range in the line's tab-expanded text.
    pub(crate) start: usize,
    /// End of that range (exclusive).
    pub(crate) end: usize,
    /// Columns of indent a continuation row is drawn with (0 on a first row).
    pub(crate) indent: usize,
}

impl WrapRow {
    /// Whether this row starts its line (it carries the line number).
    pub(crate) fn first(&self) -> bool {
        self.start == 0
    }
}

/// A break may come after one of these (VS Code's
/// `wordWrapBreakAfterCharacters`, its ASCII part)…
fn breaks_after(c: char) -> bool {
    matches!(c, ' ' | '\t' | '}' | ')' | ']' | '?' | '|' | '/' | '&' | '.' | ',' | ';' | ':')
}

/// …or before one of these (`wordWrapBreakBeforeCharacters`).
fn breaks_before(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '+')
}

/// Wraps one tab-expanded line at `cols` columns into `out`.
fn wrap_line(text: &str, cols: usize, line: usize, out: &mut Vec<WrapRow>) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    if cols < MIN_WRAP_COLS || n <= cols {
        out.push(WrapRow { line, start: 0, end: text.len(), indent: 0 });
        return;
    }
    // Continuations sit under the line's own indentation (VS Code's
    // `wrappingIndent: same`) while that leaves at least half the width.
    let lead = chars.iter().take_while(|(_, c)| *c == ' ').count();
    let indent = if cols.saturating_sub(lead) >= cols / 2 { lead } else { 0 };
    let byte = |i: usize| if i >= n { text.len() } else { chars[i].0 };
    let mut at = 0;
    loop {
        let width = if at == 0 { cols } else { cols - indent };
        if n - at <= width {
            out.push(WrapRow { line, start: byte(at), end: text.len(), indent: if at == 0 { 0 } else { indent } });
            return;
        }
        let limit = at + width;
        // The last break opportunity in the row's second half, else a hard
        // break at the edge.
        let floor = at + width / 2;
        let mut end = (floor + 1..=limit)
            .rev()
            .find(|&j| breaks_after(chars[j - 1].1) || breaks_before(chars[j].1))
            .unwrap_or(limit);
        // Spaces at a break hang at the row's end (invisible), so the next
        // row starts on text.
        while end < n && chars[end].1 == ' ' {
            end += 1;
        }
        if end >= n {
            out.push(WrapRow { line, start: byte(at), end: text.len(), indent: if at == 0 { 0 } else { indent } });
            return;
        }
        out.push(WrapRow { line, start: byte(at), end: byte(end), indent: if at == 0 { 0 } else { indent } });
        at = end;
    }
}

/// Every visual row of `lines` wrapped at `cols` columns (`cols` under
/// [`MIN_WRAP_COLS`] wraps nothing: one row per line).
pub(crate) fn wrap_rows(lines: &[String], cols: usize) -> Vec<WrapRow> {
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        wrap_line(&expand_tabs(line), cols, i, &mut out);
    }
    out
}

/// The highlighter's runs for a whole line, cut to the bytes `start..end`.
fn slice_runs(runs: &[TextRun], start: usize, end: usize) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let (lo, hi) = (at.max(start), (at + run.len).min(end));
        if lo < hi {
            out.push(TextRun { len: hi - lo, ..run.clone() });
        }
        at += run.len;
        if at >= end {
            break;
        }
    }
    out
}

impl CodeView {
    /// The highlighter's language.
    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Bands lines `start..end` (1-based, end exclusive) and reveals them.
    /// The reveal fires once per `(band, token)`; pass a new token to reveal
    /// the same lines again after the reader scrolled away.
    pub fn band(mut self, band: Range<u32>, token: u64) -> Self {
        self.band = Some(band);
        self.reveal_token = token;
        self
    }

    /// The host's scroll handle, so the position survives the strip's slide
    /// and a push / pop of the view.
    #[expect(dead_code)]
    pub(crate) fn track_scroll(mut self, handle: &UniformListScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Soft-wrap long lines at the view's width (the default), or keep one
    /// row per line and scroll sideways (`false`).
    pub fn soft_wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// The width the view expects to get, used to wrap the very first frame
    /// before the view has measured itself (no reflow on open).
    pub fn width_hint(mut self, width: f32) -> Self {
        self.width_hint = Some(width);
        self
    }

    /// The selected lines (docs/82 7.1): file lines, 0-based, end
    /// exclusive. Every row of a wrapped line takes the tint.
    pub fn selected(mut self, range: Option<Range<usize>>) -> Self {
        self.selected = range;
        self
    }

    /// A press or drag over the lines: the new range (see
    /// `super::line_select`). Without it the lines do not select.
    pub fn on_select_lines(mut self, f: impl Fn(Range<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(std::rc::Rc::new(f));
        self
    }

    /// Where the selected lines are drawn, for the host's selection bar.
    pub fn selection_geometry(mut self, geometry: &LineSelectGeometry) -> Self {
        self.geometry = Some(geometry.clone());
        self
    }
}

#[derive(Clone, Default)]
struct RevealState {
    settled: Option<(u32, u64)>,
    waiting: Option<(u32, u64)>,
    attempts: usize,
}

/// The rows of the file last wrapped, keyed by (file, columns).
#[derive(Default)]
struct WrapCache {
    key: Option<(usize, usize, usize)>,
    rows: Arc<Vec<WrapRow>>,
    /// The visual row each file line starts on.
    first_row: Arc<Vec<usize>>,
}

/// The view's own laid-out width, measured each frame.
#[derive(Default)]
struct Measured(Option<f32>);

impl RenderOnce for CodeView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let total = self.lines.len();
        let handle = match self.scroll {
            Some(h) => h,
            None => window.use_keyed_state((id.clone(), "scroll"), cx, |_, _| UniformListScrollHandle::default()).read(cx).clone(),
        };

        // Soft wrap: the columns that fit, from the measured width (or the
        // host's hint before the first measure) and the mono advance.
        let measured = window.use_keyed_state((id.clone(), "width"), cx, |_, _| Measured::default());
        let wrapped = if self.wrap {
            let width = measured.read(cx).0.or(self.width_hint).unwrap_or(0.0);
            let font_id = window.text_system().resolve_font(&gpui::font(scale::FONT_MONO));
            let advance = window
                .text_system()
                .advance(font_id, TextRole::Caption.size(cx), 'm')
                .map(|size| f32::from(size.width))
                .ok()
                .filter(|w| *w > 0.0)
                .unwrap_or(f32::from(TextRole::Caption.size(cx)) * 0.6);
            let cols = ((width - GUTTER_W - GUTTER_GAP - PAD_RIGHT).max(0.0) / advance).floor() as usize;
            let cache = window.use_keyed_state((id.clone(), "wrap"), cx, |_, _| WrapCache::default());
            let key = (Arc::as_ptr(&self.lines) as usize, total, cols);
            if cache.read(cx).key != Some(key) {
                let rows = wrap_rows(&self.lines, cols);
                let mut first_row = Vec::with_capacity(total);
                for (ix, row) in rows.iter().enumerate() {
                    if row.first() {
                        first_row.push(ix);
                    }
                }
                cache.update(cx, |c, _| {
                    c.key = Some(key);
                    c.rows = Arc::new(rows);
                    c.first_row = Arc::new(first_row);
                });
            }
            let c = cache.read(cx);
            Some((c.rows.clone(), c.first_row.clone()))
        } else {
            None
        };
        let row_count = wrapped.as_ref().map_or(total, |(rows, _)| rows.len());

        if let Some(band) = self.band.clone().filter(|b| !b.is_empty() && total > 0) {
            let wanted = (band.start, self.reveal_token);
            let state = window.use_keyed_state((id.clone(), "reveal"), cx, |_, _| RevealState::default());
            let current = state.read(cx).clone();
            if current.settled != Some(wanted) {
                let attempts = if current.waiting == Some(wanted) { current.attempts } else { 0 };
                if attempts >= SCROLL_ATTEMPTS {
                    state.update(cx, |s, _| {
                        s.settled = Some(wanted);
                        s.waiting = None;
                    });
                } else {
                    let top = reveal_top_row(&band, total);
                    let top = wrapped.as_ref().and_then(|(_, first)| first.get(top).copied()).unwrap_or(top);
                    handle.scroll_to_item_strict(top, ScrollStrategy::Top);
                    state.update(cx, |s, _| {
                        s.waiting = Some(wanted);
                        s.attempts = attempts + 1;
                    });
                    // One frame for the deferred scroll to land; bounded above.
                    if attempts + 1 >= 2 {
                        state.update(cx, |s, _| {
                            s.settled = Some(wanted);
                            s.waiting = None;
                        });
                    } else {
                        aui_motion::request_frame(window);
                    }
                }
            }
        }

        let lines = self.lines.clone();
        let language = self.language.clone();
        let band = self.band.clone();
        let rows = wrapped.as_ref().map(|(rows, _)| rows.clone());
        let select = self.on_select.clone().map(|on_select| {
            let drag = window.use_keyed_state((id.clone(), "line-drag"), cx, |_, _| DragState::default());
            (on_select, drag)
        });
        let selected = self.selected.clone();
        let geometry = self.geometry.clone();
        if let Some(g) = &geometry {
            g.begin();
        }
        let list_id = id.clone();
        let list = uniform_list((id.clone(), "lines"), row_count, move |range, window, cx| {
            let p = cx.aui().colors;
            let band_ground = p.overlay_ink(if p.is_dark() { 0.07 } else { 0.05 });
            let advance = rows.as_ref().map(|_| {
                let font_id = window.text_system().resolve_font(&gpui::font(scale::FONT_MONO));
                window.text_system().advance(font_id, TextRole::Caption.size(cx), 'm').map(|s| f32::from(s.width)).unwrap_or(f32::from(TextRole::Caption.size(cx)) * 0.6)
            });
            range
                .map(|ix| {
                    // The row: a whole line, or one wrapped piece of one.
                    let (line_ix, piece, indent) = match &rows {
                        Some(rows) => {
                            let row = &rows[ix];
                            (row.line, Some((row.start, row.end, row.first())), row.indent)
                        }
                        None => (ix, None, 0),
                    };
                    let line_no = line_ix as u32 + 1;
                    let first = piece.is_none_or(|(_, _, first)| first);
                    let banded = band.as_ref().is_some_and(|b| b.contains(&line_no));
                    let line = lines[line_ix].as_str();
                    let full = expand_tabs(line);
                    let (start, end) = piece.map_or((0, full.len()), |(s, e, _)| (s, e));
                    let runs = if full.is_empty() { Vec::new() } else { syntax_runs_in(&full, language.as_deref(), &p, scale::FONT_MONO) };
                    let (text, runs) = if piece.is_some() { (full[start..end].to_string(), slice_runs(&runs, start, end)) } else { (full, runs) };
                    let text = if text.is_empty() { " ".to_string() } else { text };
                    let styled = if runs.is_empty() || runs.iter().map(|r| r.len).sum::<usize>() != text.len() {
                        StyledText::new(text)
                    } else {
                        StyledText::new(text).with_runs(runs)
                    };
                    let indent_px = advance.map_or(0.0, |a| a * indent as f32);
                    let in_sel = select.is_some() && selected.as_ref().is_some_and(|r| r.contains(&line_ix));
                    let row = h_flex()
                        .h(px(LINE_H))
                        .when(rows.is_some(), |d| d.w_full().overflow_hidden())
                        .when(rows.is_none(), |d| d.min_w_full())
                        .pr(px(PAD_RIGHT))
                        .gap(px(GUTTER_GAP))
                        .items_center()
                        .whitespace_nowrap()
                        .when(banded, |d| d.bg(band_ground))
                        // A selected line: the selection tint, under the
                        // text (the first child paints first).
                        .when(in_sel, |d| d.relative().child(div().absolute().inset_0().bg(p.selection)))
                        .child(
                            div()
                                .w(px(GUTTER_W))
                                .flex_none()
                                .text_right()
                                .font_family(scale::FONT_MONO)
                                .role_size(TextRole::Caption, cx)
                                .text_color(if banded { p.fg } else { p.ink_4 })
                                // The number on a line's first row only.
                                .when(first, |d| d.child(line_no.to_string())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .pl(px(indent_px))
                                .font_family(scale::FONT_MONO)
                                .role_size(TextRole::Caption, cx)
                                .line_height(px(LINE_H))
                                .text_color(p.term_fg)
                                .child(styled),
                        );
                    match &select {
                        Some((on_select, drag)) => {
                            let row = row
                                .id((list_id.clone(), SharedString::from(format!("line-{ix}"))))
                                .role(gpui::Role::ListItem)
                                .aria_label(SharedString::from(format!("Line {line_no}")));
                            let row = selectable_row(row, line_ix, selected.clone(), drag.clone(), on_select.clone());
                            note_line(row, line_ix, selected.as_ref(), geometry.as_ref(), GUTTER_W + GUTTER_GAP + indent_px).into_any_element()
                        }
                        None => row.into_any_element(),
                    }
                })
                .collect()
        })
        .scroll_axis_locked()
        .track_scroll(&handle)
        .size_full();
        let list = if wrapped.is_some() {
            list
        } else {
            // The widest line sizes the sideways scroll.
            let widest = self.lines.iter().enumerate().max_by_key(|(_, l)| l.chars().count()).map(|(i, _)| i);
            list.with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained).with_width_from_item(widest)
        };
        // Measures the view each frame; a new width re-wraps on the next.
        let probe = canvas(
            move |bounds, _window, cx| {
                let width = f32::from(bounds.size.width);
                if measured.read(cx).0.is_none_or(|w| (w - width).abs() > 0.5) {
                    measured.update(cx, |m, cx| {
                        m.0 = Some(width);
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div()
            .id(id)
            .relative()
            .size_full()
            .pt(px(PAD_TOP))
            .role(gpui::Role::Document)
            .aria_label("File contents")
            .child(probe)
            .child(list)
    }
}


/// The file preview's Markdown (docs/43 §2.5): it reads like an answer —
/// the transcript's renderer at the answer's scale (body 16 / 26, h1 24 / 32,
/// h2 20 / 28 with 28 above and 10 below, code blocks Raised), inline code on
/// the 9 % overlay, padded 16 / 20 / 24 on the sheet. Not the white page.
///
/// `host` says what the document's own pictures and links lead to.
pub fn markdown_view(id: impl Into<ElementId>, source: impl Into<SharedString>, host: DocumentHost, cx: &App) -> gpui::Div {
    markdown_view_with(id, source, None, None, host, cx)
}

/// Where a rendered document's links and pictures lead. The default has
/// neither: a link does nothing, and a relative picture says it is missing.
#[derive(Clone, Default)]
pub struct DocumentHost {
    /// The folder the document is in, which its relative pictures are
    /// beside.
    pub image_root: Option<SharedString>,
    /// Opens a link the person clicks.
    pub on_link: Option<crate::transcript::LinkHandler>,
}

/// [`markdown_view`] that selects (harness docs/90 10.1, F-039): a drag,
/// double or triple click over its text reports [`SpanEvent`](crate::transcript::SpanEvent)s for the
/// host's [`SpanSession`](crate::transcript::SpanSession), and `selection`
/// paints. The host turns a held span into its words with
/// [`document_selected_text`](crate::transcript::document_selected_text)
/// and into source lines with
/// [`document_source_lines`](crate::transcript::document_source_lines).
pub fn selectable_markdown_view(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    selection: Option<&crate::transcript::MessageSelection>,
    on_span: impl Fn(crate::transcript::SpanEvent, &mut gpui::Window, &mut App) + 'static,
    host: DocumentHost,
    cx: &App,
) -> gpui::Div {
    markdown_view_with(id, source, selection, Some(std::rc::Rc::new(on_span)), host, cx)
}

fn markdown_view_with(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    selection: Option<&crate::transcript::MessageSelection>,
    on_span: Option<crate::transcript::SpanHandler>,
    host: DocumentHost,
    cx: &App,
) -> gpui::Div {
    let p = cx.aui().colors;
    let style = crate::transcript::ProseStyle {
        ink: p.ink,
        code_ink: p.ink,
        code_bg: p.selected_overlay(),
        // The answer's body (turns.rs BODY_TEXT / BODY_LH / PARAGRAPH_GAP).
        role: TextRole::Read,
        paragraph_gap: 16.0,
    };
    let mut md = crate::transcript::markdown(id, source, style).settled(true).commonmark_breaks(true).image_root(host.image_root);
    if let Some(on_link) = host.on_link {
        md = md.on_link(move |target, window, cx| on_link(target, window, cx));
    }
    if let Some(on_span) = on_span {
        md = md.span_selection(selection).on_span_event(move |event, window, cx| on_span(event, window, cx));
    }
    div().w_full().pt(px(16.0)).px(px(20.0)).pb(px(24.0)).child(md)
}

/// The preview's loading body (docs/43 §2.5): the gutter and line bars at the
/// selected overlay, on the code view's grid; no spinner.
pub fn code_skeleton(widths: &[f32], cx: &App) -> gpui::Div {
    let sel = cx.aui().colors.selected_overlay();
    gpui_kit::base::v_flex().w_full().pt(px(PAD_TOP)).children(widths.iter().map(|&w| {
        h_flex()
            .h(px(LINE_H))
            .gap(px(GUTTER_GAP))
            .items_center()
            .child(h_flex().w(px(GUTTER_W)).flex_none().justify_end().child(div().w(px(18.0)).h(px(10.0)).rounded(px(5.0)).bg(sel)))
            .child(div().w(px(w)).h(px(10.0)).rounded(px(5.0)).bg(sel))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|s| s.to_string()).collect()
    }

    /// The pieces each row shows, for reading a wrap at a glance.
    fn pieces(lines: &[String], cols: usize) -> Vec<(usize, String, usize)> {
        wrap_rows(lines, cols).iter().map(|r| (r.line, expand_tabs(&lines[r.line])[r.start..r.end].to_string(), r.indent)).collect()
    }

    #[test]
    fn short_lines_are_one_row_each() {
        let l = lines(&["fn main() {", "", "}"]);
        let rows = wrap_rows(&l, 40);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(WrapRow::first));
    }

    #[test]
    fn a_long_line_breaks_after_a_space_and_keeps_its_text() {
        let l = lines(&["alpha beta gamma delta epsilon zeta eta theta"]);
        let got = pieces(&l, 20);
        assert_eq!(got.iter().map(|(_, s, _)| s.as_str()).collect::<String>(), l[0], "no character lost or doubled");
        assert_eq!(got[0].1, "alpha beta gamma ");
        assert!(got.iter().all(|(_, s, _)| s.trim_end().chars().count() <= 20), "{got:?}");
        assert!(got.len() > 1);
    }

    #[test]
    fn continuation_rows_sit_under_the_line_indentation() {
        let l = lines(&["        call(argument_one, argument_two, argument_three, argument_four)"]);
        let rows = wrap_rows(&l, 32);
        assert!(rows.len() > 1);
        assert_eq!(rows[0].indent, 0);
        assert!(rows[1..].iter().all(|r| r.indent == 8), "{rows:?}");
        // Each continuation fits the width left after its indent.
        let text = &l[0];
        for r in &rows[1..] {
            assert!(text[r.start..r.end].trim_end().chars().count() <= 32 - 8);
        }
    }

    #[test]
    fn a_word_longer_than_the_row_breaks_mid_word() {
        let word = "x".repeat(50);
        let l = lines(&[&word]);
        let got = pieces(&l, 20);
        assert_eq!(got.iter().map(|(_, s, _)| s.len()).collect::<Vec<_>>(), vec![20, 20, 10]);
    }

    #[test]
    fn a_too_narrow_view_does_not_wrap() {
        let l = lines(&["a fairly long line of code that would wrap"]);
        assert_eq!(wrap_rows(&l, MIN_WRAP_COLS - 1).len(), 1);
    }

    #[test]
    fn tabs_wrap_as_four_spaces() {
        let l = lines(&["\tlet value = compute(first_argument, second_argument);"]);
        let rows = wrap_rows(&l, 24);
        assert!(rows.len() > 1);
        assert!(rows[1..].iter().all(|r| r.indent == 4));
    }

    #[test]
    fn runs_slice_to_the_row() {
        let run = |len| TextRun { len, font: gpui::font("Menlo"), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let runs = vec![run(5), run(3), run(10)];
        let cut = slice_runs(&runs, 4, 12);
        assert_eq!(cut.iter().map(|r| r.len).collect::<Vec<_>>(), vec![1, 3, 4]);
    }

    #[test]
    fn a_reveal_lands_three_lines_above_its_band() {
        assert_eq!(reveal_top_row(&(2953..2956), 5000), 2949);
        assert_eq!(reveal_top_row(&(2..3), 10), 0);
        assert_eq!(reveal_top_row(&(40..41), 20), 19);
    }

    /// harness docs/90 10.1 (F-039): the rendered preview selects. A drag
    /// across a paragraph reports span events the host folds into a held
    /// selection, whose words and source lines read back; the plain view
    /// reports nothing.
    mod selectable {
        use crate::transcript::{document_selected_text, document_source_lines, MessageSelection, SpanEvent, SpanSession};
        use gpui::{div, point, prelude::*, px, Context, IntoElement, Modifiers, MouseButton, Render, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        const SOURCE: &str = "# Brief\n\nShip the importer before Friday, with tests over both paths.\n";

        struct Host {
            selectable: bool,
            got: Rc<RefCell<Vec<SpanEvent>>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let got = self.got.clone();
                let view = if self.selectable {
                    super::super::selectable_markdown_view("md", SOURCE, None, move |event, _, _| got.borrow_mut().push(event), super::super::DocumentHost::default(), cx)
                } else {
                    super::super::markdown_view("md", SOURCE, super::super::DocumentHost::default(), cx)
                };
                div().w(px(600.0)).child(view)
            }
        }

        fn drag(cx: &mut gpui::TestAppContext, selectable: bool) -> Vec<SpanEvent> {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let got = Rc::new(RefCell::new(Vec::new()));
            let host = got.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Host { selectable, got: host });
            vc.run_until_parked();
            // Find the paragraph's row: a press there reports its cell.
            for y in (40..200).step_by(4) {
                got.borrow_mut().clear();
                let y = px(y as f32);
                vc.simulate_mouse_down(point(px(24.0), y), MouseButton::Left, Modifiers::default());
                vc.simulate_mouse_move(point(px(160.0), y), Some(MouseButton::Left), Modifiers::default());
                vc.simulate_mouse_up(point(px(160.0), y), MouseButton::Left, Modifiers::default());
                vc.run_until_parked();
                let events = got.borrow().clone();
                if events.iter().any(|e| matches!(e, SpanEvent::Press { cell, .. } if cell.as_str() == "p1")) {
                    return events;
                }
            }
            let rest = got.borrow().clone();
            rest
        }

        #[gpui::test]
        fn a_drag_over_the_rendered_preview_selects_its_words(cx: &mut gpui::TestAppContext) {
            let events = drag(cx, true);
            let mut session = SpanSession::default();
            let mut held: Option<MessageSelection> = None;
            for event in &events {
                held = session.apply(held, event);
            }
            let held = held.unwrap_or_else(|| panic!("a drag over the paragraph holds a selection: {events:?}"));
            let words = document_selected_text(SOURCE, &held).expect("the selection reads back");
            assert!(words.starts_with("Ship") && words.len() > 4, "the dragged words: {words:?}");
            assert_eq!(document_source_lines(SOURCE, &held), Some((3, 3)));
        }

        #[gpui::test]
        fn the_plain_preview_reports_no_selection(cx: &mut gpui::TestAppContext) {
            assert!(drag(cx, false).is_empty());
        }
    }
}
