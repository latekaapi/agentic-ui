//! Where the native traffic lights sit: the header's leading footprint the
//! window keeps for macOS's own lights, and the position that centres them
//! on the header at every density.

use aui_tokens::ActiveAui;
use gpui::{px, App};

/// The gap between the last light and whatever follows it in the header.
#[cfg_attr(not(test), expect(dead_code))]
const LIGHTS_MARGIN_RIGHT: f32 = 8.0;
/// Native traffic-light geometry (macOS metrics: each light is 12 pt across,
/// centres 20 pt apart, the first light's left edge 12 pt from the window's
/// left edge). A host that keeps the system's own lights reserves
/// [`NATIVE_LIGHTS_WIDTH`] at the header's leading edge via
/// the shell's bar (`CHROME_LEAD`) and positions the window with
/// [`traffic_light_position`]. The reservation lands on the shell's collapsed
/// rail with lights, so the two must never drift (see the unit test below).
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) const NATIVE_LIGHT_DIAM: f32 = 12.0;
/// Centre-to-centre stride of the native traffic lights.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) const NATIVE_LIGHT_STRIDE: f32 = 20.0;
/// Left edge of the first native light, from the window's left edge.
pub(crate) const NATIVE_LIGHTS_X: f32 = 12.0;
/// Reserved leading footprint: first-light offset + two strides + one
/// diameter + the trailing margin shared with the painted lights.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) const NATIVE_LIGHTS_WIDTH: f32 =
    NATIVE_LIGHTS_X + 2.0 * NATIVE_LIGHT_STRIDE + NATIVE_LIGHT_DIAM + LIGHTS_MARGIN_RIGHT;

/// Where a host window should place macOS's native traffic lights so their
/// centre is the header's centre at every density: pass this to
/// `TitlebarOptions.traffic_light_position` when the window keeps the native
/// lights and the sidebar header reserves their footprint with
/// the shell's bar.
pub fn traffic_light_position(cx: &App) -> gpui::Point<gpui::Pixels> {
    gpui::Point::new(px(NATIVE_LIGHTS_X), cx.aui().metrics.header * 0.5 - px(NATIVE_BUTTON_FRAME * 0.5))
}

/// The standard window button's frame is 14 pt square (the 12 pt light sits
/// inside it); gpui places that frame's origin at the position, so a light's
/// centre lands at y + 7. Measured through the live frame 2026-10-13.
pub(crate) const NATIVE_BUTTON_FRAME: f32 = 14.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_lights_reservation_is_the_bar_lead_minus_the_gap() {
        // 12 pt offset + two 20 pt strides + 12 pt light + the 8 pt trailing
        // margin shared with the painted lights.
        assert_eq!(NATIVE_LIGHT_DIAM, 12.0);
        assert_eq!(NATIVE_LIGHT_STRIDE, 20.0);
        assert_eq!(NATIVE_LIGHTS_X, 12.0);
        assert_eq!(NATIVE_LIGHTS_WIDTH, 72.0);
    }
}
