//! Status glyphs: `.glyph.ok` / `.glyph.err` (14 px circle on a soft ground
//! with a 9 px stroke-3 check or x) and `.spinner` (14 px, 1.5 px ring in
//! line-strong with the top quarter in accent, one turn every 0.9 s).

use std::time::Duration;

use aui_icons::{icon, IconName};
use aui_motion::synced;
use aui_tokens::ActiveAui;
use gpui::{div, prelude::*, px, radians, App, ElementId, Hsla, IntoElement, Pixels, Window};

/// `.glyph{width:14px;height:14px}` and `.spinner` likewise.
pub(crate) const GLYPH_SIZE: f32 = 14.0;
/// The check / x inside a glyph: `width:9px;height:9px`.
const MARK_SIZE: f32 = 9.0;
/// `@keyframes spin … .9s linear infinite`.
pub(crate) const SPIN_PERIOD: Duration = Duration::from_millis(900);
/// FF's loading spinner turn (button.tsx: `spinner-move 2s linear infinite`).
pub(crate) const FF_SPIN_PERIOD: Duration = Duration::from_secs(2);

/// Which status a glyph shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlyphKind {
    /// success-soft ground, success check.
    Ok,
    /// danger-soft ground, danger x.
    Err,
}

/// A status glyph. Build with `glyph_ok` / `glyph_err`.
#[derive(IntoElement)]
pub struct Glyph {
    kind: GlyphKind,
    size: Pixels,
}

/// The success glyph.
pub(crate) fn glyph_ok() -> Glyph {
    Glyph { kind: GlyphKind::Ok, size: px(GLYPH_SIZE) }
}

/// The error glyph.
pub(crate) fn glyph_err() -> Glyph {
    Glyph { kind: GlyphKind::Err, size: px(GLYPH_SIZE) }
}

impl Glyph {
    /// Overrides the diameter; the mark scales with it.
    #[expect(dead_code)]
    pub(crate) fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for Glyph {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let (ground, ink, name) = match self.kind {
            GlyphKind::Ok => (p.success_soft, p.success, IconName::CheckBold),
            GlyphKind::Err => (p.danger_soft, p.danger, IconName::XBold),
        };
        let mark = self.size * (MARK_SIZE / GLYPH_SIZE);
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(self.size)
            .rounded_full()
            .bg(ground)
            .child(icon(name).size(mark).color(ink))
    }
}

/// The spinner. Build with [`spinner`].
#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: Pixels,
    /// (track, arc) in place of line-strong / accent.
    colors: Option<(Hsla, Hsla)>,
    period: Duration,
}

/// A spinning ring; `id` keys its rotation.
pub fn spinner(id: impl Into<ElementId>) -> Spinner {
    Spinner { id: id.into(), size: px(GLYPH_SIZE), colors: None, period: SPIN_PERIOD }
}

impl Spinner {
    /// Overrides the diameter (rows use 10 and 11).
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }

    /// Explicit track and arc colours (the page's pill stays dark in light).
    pub(crate) fn colors(mut self, track: Hsla, arc: Hsla) -> Self {
        self.colors = Some((track, arc));
        self
    }

    /// The pane's 12 px spinner: a 1.5 px ring at 35 % muted
    /// with a muted arc.
    pub fn muted(mut self, cx: &App) -> Self {
        let p = cx.aui().colors;
        self.colors = Some((p.fg_muted.alpha(0.35), p.fg_muted));
        self
    }

    /// FF's loading spinner (button.tsx): the arc in the foreground on a
    /// border-12 % track, one turn every 2 s. Adaptation: FF also breathes
    /// the arc's length (`spinner-dash 4s`); ours keeps a fixed quarter.
    pub(crate) fn fluid(mut self, cx: &App) -> Self {
        let p = cx.aui().colors;
        self.colors = Some((p.line, p.fg));
        self.period = FF_SPIN_PERIOD;
        self
    }
}

/// Where a spinner's arc stands. One clock for every spinner: a list that
/// rebuilds its rows (a new parent, a new key) never snaps an arc back to
/// the top.
#[track_caller]
fn spin_phase(period: std::time::Duration, window: &mut Window, cx: &mut App) -> f32 {
    let phase = synced(period, 0.0, window, cx);
    #[cfg(test)]
    tests::DRAWN.with(|drawn| drawn.set(phase));
    phase
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let (track, arc) = self.colors.unwrap_or((p.line_strong, p.accent));
        let phase = spin_phase(self.period, window, cx);
        let angle = radians(phase * std::f32::consts::TAU);
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .size(self.size)
            .child(div().absolute().inset_0().child(icon(IconName::SpinnerRing).size(self.size).color(track)))
            .child(div().absolute().inset_0().child(icon(IconName::SpinnerArc).size(self.size).color(arc).rotate(angle)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::{cell::Cell, time::Duration};

    std::thread_local! {
        /// Where the last spinner drawn on this thread stood.
        pub(super) static DRAWN: Cell<f32> = const { Cell::new(-1.0) };
    }

    struct Moved(usize);

    impl gpui::Render for Moved {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().id(("group", self.0)).child(spinner("spinner"))
        }
    }

    #[gpui::test]
    fn a_spinner_keeps_its_phase_when_the_sidebar_rebuilds(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        DRAWN.set(-1.0);
        let (host, cx) = cx.add_window_view(|_, _| Moved(0));
        cx.run_until_parked();
        let start = DRAWN.get();
        assert!(start >= 0.0, "the spinner stands on the shared clock");
        for group in 1..4 {
            cx.executor().advance_clock(Duration::from_millis(200));
            host.update(cx, |host, cx| {
                host.0 = group;
                cx.notify();
            });
            cx.run_until_parked();
            let turned = (DRAWN.get() - start).rem_euclid(1.0);
            let due = (0.2 / SPIN_PERIOD.as_secs_f32() * group as f32).fract();
            assert!((turned - due).abs() < 0.01, "after {group} moves the arc stood at {turned}");
        }
    }
}
