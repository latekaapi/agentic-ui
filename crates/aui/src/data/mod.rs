//! Shared data-display primitives every card is built from (`base.css`):
//! buttons, links, chips, pills, tags, status dots, kbd, avatars, status glyphs and
//! the context-window meter. Each helper is named for its purpose; none is
//! reused across unrelated components.
//!
//! The flat primitives of live here too, by kind: the static
//! containers ([`card`], [`section`], [`settings_row`], [`banner`]), the
//! input frame ([`field`] / [`field_frame`]) and the form controls
//! ([`switch`], [`checkbox`], [`segmented`], [`tabs`]). The pointable list
//! and float primitives ([`list_row`](crate::interact::list_row),
//! [`menu_panel`](crate::interact::menu_panel)) live in
//! [`crate::interact`] beside the one hover model.
//!
//! The parts are stateless [`gpui::RenderOnce`] elements that read the
//! active palette. Animated parts use [`aui_motion`].

mod avatar;
mod button;
mod card;
mod chip;
mod context_meter;
mod controls;
mod dot;
mod field;
mod glyph;
mod kbd;
mod link;
mod pill;
mod secret_field;
mod tag;
mod tooltip;

pub(crate) use avatar::avatar;
pub use button::{arm_ax_probe, button, icon_button, record_ax_label, take_ax_labels, Button, ButtonSize};
pub(crate) use button::{icon_content_button, ButtonVariant};
pub(crate) use chip::{chip, Chip};
pub use context_meter::{context_meter, ContextMeter, ContextMeterState, ContextPressure};
pub(crate) use controls::checkbox_mark;
pub(crate) use dot::status_dot;
pub use card::{
    banner, card, section, settings_row, Banner, Card, Section, SettingsRow, CARD_PAD_X, CARD_PAD_Y,
    SETTINGS_ROW_GAP, SETTINGS_ROW_PAD_Y,
};
pub use controls::{
    checkbox, segmented, switch, tabs, Checkbox, CheckboxIntent, CheckboxState, Segmented, Switch, SwitchIntent, Tabs,
};
pub use field::{field, field_frame};
pub use glyph::{spinner, Glyph, Spinner};
pub(crate) use glyph::{glyph_err, glyph_ok};
pub use kbd::{kbd, Kbd};
pub use link::{link, LinkStyle};
pub use pill::{preview_tag, Pill};
pub(crate) use pill::{pill, PillVariant};
pub use secret_field::{secret_field, SecretField};
pub use tag::Tag;
pub(crate) use tag::tag;
pub use tooltip::tip;
pub(crate) use tooltip::{tip_within, TIP_DELAY};
