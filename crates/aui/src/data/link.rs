//! Text links with the resting and hover treatments used on cards and rows.

use aui_tokens::Palette;
use gpui::{prelude::*, App, ClickEvent, ElementId, SharedString, Window};
use gpui_kit::base::Link;

use super::record_ax_label;

/// The resting and hover paint of a text link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStyle {
    /// Full ink with a persistent underline.
    Underlined,
    /// Muted ink that brightens on hover, with a persistent underline.
    Muted,
    /// Inherited ink with an underline on hover.
    UnderlineOnHover,
}

/// Creates a link whose visible text also names it for assistive technology.
/// The callback decides where to navigate. The link stays out of tab traversal.
pub fn link(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    style: LinkStyle,
    palette: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Link {
    let text = text.into();
    record_ax_label(&text);
    let link = Link::new(id)
        .tab_stop(false)
        .cursor_pointer()
        .accessibility_label(text.clone())
        .on_activate(on_click)
        .child(text);
    let ink = palette.ink;
    match style {
        LinkStyle::Underlined => link.text_color(ink).underline(),
        LinkStyle::Muted => link.text_color(palette.fg_muted).underline().hover(move |style| style.text_color(ink)),
        LinkStyle::UnderlineOnHover => link.hover(|style| style.underline()),
    }
}
