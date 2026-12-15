//! The one card shape of the transcript (harness docs/95 3.1).
//!
//! Every card — tool, tool group, tasks, items, workers, approval, question,
//! plan, error, handoff — draws through [`card_frame`]: `surface-2` fill
//! (the reference's cards sit one step above the ground), radius 10, a 1 px
//! `line` border, no shadow. A card that needs the person (a pending
//! approval or question, a failure with a retry) draws that border in its
//! status colour at 70 % instead; nothing else is ever marked.
//!
//! Two builders sit on the frame:
//! - [`TranscriptCard`] (`.card` / `.card-h` / `.card-b`): collapsible — a
//!   36 px `t-body` header padded 0 / 8 / 0 / 12 that tints on hover and
//!   carries the chevron at the right; a body behind a 1 px `line` rule that
//!   opens on `spring.moderate` and closes on a 0.12 s exit, its content
//!   fading in 80 ms after the height starts.
//! - [`CardShell`]: a card that does not fold — a `t-body` title with
//!   `t-caption` metadata at the right, body parts padded 12, and one footer
//!   action row ([`card_footer`]): hint left, spacer, secondary, primary
//!   right. Cards with a richer header (approval, question, handoff) draw it
//!   themselves inside [`card_frame`], with a 16 px [`card_icon`] — no tile.

use aui_motion::{collapse_fluid, collapse_fluid_opacity};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, radians, AnyElement, App, ElementId, IntoElement, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::record_ax_label;
use crate::icons::{icon, IconName};
use crate::util::ClickHandler;

/// D4 header: gap 8, padding 0 / 8 / 0 / 12.
const HEADER_GAP: f32 = 8.0;
const HEADER_PAD_LEFT: f32 = 12.0;
const HEADER_PAD_RIGHT: f32 = 8.0;
/// The header height, in both densities.
pub(crate) const CARD_HEADER_H: f32 = scale::CARD_HEAD;
/// The chevron at the header's right: 12 px, muted, 4 px in from the cluster.
const CHEVRON: f32 = 12.0;
/// Cards and blocks: the container radius, 10.
pub(crate) const CARD_RADIUS: f32 = scale::SHAPE_CONTAINER;
/// The status ring's alpha on a card that needs the person.
pub(crate) const ATTENTION_RING_ALPHA: f32 = 0.7;
/// A card's side padding: header, body sections and footer.
pub(crate) const CARD_PAD_X: f32 = 12.0;
/// The header glyph: monochrome, no tile.
pub(crate) const CARD_ICON: f32 = 16.0;
/// Inner wells (a command, options, a diff) inside a card.
pub(crate) const CARD_WELL_RADIUS: f32 = 6.0;
/// The footer row's vertical padding and the gap between its controls.
const FOOTER_PAD_Y: f32 = 8.0;
const FOOTER_GAP: f32 = 8.0;
/// The header's vertical padding when its title wraps or carries a caption
/// line (the 36 px minimum holds a single line).
const SHELL_HEAD_PAD_Y: f32 = 8.0;

/// The frame every transcript card draws in: `surface-2`, radius 10, a 1 px
/// `line` border — or `attention`'s colour at 70 % on a card that needs the
/// person — and its content clipped to the corners.
pub(crate) fn card_frame(id: impl Into<ElementId>, attention: Option<gpui::Hsla>, p: &aui_tokens::Palette) -> gpui::Stateful<gpui::Div> {
    let edge = attention.map(attention_edge).unwrap_or(p.line);
    v_flex().id(id.into()).w_full().rounded(px(CARD_RADIUS)).bg(p.surface_2).border_1().border_color(edge).overflow_hidden()
}

/// A card header's glyph: 16 px, `fg-muted` unless the caller colours it.
pub(crate) fn card_icon(name: IconName, color: gpui::Hsla) -> impl IntoElement {
    div().flex_none().child(icon(name).size(px(CARD_ICON)).color(color))
}

/// The footer action row: a 1 px `line` rule above; the caller adds the
/// hint, a spacer, the secondary actions and the primary at the right.
pub(crate) fn card_footer(p: &aui_tokens::Palette) -> gpui::Div {
    h_flex().w_full().items_center().gap(px(FOOTER_GAP)).px(px(CARD_PAD_X)).py(px(FOOTER_PAD_Y)).border_t_1().border_color(p.line)
}

