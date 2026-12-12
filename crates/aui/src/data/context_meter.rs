//! `.ctx`: the context-window meter that sits in the composer's quiet row —
//! the usage ring alone, and a hover breakdown that carries the number (the
//! percentage, or the token count with no window) and a **Compact** action
//! ("the token count moves into the usage ring's popover").
//!
//! MSP reports context as `(windowTokens, usedTokens, pressure)` and omits
//! `windowTokens` entirely when the basis has no limit, so the meter has to
//! render "used, no denominator" as a first-class state rather than inventing a
//! window. Pressure — not the fraction — picks the colour, because the server
//! owns the thresholds ("hard threshold first, both inclusive `>=`") and a
//! client that re-derived them would disagree with the composer that the same
//! server has already blocked.
//!
//! Stateless like every other component here: the state comes in, the
//! **Compact** intent goes out.

use aui_motion::{presence, EnterExit, PresenceStyle};
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette, TextRole};
use gpui::{canvas, div, prelude::*, px, App, ElementId, IntoElement, PathBuilder, Pixels, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{button, ButtonSize};
use crate::interact::paint::{PaintStates, StatePaint};
use crate::overlay::popover_layer;
use crate::util::interaction_flags;

/// `.ctx i{width:14px;height:14px}` — the ring's box.
const RING: f32 = 14.0;
/// `stroke-width:2px` on a 14 px ring.
const RING_STROKE: f32 = 2.0;
/// How many straight segments approximate the arc. gpui has no arc primitive
/// in the stroke tessellator's path that reads well at this size, so the ring
/// is a sampled polyline; 48 segments is under a third of a pixel of chord
/// error at 14 px.
const RING_SEGMENTS: usize = 48;
/// `.ctx{gap:6px}`: the ring to the inline Compact while blocked.
const GAP: f32 = 6.0;
/// The ring's hover pill: the quiet row's 8 px sides.
const PILL_PAD_X: f32 = 8.0;

/// `.ctx .pop{width:240px;padding:10px}`, its bottom 4 above the ring's pill.
const POP_GAP: f32 = 4.0;
const POP_W: f32 = 240.0;
const POP_PAD: f32 = 10.0;
/// `@keyframes in{from{opacity:0;transform:translateY(4px)}}`.
const POP_RISE: f32 = 4.0;
/// `.ctx .pop .r{height:20px}` — one name/value row of the breakdown.
const POP_ROW_H: f32 = scale::ROW_POP;
/// `.ctx .pop .hd{padding-bottom:6px}`.
const POP_HEAD_GAP: f32 = 6.0;

/// How much context pressure the server reports.
///
/// Exactly MSP's `ContextPressureLevel` (`msp.d.ts:265`). The thresholds are
/// the server's; a client renders what it is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContextPressure {
    /// Room to spare.
    #[default]
    Normal,
    /// Close to the limit; the ring and the number go warning-coloured.
    Warning,
    /// Over the limit: the composer refuses to send and the meter offers
    /// compaction inline rather than only on hover.
    Blocked,
}

/// Everything the meter draws.
///
/// `window_tokens` is `None` when the basis has no limit — the meter then shows
/// an empty ring and `N tokens` instead of a percentage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContextMeterState {
    /// `usedTokens` from `session/contextUsage`.
    pub used_tokens: u64,
    /// `windowTokens`, absent when the basis has no limit.
    pub window_tokens: Option<u64>,
    /// The server's pressure level.
    pub pressure: ContextPressure,
    /// Session cumulative prompt tokens, for the breakdown.
    pub prompt_tokens: u64,
    /// Session cumulative output tokens, for the breakdown.
    pub output_tokens: u64,
    /// Session cumulative total tokens, for the breakdown.
    pub total_tokens: u64,
}

impl ContextMeterState {
    /// Occupancy in `0..=1`, or `None` when there is no denominator.
    pub(crate) fn fraction(&self) -> Option<f32> {
        match self.window_tokens {
            Some(window) if window > 0 => Some((self.used_tokens as f32 / window as f32).clamp(0.0, 1.0)),
            _ => None,
        }
    }

    /// The label beside the ring: `62%`, or `19.3k tokens` with no window.
    pub fn label(&self) -> String {
        match self.fraction() {
            Some(fraction) => format!("{}%", (fraction * 100.0).round()),
            None => format!("{} tokens", thousands(self.used_tokens)),
        }
    }
}

type CompactHandler = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// The context meter. Build with [`context_meter`].
#[derive(IntoElement)]
pub struct ContextMeter {
    id: ElementId,
    state: ContextMeterState,
    open: Option<bool>,
    on_compact: Option<CompactHandler>,
    on_click: Option<CompactHandler>,
}

