//! F1: an open collapse paints its rows on the very first frame.
//!
//! Regression test for the harness finding behind [`aui_motion::collapse`]:
//! the old reveal registered no layout child before its first measure, so the
//! node's first frame was height 0 and the rows only appeared on a later
//! repaint (in a quiet window, that repaint never came). `add_window_view`
//! draws exactly once; reading `painted_quads` before any further
//! notify/simulate call inspects that first frame, so an open collapse must
//! already paint its rows' quads there.

use aui::tokens::{scale, ActiveAui};
use gpui::{div, prelude::*, px, IntoElement, TestAppContext};

/// Three solid rows, so each paints a quad.
const ROWS: usize = 3;

struct Host {
    open: bool,
}

impl gpui::Render for Host {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let p = cx.aui().colors;
        let rows = (0..ROWS).fold(div().flex().flex_col(), |col, _| col.child(div().h(px(scale::SP_6)).bg(p.surface_1)));
        let (reveal, _) = aui_motion::collapse("collapse-first-frame", self.open, rows.into_any_element(), window, cx);
        div().w_full().child(reveal)
    }
}

/// Draws the collapse in a fresh window and returns its first frame's quads.
fn first_frame_quads(cx: &mut TestAppContext, open: bool) -> Vec<gpui::Quad> {
    let (_host, cx) = cx.add_window_view(|_, _| Host { open });
    cx.update(|window, _| window.painted_quads())
}

#[gpui::test]
fn an_open_collapse_paints_its_rows_on_the_first_frame(cx: &mut TestAppContext) {
    cx.update(|cx| aui::init(aui::tokens::ThemeKind::Dark, cx));
    let open = first_frame_quads(cx, true);
    let closed = first_frame_quads(cx, false);
    assert!(
        open.len() >= 3,
        "an open collapse of three rows painted {} quads on its first frame, expected at least one per row",
        open.len()
    );
    assert!(
        open.len() > closed.len(),
        "first frame painted {} quads open vs {} closed: the rows were culled to height 0",
        open.len(),
        closed.len()
    );
}