/// A card that does not fold. Build with [`card_shell`].
#[derive(IntoElement)]
pub(crate) struct CardShell {
    id: ElementId,
    attention: Option<gpui::Hsla>,
    title: Option<AnyElement>,
    meta: Vec<AnyElement>,
    body: Vec<AnyElement>,
    footer: Option<AnyElement>,
}

/// An empty [`CardShell`].
pub(crate) fn card_shell(id: impl Into<ElementId>) -> CardShell {
    CardShell { id: id.into(), attention: None, title: None, meta: Vec::new(), body: Vec::new(), footer: None }
}

impl CardShell {
    /// The border in `status` at 70 % (a card waiting on the person).
    pub(crate) fn attention(mut self, status: Option<gpui::Hsla>) -> Self {
        self.attention = status;
        self
    }

    /// The title: drawn `t-body` in `ink` unless the element styles itself.
    pub(crate) fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    /// Metadata at the header's right (a count, a state tag, a countdown).
    pub(crate) fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta.push(meta.into_any_element());
        self
    }

    /// A body part, in order. Parts pad themselves (`CARD_PAD_X`).
    pub(crate) fn child(mut self, el: impl IntoElement) -> Self {
        self.body.push(el.into_any_element());
        self
    }

    /// The footer action row ([`card_footer`]).
    pub(crate) fn footer(mut self, el: impl IntoElement) -> Self {
        self.footer = Some(el.into_any_element());
        self
    }
}

impl RenderOnce for CardShell {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let mut frame = card_frame(self.id, self.attention, &p);
        if self.title.is_some() || !self.meta.is_empty() {
            let text = v_flex().flex_1().min_w(px(0.0)).ui(TextRole::Body, cx).text_color(p.ink).children(self.title);
            let header = h_flex()
                .w_full()
                .min_h(px(CARD_HEADER_H))
                .py(px(SHELL_HEAD_PAD_Y))
                .px(px(CARD_PAD_X))
                .gap(px(HEADER_GAP))
                .items_center()
                .child(text)
                .child(h_flex().flex_none().items_center().gap(px(HEADER_GAP)).ui(TextRole::Caption, cx).text_color(p.fg_muted).children(self.meta));
            frame = frame.child(header);
        }
        frame.children(self.body).children(self.footer)
    }
}

/// A collapsible transcript card. Build with [`transcript_card`].
#[derive(IntoElement)]
pub(crate) struct TranscriptCard {
    id: ElementId,
    open: bool,
    header: Vec<AnyElement>,
    body: Option<AnyElement>,
    unmount_when_closed: bool,
    chevron: bool,
    hover_tint: bool,
    header_height: Option<gpui::Pixels>,
    body_border: bool,
    attention: Option<gpui::Hsla>,
    flat: bool,
    on_toggle: Option<ClickHandler>,
}

/// An empty card; add header parts with [`TranscriptCard::header`] and a body
/// with [`TranscriptCard::body`].
pub(crate) fn transcript_card(id: impl Into<ElementId>, open: bool) -> TranscriptCard {
    TranscriptCard { id: id.into(), open, header: Vec::new(), body: None, unmount_when_closed: false, chevron: true, hover_tint: true, header_height: None, body_border: true, attention: None, flat: false, on_toggle: None }
}

impl TranscriptCard {
    /// Appends a header part (glyph, label, spacer, meta).
    pub(crate) fn header(mut self, el: impl IntoElement) -> Self {
        self.header.push(el.into_any_element());
        self
    }

    /// An optional header part (a status glyph only some states draw).
    pub(crate) fn children_header(mut self, el: Option<impl IntoElement>) -> Self {
        if let Some(el) = el {
            self.header.push(el.into_any_element());
        }
        self
    }

    /// The body, drawn behind a 1 px top border and collapsed when closed.
    pub(crate) fn body(mut self, el: impl IntoElement) -> Self {
        self.body = Some(el.into_any_element());
        self
    }

    /// Drop the body after the exit animation so its actions also leave
    /// the accessibility tree. Other cards keep their child state by default.
    pub(crate) fn unmount_when_closed(mut self) -> Self {
        self.unmount_when_closed = true;
        self
    }