/// The meter for `state`; hover reveals the breakdown.
pub fn context_meter(id: impl Into<ElementId>, state: ContextMeterState) -> ContextMeter {
    ContextMeter { id: id.into(), state, open: None, on_compact: None, on_click: None }
}

impl ContextMeter {
    /// Forces the breakdown open (or shut) instead of following the pointer —
    /// what a static capture and the keyboard both need.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// A click on the ring (A-027): the host opens (or closes) the
    /// breakdown, usually by pinning it with [`open`](Self::open). Without
    /// it only the pointer's hover opens it.
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(std::rc::Rc::new(f));
        self
    }

    /// The **Compact** action, in the breakdown and — when the pressure is
    /// [`ContextPressure::Blocked`] — inline beside the number.
    pub fn on_compact(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_compact = Some(std::rc::Rc::new(f));
        self
    }
}

impl RenderOnce for ContextMeter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let ink = pressure_color(&p, self.state.pressure);
        let (state, flags) = interaction_flags(id.clone(), window, cx);
        let open = self.open.unwrap_or(flags.hovered);
        let blocked = self.state.pressure == ContextPressure::Blocked;

        // The ring alone in the row, on the quiet row's hover pill; the
        // number is the popover's (and the ring's accessible value).
        let control = cx.aui().metrics.control_md;
        let mut row = h_flex()
            .id(id.clone())
            .relative()
            .flex_none()
            .h(control)
            .px(px(PILL_PAD_X))
            .gap(px(GAP))
            .rounded(px(scale::R_8))
            .paint_states(StatePaint::new().pressable(false), &p)
            .role(gpui::Role::Meter)
            .aria_label(SharedString::from(format!("Context used: {}", self.state.label())))
            .child(match self.on_click.clone() {
                // Only the ring takes the click: the inline Compact and the
                // breakdown sit in the same row and keep their own.
                Some(handler) => div()
                    .id((id.clone(), "ring"))
                    .debug_selector(|| "context-meter-ring".to_owned())
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .aria_label(SharedString::from("Show what fills the context"))
                    .on_click(move |_, w, cx| handler(w, cx))
                    .child(ring(self.state.fraction(), p.surface_6, ink))
                    .into_any_element(),
                None => ring(self.state.fraction(), p.surface_6, ink).into_any_element(),
            });

        // The pointer opens the breakdown; the caller can pin it open instead.
        if self.open.is_none() {
            let hovered = state.clone();
            row = row.on_hover(move |now, _, cx| {
                hovered.update(cx, |s, cx| {
                    if s.hovered != *now {
                        s.hovered = *now;
                        cx.notify();
                    }
                });
            });
        }

        if blocked {
            if let Some(handler) = self.on_compact.clone() {
                row = row.child(
                    button((id.clone(), "compact-inline"), "Compact")
                        .size(ButtonSize::Xs)
                        .on_click(move |_, w, cx| handler(w, cx)),
                );
            }
        }

        if open {
            row = row.child(breakdown(&id, &p, &self.state, self.on_compact.clone(), self.open.is_some(), window, cx));
        }
        row
    }
}

/// The colour the ring and the number take at each pressure level. Status
/// colour carries meaning here and nowhere else on the meter.
fn pressure_color(p: &Palette, pressure: ContextPressure) -> gpui::Hsla {
    match pressure {
        ContextPressure::Normal => p.fg_muted,
        ContextPressure::Warning => p.warning,
        ContextPressure::Blocked => p.danger,
    }
}

/// The ring: a full-circle track and, when there is a denominator, the used arc
/// drawn clockwise from twelve o'clock.
fn ring(fraction: Option<f32>, track: gpui::Hsla, ink: gpui::Hsla) -> impl IntoElement {
    div().flex_none().size(px(RING)).child(canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let centre = bounds.center();
            let radius = (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) - RING_STROKE) / 2.0;
            paint_arc(window, centre, radius, 1.0, track);
            if let Some(fraction) = fraction.filter(|f| *f > 0.0) {
                paint_arc(window, centre, radius, fraction, ink);
            }
        },
    )
    .size_full())
}

