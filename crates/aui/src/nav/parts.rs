//! Sidebar building blocks: the shared gutter, the primary nav rows
//! (`.nav .it`) and the chevron on the swap spring.

use aui_icons::{icon, IconName};
use aui_motion::{spring_phase, SpringKind};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{
    div, prelude::*, px, radians, App, ElementId, IntoElement, Hsla, SharedString, Window,
};
use gpui_kit::base::h_flex;

use crate::interact::paint::{PaintStates, StatePaint};
use crate::util::ClickHandler;

/// One gutter for every sidebar row kind.
///
/// Column edge → leading box ([`NAV_GUTTER`]), the box holding a nav icon, a
/// group label's first glyph (or its chevron), or the session dot
/// ([`LEADING_BOX`]), and the label gap after it — so every label and title
/// starts at [`NAV_LABEL_X`]. On the 4/8 grid: the leading centre lands at
/// 8 + 10 = 18 px from the column edge and the labels at 8 + 20 + 4 = 32 px
/// (the Claude frame: glyph centre ≈ 36 at 2×, labels ≈ 64 at 2×).
/// Rows that keep an 8 px ground margin ([`crate::nav::session_row`]'s
/// `SR_MARGIN_X`) carry the gutter in that margin and start their content
/// flush; margin-free rows (`NavItem`) pad it instead.
pub(crate) const NAV_GUTTER: f32 = 8.0;
/// Width of the box holding a nav icon, a group label's first glyph, or the
/// session dot, all centred on one x. See [`NAV_GUTTER`].
pub(crate) const LEADING_BOX: f32 = 20.0;
/// Where every label and title starts: [`NAV_GUTTER`] + [`LEADING_BOX`] +
/// the 4 px label gap. See [`NAV_GUTTER`].
#[expect(dead_code)]
pub(crate) const NAV_LABEL_X: f32 = 32.0;
/// The 4 px gap between the leading box and the label. A token-scale step,
/// not a literal; equals `NAV_LABEL_X - NAV_GUTTER - LEADING_BOX`.
const NAV_LABEL_GAP: f32 = 4.0;
/// Right padding of a nav row; the ground runs nearer the column edge than
/// the labels do.
const NAV_PAD_RIGHT: f32 = 8.0;
/// `.chev{width:12px;height:12px}` — the default; rows that override it
/// (`.pj .chev` 11 px, `.n .chev` 10 px) pass their own size to
/// [`chevron_sized`].
pub(crate) const CHEVRON: f32 = 12.0;

/// A `.chev` glyph rotated 0° (closed) → 90° (open) on the swap spring, at the
/// default 12 px.
pub(crate) fn chevron(id: impl Into<ElementId>, open: bool, color: Hsla, window: &mut Window, cx: &mut App) -> impl IntoElement {
    chevron_sized(id, open, color, CHEVRON, window, cx)
}

/// [`chevron`] at an explicit `size` in design px, for the rows whose CSS
/// narrows the glyph (`.pj .chev` 11 px, the file tree's `.n .chev` 10 px).
pub(crate) fn chevron_sized(id: impl Into<ElementId>, open: bool, color: Hsla, size: f32, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let id: ElementId = id.into();
    let phase = spring_phase((id, "chevron"), open, SpringKind::Swap, window, cx);
    icon(IconName::Chev).size(px(size)).color(color).rotate(radians(phase * std::f32::consts::FRAC_PI_2))
}

/// A primary nav row. Build with [`nav_item`].
#[derive(IntoElement)]
pub struct NavItem {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    count: Option<SharedString>,
    count_warning: bool,
    on_click: Option<ClickHandler>,
}

/// `Tasks`, `Automations`, `Inbox`…
pub fn nav_item(id: impl Into<ElementId>, glyph: IconName, label: impl Into<SharedString>) -> NavItem {
    NavItem { id: id.into(), icon: glyph, label: label.into(), count: None, count_warning: false, on_click: None }
}

impl NavItem {
    /// The mono count at the right.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// Colours the count in warning (the inbox with items that need the person).
    pub fn count_warning(mut self) -> Self {
        self.count_warning = true;
        self
    }

    /// Click handler.
    #[expect(dead_code)]
    pub(crate) fn on_click(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for NavItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let mut row = h_flex()
            .id(id)
            .w_full()
            .h(cx.aui().metrics.row)
            .flex_none()
            .gap(px(NAV_LABEL_GAP))
            .pl(px(NAV_GUTTER))
            .pr(px(NAV_PAD_RIGHT))
            .rounded(px(scale::R_SM))
            .paint_states(StatePaint::new().ink(p.fg_muted, p.ink), &p)
            .ui(TextRole::Body, cx)
            .medium()
            .cursor_pointer()
            .child(div().flex_none().w(px(LEADING_BOX)).flex().items_center().justify_center().child(icon(self.icon).color(p.fg_muted)))
            .child(div().min_w(px(0.0)).truncate().child(self.label));
        if let Some(count) = self.count {
            row = row.child(div().flex_1()).child(
                div()
                    .mono(TextRole::Caption, cx)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if self.count_warning { p.warning } else { p.fg_muted })
                    .child(count),
            );
        }
        if let Some(on_click) = self.on_click {
            row = row.on_click(move |e, w, cx| on_click(e, w, cx));
        }
        row
    }
}