    /// Overrides the 36 px header (the thinking block and todo list use 32).
    pub(crate) fn header_height(mut self, height: impl Into<gpui::Pixels>) -> Self {
        self.header_height = Some(height.into());
        self
    }

    /// Drops the 1 px line between header and body (the thinking block).
    pub(crate) fn body_border(mut self, border: bool) -> Self {
        self.body_border = border;
        self
    }

    /// Marks a card that needs the person: a 1 px border in `status` at
    /// 70 % (warning for an approval or question, danger for a failure with
    /// a retry). `None` is no border. The colour leaves the moment the card
    /// resolves.
    #[expect(dead_code)]
    pub(crate) fn attention(mut self, status: Option<gpui::Hsla>) -> Self {
        self.attention = status;
        self
    }

    /// Draws the card as a row inside another card (a tool group's calls,
    ///  "nothing nests"): no surface, no radius, a 1 px `line` rule
    /// above the header.
    pub(crate) fn flat(mut self, flat: bool) -> Self {
        self.flat = flat;
        self
    }

    /// Hides the chevron (cards that never collapse).
    pub(crate) fn chevron(mut self, show: bool) -> Self {
        self.chevron = show;
        self
    }

    /// Disables the header hover tint (non-interactive headers).
    pub(crate) fn hover_tint(mut self, tint: bool) -> Self {
        self.hover_tint = tint;
        self
    }

    /// Header click.
    pub(crate) fn on_toggle(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl RenderOnce for TranscriptCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let header_id: ElementId = (id.clone(), "header").into();
        // A header that toggles hovers with the one model.
        let paint = StatePaint::new().tint(self.hover_tint).pressable(false);

        // The body's motion runs whether or not there is a body, so the
        // chevron turns on the same curve the height follows.
        let fade = collapse_fluid_opacity((id.clone(), "body"), self.open, window, cx);
        let (reveal, progress) = match self.body {
            Some(body) => {
                let body = div().w_full().opacity(fade).when(self.body_border, |d| d.border_t_1().border_color(p.line)).child(body).into_any_element();
                let (reveal, progress) = collapse_fluid((id.clone(), "body"), self.open, body, window, cx);
                let mounted = !self.unmount_when_closed || self.open || progress > 0.0;
                (mounted.then_some(reveal), progress)
            }
            None => (None, if self.open { 1.0 } else { 0.0 }),
        };

        let mut header = h_flex()
            .id(header_id.clone())
            .w_full()
            .h(self.header_height.unwrap_or(px(CARD_HEADER_H)))
            .flex_none()
            .gap(px(HEADER_GAP))
            .pl(px(HEADER_PAD_LEFT))
            .pr(px(HEADER_PAD_RIGHT))
            .paint_states(paint, &p)
            .text_role(TextRole::Body, cx)
            .text_color(p.ink)
            .cursor_pointer()
            .children(self.header);
        if self.chevron {
            header = header.child(
                div()
                    .flex_none()
                    .ml(px(4.0))
                    .child(icon(IconName::Chev).size(px(CHEVRON)).color(p.fg_muted).rotate(radians(progress * std::f32::consts::FRAC_PI_2))),
            );
        }
        if let Some(on_toggle) = self.on_toggle {
            // The header is the expand/collapse control: it names itself so
            // the toggle is reachable by label ("Expand tool output").
            let label = if self.open { "Collapse section" } else { "Expand section" };
            record_ax_label(label);
            header = header.role(gpui::Role::Button).aria_label(label).on_click(move |e, w, cx| on_toggle(e, w, cx));
        }

        let mut card = if self.flat {
            v_flex().id(id.clone()).w_full().border_t_1().border_color(p.line)
        } else {
            card_frame(id.clone(), self.attention, &p)
        };
        card = card.child(header);
        if let Some(reveal) = reveal {
            card = card.child(reveal);
        }
        card
    }
}

/// The border colour of a card that needs the person: `status` at 70 %, drawn as the card's own 1 px border — the only border a
/// transcript card ever wears.
pub(crate) fn attention_edge(status: gpui::Hsla) -> gpui::Hsla {
    status.alpha(ATTENTION_RING_ALPHA)
}
