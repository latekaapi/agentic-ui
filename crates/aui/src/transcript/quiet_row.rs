//! The quiet row (D4, docs/41 §2.4): a transcript line that only reports —
//! "Worked for…", "Thought for…", a resolved approval or answer, a loaded
//! skill, the live activity line. It carries no surface (docs/83 §5): 32 px,
//! padded 8 at the sides and bleeding 8 px outside the measure so its text
//! sits on the measure's edge, gap 8, `t-body` muted. A row that toggles
//! wears a 12 px chevron **after** its label (the reference's shape) and,
//! on hover, lifts its text to the foreground — no background at rest or on
//! hover; the whole row is the toggle. A row that cannot toggle (a resolved
//! approval) leads with its status glyph instead and never reacts to the
//! pointer.

use aui_motion::{collapse_fluid, collapse_fluid_opacity};
use aui_tokens::{ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, radians, AnyElement, App, ElementId, Hsla, IntoElement, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::record_ax_label;
use crate::icons::{icon, IconName};
use crate::util::ClickHandler;

/// Row height: the shared row (`Metrics::control`, 32 / compact 28).
pub fn quiet_row_h(cx: &App) -> gpui::Pixels {
    cx.aui().metrics.control
}
/// Side padding, and how far the row bleeds past the measure on each side.
pub const QUIET_ROW_BLEED: f32 = 8.0;
/// Gap between the row's parts.
const GAP: f32 = 8.0;
/// The chevron after a toggling row's label.
const CHEVRON: f32 = 12.0;

/// What leads a quiet row.
pub(crate) enum QuietLead {
    /// A toggling row: the chevron after the parts, turned a quarter while
    /// open.
    Chevron,
    /// A row that reports a state: its glyph (a check, a spinner).
    Glyph(AnyElement),
}

/// One quiet row. Build with [`quiet_row`].
#[derive(IntoElement)]
pub struct QuietRow {
    id: ElementId,
    lead: QuietLead,
    open: bool,
    parts: Vec<AnyElement>,
    body: Option<AnyElement>,
    label: Option<gpui::SharedString>,
    on_toggle: Option<ClickHandler>,
}

/// A quiet row that toggles: the parts added with [`QuietRow::part`], then
/// the chevron. `open` turns the chevron and shows the body.
pub fn quiet_row(id: impl Into<ElementId>, open: bool) -> QuietRow {
    QuietRow { id: id.into(), lead: QuietLead::Chevron, open, parts: Vec::new(), body: None, label: None, on_toggle: None }
}

/// A quiet row that reports and never toggles: `glyph` first (a check, a
/// spinner), then the parts.
pub fn quiet_status_row(id: impl Into<ElementId>, glyph: impl IntoElement) -> QuietRow {
    QuietRow { id: id.into(), lead: QuietLead::Glyph(glyph.into_any_element()), open: false, parts: Vec::new(), body: None, label: None, on_toggle: None }
}

impl QuietRow {
    /// Appends a part (a glyph, the title, a mono tail).
    pub fn part(mut self, el: impl IntoElement) -> Self {
        self.parts.push(el.into_any_element());
        self
    }

    /// What the row shows while open, under it (the thinking trace). A row
    /// whose open content the host lays out as its own rows (the turn fold)
    /// has no body.
    pub fn body(mut self, el: impl IntoElement) -> Self {
        self.body = Some(el.into_any_element());
        self
    }

    /// Shows the body of a status row (whose lead is not a chevron): the
    /// live row opens to its run's cards.
    pub(crate) fn open_body(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The accessible name of the toggle; defaults to "Expand section" /
    /// "Collapse section".
    pub fn label(mut self, label: impl Into<gpui::SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The row's click (and Space / Enter while focused).
    pub fn on_toggle(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl RenderOnce for QuietRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let row_id: ElementId = (id.clone(), "row").into();
        let toggles = self.on_toggle.is_some();
        // A toggling row lifts its ink on hover and draws no fill (docs/83
        // §5: "no background"); the chevron inherits that ink.
        let paint = StatePaint::new().tint(false).ink(p.fg_muted, p.ink).disabled(!toggles).pressable(false);

        let fade = collapse_fluid_opacity((id.clone(), "body"), self.open, window, cx);
        let (reveal, progress) = match self.body {
            Some(body) => {
                let body = div().w_full().opacity(fade).child(body).into_any_element();
                let (reveal, progress) = collapse_fluid((id.clone(), "body"), self.open, body, window, cx);
                (Some(reveal), progress)
            }
            None => {
                // No body to measure: the chevron still turns on the fold's
                // own curve, keyed like a body would be.
                let (_, progress) = collapse_fluid((id.clone(), "body"), self.open, div().into_any_element(), window, cx);
                (None, progress)
            }
        };

        let (lead, trail) = match self.lead {
            QuietLead::Chevron => (
                None,
                Some(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .child(icon(IconName::Chev).size(px(CHEVRON)).rotate(radians(progress * std::f32::consts::FRAC_PI_2))),
                ),
            ),
            QuietLead::Glyph(glyph) => (Some(div().flex_none().flex().items_center().child(glyph)), None),
        };
        let mut row = h_flex()
            .id(row_id)
            .h(quiet_row_h(cx))
            .mx(px(-QUIET_ROW_BLEED))
            .px(px(QUIET_ROW_BLEED))
            .gap(px(GAP))
            .items_center()
            .text_color(p.fg_muted)
            .paint_states(paint, &p)
            .text_role(TextRole::Body, cx)
            .whitespace_nowrap()
            .overflow_hidden()
            .children(lead)
            .children(self.parts)
            .children(trail);
        if let Some(on_toggle) = self.on_toggle {
            let label = self.label.unwrap_or_else(|| if self.open { "Collapse section".into() } else { "Expand section".into() });
            record_ax_label(label.as_ref());
            row = row
                .cursor_pointer()
                .role(gpui::Role::Button)
                .aria_label(label)
                .on_click(move |e, w, cx| on_toggle(e, w, cx));
        }
        let mut col = v_flex().w_full().child(row);
        if let Some(reveal) = reveal {
            col = col.child(reveal);
        }
        col
    }
}

/// The D4 status check: a bare check in `color` (success), 1.8 stroke
/// (the bold twin of the 1.5 sprite), 14 px — no soft ground.
pub(crate) fn status_check(color: Hsla) -> impl IntoElement {
    icon(IconName::Check).size(px(STATUS_GLYPH)).color(color).lit(true)
}

/// The D4 status cross: a bare ✕ in danger, 14 px.
pub(crate) fn status_cross(color: Hsla) -> impl IntoElement {
    icon(IconName::X).size(px(STATUS_GLYPH)).color(color).lit(true)
}

/// The D4 neutral status glyph for something that never ran (a cancelled
/// approval): the small stop square in `color` (a quiet ink, never danger),
/// 14 px — no verdict, so no check and no cross.
pub(crate) fn status_skipped(color: Hsla) -> impl IntoElement {
    icon(IconName::Stop).size(px(STATUS_GLYPH)).color(color).lit(true)
}

/// The waiting glyph: an empty ring in `color` (a quiet ink) for a call that
/// has not run because it waits on the person, the mark a todo not started
/// wears.
pub(crate) fn status_waiting(color: Hsla) -> impl IntoElement {
    div().flex_none().size(px(STATUS_GLYPH)).p(px(1.5)).child(div().size_full().rounded_full().border(px(1.5)).border_color(color))
}

/// The status glyph size in card headers and quiet rows.
pub(crate) const STATUS_GLYPH: f32 = 14.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_row_has_no_toggle_and_a_fold_row_starts_closed() {
        let row = quiet_status_row("r", div());
        assert!(row.on_toggle.is_none());
        assert!(matches!(row.lead, QuietLead::Glyph(_)));
        let fold = quiet_row("f", false);
        assert!(!fold.open);
        assert!(matches!(fold.lead, QuietLead::Chevron));
    }

    #[test]
    fn the_row_bleeds_its_own_padding() {
        // The text must land on the measure's edge: the bleed and the
        // padding are the same number.
        assert_eq!(QUIET_ROW_BLEED, 8.0);
    }
}
