//! App shell: the three-column layout with continuous dividers, the drag
//! region, the column resize handles and the native traffic lights' seat
//! (cards 10–11, spec §1.1–1.2).

mod app_shell;
mod drag_region;
mod header;
mod resize_handle;

pub use app_shell::{
    app_shell, clamp_right_width, clamp_sidebar_width, place_native_lights, right_fill_width, AppShell, OverlayBoundsHandler, CHROME_LEAD, CHROME_SWITCH_INSET,
    COLUMN_EASE, PEEK_STRIP, RIGHT_MAX_WIDTH, RIGHT_MIN_WIDTH, RIGHT_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH,
};
pub use drag_region::{drag_region, DragRegion};
pub use header::{traffic_light_position, NATIVE_LIGHTS_WIDTH, NATIVE_LIGHTS_X, NATIVE_LIGHT_DIAM, NATIVE_LIGHT_STRIDE};
pub use resize_handle::{drag_capture_overlay, resize_handle, DragCaptureOverlay, ResizeHandle, RESIZE_HANDLE_W};
