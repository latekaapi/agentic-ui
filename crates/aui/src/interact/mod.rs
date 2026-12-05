//! Interaction primitives: the one hover / press / selected model
//! ([`paint`]), [`Interactive`] (the focus ring and tab stop), the one row
//! ([`Row`] / [`list_row`]), [`RowList`], [`Surface`], the one floating
//! panel ([`menu_panel`]) and the menu built on it ([`Dropdown`]).
//!
//! The kinds split between two modules: things you point at in a list or a
//! float live here (`list_row`, `menu_panel`, `tabs` rows' paint); static
//! containers and form controls live in [`crate::data`] (`card`,
//! `section`, `settings_row`, `field`, `banner`, `segmented`, `tabs`,
//! `switch`, `checkbox`).
//!
//! The rules every element here follows (docs/83 §1, §7, §9):
//!
//! - hover, selected and pressed are translucent overlays over whatever is
//!   beneath, painted by gpui's own refinements through [`StatePaint`] —
//!   never a keyed state, a tween or a gliding block;
//! - motion is for appearing, disappearing and collapsing, never hover;
//! - the focus-visible ring lives on controls only, never on rows;
//! - a surface states its step; only floating things cast a shadow.

pub mod dropdown;
pub mod interactive;
pub(crate) mod list;
pub mod paint;
pub mod row;
pub mod surface;

pub use dropdown::{
    dropdown, dropdown_separator, Dropdown, DropdownEntry, DropdownItem, DropdownSide, DropdownTrailing,
};
pub(crate) use dropdown::{dropdown_label, dropdown_present};
pub use interactive::{interactive, InteractState, Interactive};
pub(crate) use interactive::focus_ring;
pub use list::{row_list, ListItems, RowList};
pub use paint::{PaintHover, PaintStates, StatePaint};
pub(crate) use paint::HOVER_GROUP;
pub use row::{list_row, row, Row};
pub use surface::{dismiss_layer, menu_panel, nested_radius, surface, Surface};
pub(crate) use surface::PANEL_PAD;

// ── Flat list metrics (docs/83 §2.5), each a token ─────────────────────────
// The one-line row height is density-dependent: read `Metrics::control`.

/// The gap between rows in a list (`row-gap`: 2).
pub const ROW_GAP: f32 = scale::ROW_GAP;
/// A list's inset from its region's edge (`list-inset`: 8).
pub const LIST_INSET: f32 = scale::LIST_INSET;
/// A row's inner padding on x (`row-pad-x`: 10).
pub(crate) const ROW_PAD_X: f32 = scale::ROW_PAD_X;
/// The item radius (`shape-item`: 8): rows, buttons, inputs, tabs,
/// segmented.
pub const R_ITEM: f32 = scale::SHAPE_ITEM;
/// A menu row's height (docs/83 §7: 28, token `menu-row`).
pub const MENU_ROW_H: f32 = scale::MENU_ROW;
/// A menu row's radius (docs/83 §7: 6, token `r-6`).
pub(crate) const R_MENU_ROW: f32 = scale::R_6;
/// A menu separator's inset from the panel's sides (docs/83 §7: 8, token
/// `menu-sep-inset`).
pub(crate) const MENU_SEPARATOR_INSET: f32 = scale::MENU_SEP_INSET;

use aui_tokens::scale;
use gpui::px;

/// The corner shape of an interactive control or a surface.
///
/// Radii come from the shape pair (plus the full radius for pills); the
/// concentric rule — an inner radius is the outer radius minus the inset —
/// is [`nested_radius`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Shape {
    /// The item radius (`shape-item`, 6 px today; 8 in docs/83, task 2.3):
    /// rows, controls.
    #[default]
    Item,
    /// The container radius (`shape-container`, 10 px): cards, panels.
    Container,
    /// Fully round (`r-full`): pills, dots, avatars.
    Pill,
}

impl Shape {
    /// The radius in logical pixels, from the tokens.
    pub fn radius(self) -> f32 {
        match self {
            Shape::Item => scale::SHAPE_ITEM,
            Shape::Container => scale::SHAPE_CONTAINER,
            Shape::Pill => scale::R_FULL,
        }
    }

    /// Applies the radius to an element: the one sanctioned way to round a
    /// corner outside the primitives, so every radius is a shape.
    pub fn rounded<D: gpui::Styled>(self, el: D) -> D {
        el.rounded(px(self.radius()))
    }
}
