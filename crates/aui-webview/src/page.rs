//! The scripted fake page: the "Simple pricing" mock the in-memory browser
//! shows.
//!
//! This is the page card 51 (`design/src/cards/workbench/51-browser.html`) is
//! drawn over. [`page_body`] is the document, which the live pane renders
//! before it adds overlays of its own.
//!
//! Page content is a document, not app chrome: it is painted from
//! [`aui_tokens::light`] whatever the app's theme is, exactly as a real
//! webview would be.
//!
//! [`fake_elements`] exposes the boxes of the elements the document draws, so
//! [`crate::fake::FakeWebBackend`] can hit-test a pointer against real
//! geometry instead of pretending.

use aui_tokens::TextRole;
use aui_tokens::{light, AuiStyled, Palette};
use gpui::{div, prelude::*, px, App, Div, FontWeight, IntoElement, SharedString};
use gpui_kit::base::{h_flex, v_flex};

/// `.page{padding:30px 36px}`.
const PAGE_PAD_Y: f32 = 30.0;
const PAGE_PAD_X: f32 = 36.0;
const H1_GAP: f32 = 6.0;
/// `.page p{font-size:13px;margin:0 0 18px;max-width:50ch}` — 50ch of Geist 13.
const LEAD_GAP: f32 = 18.0;
const LEAD_MEASURE: f32 = 445.0;
/// `.cards{gap:14px}`; `.pc{width:150px;border-radius:10px;padding:14px;font-size:12px}`.
const CARDS_GAP: f32 = 14.0;
const CARD_W: f32 = 150.0;
const CARD_RADIUS: f32 = 10.0;
const CARD_PAD: f32 = 14.0;
const CARD_TITLE_GAP: f32 = 6.0;
/// `.pc .cta{margin-top:10px;padding:6px 10px;border-radius:6px}`.
const CTA_TOP: f32 = 10.0;
const CTA_PAD_Y: f32 = 6.0;
const CTA_PAD_X: f32 = 10.0;
const CTA_RADIUS: f32 = 6.0;

/// `.hover{left:36px;top:70px;width:392px;height:34px}`.
const HOVER_LEFT: f32 = 36.0;
const HOVER_TOP: f32 = 70.0;
const HOVER_W: f32 = 392.0;
const HOVER_H: f32 = 34.0;
/// `.sel{top:126px;width:150px;height:118px}`.
const SEL_TOP: f32 = 126.0;
const SEL_W: f32 = 150.0;
const SEL_H: f32 = 118.0;
/// Where the design drops the first pin, at the headline's top-right corner.
const PIN_1: (f32, f32) = (222.0, 30.0);

/// The `h1`'s box: it starts at the page's padding and its right edge is where
/// the design drops the first pin (`PIN_1.0`), one `h1` line tall.
const H1_TOP: f32 = PAGE_PAD_Y;
const H1_W: f32 = PIN_1.0 - PAGE_PAD_X;
const H1_H: f32 = 34.0;

/// One element of the fake document, as the annotator sees it.
///
/// The boxes are the design's own numbers, so a pointer hit-test lands
/// exactly where card 51 draws its outline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FakeElement {
    /// The CSS path (`div.card.starter`).
    pub(crate) selector: SharedString,
    /// The tag the outline's label leads with (`p`).
    pub(crate) label: SharedString,
    /// The top-left corner in page coordinates.
    pub(crate) origin: (f32, f32),
    /// The box in page pixels.
    pub(crate) size: (f32, f32),
    /// The source location a mapped dev server would report.
    pub(crate) source: SharedString,
}

/// The elements the fake page offers the annotator: the headline, the lead
/// paragraph and the three plan cards, front to back.
pub(crate) fn fake_elements() -> Vec<FakeElement> {
    let element = |selector: &'static str, label: &'static str, origin: (f32, f32), size: (f32, f32), source: &'static str| FakeElement {
        selector: SharedString::from(selector),
        label: SharedString::from(label),
        origin,
        size,
        source: SharedString::from(source),
    };
    let card_left = |column: f32| PAGE_PAD_X + column * (CARD_W + CARDS_GAP);
    vec![
        element("h1", "h1", (PAGE_PAD_X, H1_TOP), (H1_W, H1_H), "pricing.tsx:31"),
        element("p.lead", "p", (HOVER_LEFT, HOVER_TOP), (HOVER_W, HOVER_H), "pricing.tsx:34"),
        element("div.card.starter", "div", (card_left(0.0), SEL_TOP), (SEL_W, SEL_H), "pricing.tsx:42"),
        element("div.card.team", "div", (card_left(1.0), SEL_TOP), (SEL_W, SEL_H), "pricing.tsx:43"),
        element("div.card.enterprise", "div", (card_left(2.0), SEL_TOP), (SEL_W, SEL_H), "pricing.tsx:44"),
    ]
}

/// The document on its own: the headline, the lead and the three plan cards,
/// with no annotator overlays. The caller positions overlays against it in the
/// same coordinates [`fake_elements`] reports.
pub(crate) fn page_body(cx: &App) -> Div {
    let w = light();
    div()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .py(px(PAGE_PAD_Y))
        .px(px(PAGE_PAD_X))
        .bg(w.surface_1)
        .text_color(w.ink)
        .ui(TextRole::Body, cx)
        .child(div().mb(px(H1_GAP)).ui(TextRole::H1, cx).font_weight(FontWeight::BOLD).child("Simple pricing"))
        .child(
            div()
                .mb(px(LEAD_GAP))
                .max_w(px(LEAD_MEASURE))
                .ui(TextRole::Body, cx)
                .text_color(w.fg_muted)
                .child("Start free, upgrade when your team needs it. All plans include unlimited worktrees."),
        )
        .child(
            h_flex()
                .items_start()
                .gap(px(CARDS_GAP))
                .child(plan_card(w, "Starter", "$0 / month", "3 agents, local only", "Try free", true, cx))
                .child(plan_card(w, "Team", "$24 / seat", "SSH + cloud VMs", "Choose", false, cx))
                .child(plan_card(w, "Enterprise", "Custom", "SSO, audit, support", "Contact", false, cx)),
        )
}

/// `.pc`: one pricing card of the sample page.
fn plan_card(w: Palette, title: &'static str, price: &'static str, detail: &'static str, cta: &'static str, primary: bool, cx: &App) -> impl IntoElement {
    let (cta_bg, cta_ink) = if primary { (w.accent, w.bg) } else { (w.surface_2, w.ink) };
    v_flex()
        .flex_none()
        .w(px(CARD_W))
        .p(px(CARD_PAD))
        .rounded(px(CARD_RADIUS))
        .border_1()
        .border_color(w.line)
        .ui(TextRole::Caption, cx)
        .child(div().mb(px(CARD_TITLE_GAP)).ui(TextRole::Subtitle, cx).font_weight(FontWeight::BOLD).child(title))
        .child(div().child(price))
        .child(div().child(detail))
        // The CTA is an inline-block: it hugs its label on its own line.
        .child(
            h_flex().mt(px(CTA_TOP)).child(
            div()
                .py(px(CTA_PAD_Y))
                .px(px(CTA_PAD_X))
                .rounded(px(CTA_RADIUS))
                .bg(cta_bg)
                .text_color(cta_ink)
                .medium()
                .child(cta),
        ))
}
