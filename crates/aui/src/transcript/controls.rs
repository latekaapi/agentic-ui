//! The three controls the D4 cards use (2.7): a **text**
//! control (28 px, radius 6, muted → foreground on hover), a **secondary**
//! one (Raised-lit with a `line` border) and the one **primary** (the foreground
//! fill, frame-coloured text, 600). And the faint mono key hints that open a
//! card's footer.

use aui_tokens::{AuiStyled, Palette};
use aui_tokens::TextRole;
use gpui::{div, prelude::*, px, App, ElementId, SharedString};
use gpui_kit::base::h_flex;

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::record_ax_label;
use crate::icons::{icon, IconName};

/// Control height and radius.
pub(crate) const CONTROL_H: f32 = 28.0;
const CONTROL_RADIUS: f32 = 6.0;
const CONTROL_PAD_X: f32 = 10.0;

/// Which of the three a control is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlKind {
    /// Text only: muted, the foreground and the 5 % overlay on hover.
    Text,
    /// Raised-lit with a `line` border.
    Secondary,
    /// The foreground fill, frame-coloured text, 600.
    Primary,
}

/// One control labelled `label` (its accessible name too). The caller adds
/// `on_click`.
pub(crate) fn control(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: ControlKind, p: &Palette, cx: &App) -> gpui::Stateful<gpui::Div> {
    control_with(id, None, label, kind, p, cx)
}

/// [`control`] with a leading 12 px glyph (Back's arrow).
pub(crate) fn control_with(id: impl Into<ElementId>, glyph: Option<IconName>, label: impl Into<SharedString>, kind: ControlKind, p: &Palette, cx: &App) -> gpui::Stateful<gpui::Div> {
    let label: SharedString = label.into();
    record_ax_label(label.as_ref());
    let base = h_flex()
        .id(id.into())
        .flex_none()
        .h(px(CONTROL_H))
        .px(px(CONTROL_PAD_X))
        .gap(px(6.0))
        .items_center()
        .justify_center()
        .rounded(px(CONTROL_RADIUS))
        .ui(TextRole::Body, cx)
        .whitespace_nowrap()
        .cursor_pointer()
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .children(glyph.map(|g| icon(g).size(px(12.0))));
    match kind {
        ControlKind::Text => base.paint_states(StatePaint::new().ink(p.fg_muted, p.ink), p).child(label),
        ControlKind::Secondary => {
            let lit = crate::util::raised_lit(p, p.surface_2);
            base.border_1().border_color(p.line).paint_states(StatePaint::new().on(lit).ink(p.ink, p.ink), p).child(label)
        }
        ControlKind::Primary => base
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .paint_states(StatePaint::new().on(p.ink).ink(p.bg, p.bg), p)
            .child(label),
    }
}

/// `↩ allow · esc deny`: a footer's key hints in faint mono, in the names the
/// field's own footer uses. The Return and Escape symbols came from a
/// fallback face and read as decoration.
pub(crate) fn key_hints(text: impl Into<SharedString>, p: &Palette, cx: &App) -> gpui::Div {
    div().flex_none().mono(TextRole::Micro, cx).text_color(p.ink_4).whitespace_nowrap().child(text.into())
}