/// One stroked arc from twelve o'clock, clockwise, covering `fraction` of the
/// circle.
fn paint_arc(window: &mut Window, centre: gpui::Point<Pixels>, radius: f32, fraction: f32, color: gpui::Hsla) {
    if radius <= 0.0 {
        return;
    }
    let steps = ((RING_SEGMENTS as f32 * fraction).ceil() as usize).max(2);
    let sweep = std::f32::consts::TAU * fraction;
    let mut path = PathBuilder::stroke(px(RING_STROKE));
    for step in 0..=steps {
        let angle = -std::f32::consts::FRAC_PI_2 + sweep * (step as f32 / steps as f32);
        let point = gpui::point(px(f32::from(centre.x) + radius * angle.cos()), px(f32::from(centre.y) + radius * angle.sin()));
        if step == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The hover card: what the window is made of, and the one action that changes
/// it.
fn breakdown(
    id: &ElementId,
    p: &Palette,
    state: &ContextMeterState,
    on_compact: Option<CompactHandler>,
    at_rest: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let timing = if at_rest { EnterExit { enter: std::time::Duration::ZERO, ..EnterExit::DEFAULT } } else { EnterExit::DEFAULT };
    let sample = presence((id.clone(), "pop"), true, timing, window, cx);
    let style = PresenceStyle::fade_rise(sample, POP_RISE);
    let mut pop = v_flex()
        .absolute()
        // The card is anchored to the meter's top edge, so the enter's 4 px
        // rise is a smaller `bottom`, never a `top` as well: setting both would
        // stretch the box between them instead of moving it.
        .bottom(cx.aui().metrics.control_md + px(POP_GAP) - style.offset_y)
        .right(px(0.0))
        .w(px(POP_W))
        .p(px(POP_PAD))
        .rounded(px(scale::R_LG))
        .bg(p.overlay)
        .border_1()
        .border_color(p.line_strong)
        .shadow(p.floating_shadow())
        .opacity(style.opacity)
        .child(
            h_flex()
                .w_full()
                .pb(px(POP_HEAD_GAP))
                .text_role(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child(div().flex_1().child(SharedString::from("Context window")))
                .child(div().flex_none().text_color(pressure_color(p, state.pressure)).child(state.label())),
        );

    let window_label = match state.window_tokens {
        Some(window) => thousands(window),
        None => "no limit".to_owned(),
    };
    for (name, value) in [
        ("Used", thousands(state.used_tokens)),
        ("Window", window_label),
        ("Prompt (session)", thousands(state.prompt_tokens)),
        ("Output (session)", thousands(state.output_tokens)),
        ("Total (session)", thousands(state.total_tokens)),
    ] {
        pop = pop.child(
            h_flex()
                .w_full()
                .h(px(POP_ROW_H))
                .ui(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child(div().flex_1().child(name))
                .child(div().flex_none().mono(TextRole::Caption, cx).text_color(p.fg_muted).child(value)),
        );
    }
    if let Some(handler) = on_compact {
        pop = pop.child(
            div().pt(px(POP_HEAD_GAP)).child(
                button((id.clone(), "compact"), "Compact now")
                    .size(ButtonSize::Xs)
                    .on_click(move |_, w, cx| handler(w, cx)),
            ),
        );
    }
    popover_layer(pop)
}

/// `19,328` — the breakdown counts tokens exactly; the ring is the rounded view.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, TestAppContext};

    struct Host(std::rc::Rc<std::cell::Cell<usize>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            let state = ContextMeterState { used_tokens: 500, window_tokens: Some(1000), ..Default::default() };
            div().p(px(40.0)).child(context_meter("meter", state).on_click(move |_, _| clicks.set(clicks.get() + 1)))
        }
    }

    /// A-027 (9 Dec audit): a click on the ring reaches the host, which
    /// opens the breakdown — hover was the only way in.
    #[gpui::test]
    fn a_click_on_the_ring_reaches_the_host(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        let (_host, cx) = cx.add_window_view(|_, _| Host(clicks.clone()));
        cx.run_until_parked();
        let ring = cx.debug_bounds("context-meter-ring").expect("the ring is drawn as a control");
        cx.simulate_click(ring.center(), gpui::Modifiers::none());
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn a_window_of_zero_is_no_denominator() {
        let state = ContextMeterState { used_tokens: 10, window_tokens: Some(0), ..Default::default() };
        assert_eq!(state.fraction(), None);
        assert_eq!(state.label(), "10 tokens");
    }

    #[test]
    fn a_percentage_needs_a_window() {
        let state = ContextMeterState { used_tokens: 500, window_tokens: Some(1000), ..Default::default() };
        assert_eq!(state.label(), "50%");
    }

    #[test]
    fn used_can_exceed_the_window_without_the_ring_overrunning() {
        let state = ContextMeterState { used_tokens: 2000, window_tokens: Some(1000), ..Default::default() };
        assert_eq!(state.fraction(), Some(1.0));
    }

    #[test]
    fn counts_are_grouped() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_007_997), "1,007,997");
    }
}
