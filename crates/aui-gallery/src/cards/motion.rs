//! Card 04 · Motion. The three v2 motion tiers as live samples (enter then
//! exit), with the deprecated v1 springs beneath. Every tile is driven by the
//! real `aui-motion` primitive rather than a canned animation.

use std::time::Duration;

use aui_icons::{icon, IconName};
use aui_motion::{icon_morph, looping, spring_phase, Easing, IconMorph, Loop, SpringKind, Tier};
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette, TextRole};
use gpui::*;
use gpui_kit::base::{h_flex, v_flex};

/// Builds the card content.
pub fn build(window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    v_flex()
        .w_full()
        .child(
            h_flex()
                .w_full()
                .items_stretch()
                .gap(px(14.0))
                .child(tier_tile(&p, Tier::Fast, tier_stage(&p, Tier::Fast, "m-tier-fast", window, cx), cx))
                .child(tier_tile(&p, Tier::Moderate, tier_stage(&p, Tier::Moderate, "m-tier-moderate", window, cx), cx))
                .child(tier_tile(&p, Tier::Slow, tier_stage(&p, Tier::Slow, "m-tier-slow", window, cx), cx)),
        )
        .child(
            div()
                .mt(px(14.0))
                .mb(px(8.0))
                .text_role(TextRole::Caption, cx)
                .medium()
                .text_color(p.fg_muted)
                .child("Deprecated v1 springs — use the tiers above"),
        )
        .child(
            h_flex()
                .w_full()
                .items_stretch()
                .gap(px(14.0))
                .child(tile(&p, "spring · press", SpringKind::Press.describe(), press_stage(&p, window, cx), cx))
                .child(tile(&p, "spring · swap", SpringKind::Swap.describe(), swap_stage(&p, window, cx), cx))
                .child(tile(&p, "spring · layout", SpringKind::Layout.describe(), layout_stage(&p, window, cx), cx))
                .child(tile(&p, "spring · gentle", SpringKind::Gentle.describe(), gentle_stage(&p, window, cx), cx)),
        )
        .child(
            h_flex()
                .w_full()
                .items_stretch()
                .mt(px(14.0))
                .gap(px(14.0))
                .child(tile(&p, "ease-out", "enter 220 ms · cubic(.16,1,.3,1)".into(), ease_out_stage(&p, window, cx), cx))
                .child(tile(&p, "fade-rise", "base 180 ms · +4 px".into(), fade_rise_stage(&p, window, cx), cx))
                .child(tile(&p, "icon morph", "send ↔ stop".into(), morph_stage(&p, window, cx), cx))
                .child(tile(&p, "check draw · shake", "success 320 ms · error 500 ms".into(), check_shake_stage(&p, window, cx), cx)),
        )
        .child(durations_row(&p, cx))
        .child(
            div()
                .mt(px(12.0))
                .max_w(px(632.0))
                .text_role(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child("Rules: animate transform and opacity, never layout when a fade will do; every animation has a readable resting state; motion explains change and is never ambient."),
        )
        .into_any_element()
}

/// A tier tile: the tier name, its enter/exit/spring numbers, and the stage.
fn tier_tile(p: &Palette, tier: Tier, stage: AnyElement, cx: &App) -> impl IntoElement {
    let cfg = tier.spring();
    tile(
        p,
        match tier {
            Tier::Fast => "tier · fast",
            Tier::Moderate => "tier · moderate",
            Tier::Slow => "tier · slow",
        },
        format!(
            "enter {} · exit {} · {} / {} / {}",
            tier.enter().as_millis(),
            tier.exit().as_millis(),
            cfg.stiffness,
            cfg.damping,
            cfg.mass
        ),
        stage,
        cx,
    )
}

/// A tier stage: the ball travels out over the tier's enter duration, holds,
/// then returns over the tier's exit duration.
fn tier_stage(p: &Palette, tier: Tier, id: &'static str, window: &mut Window, cx: &mut App) -> AnyElement {
    let enter = tier.enter().as_millis() as f32;
    let exit = tier.exit().as_millis() as f32;
    let hold = 500.0;
    let total = enter + hold + exit + hold;
    let t = looping((id, "clock"), Loop::linear(Duration::from_millis(total as u64)), window, cx);
    let elapsed = t * total;
    let progress = if elapsed < enter {
        Easing::OUT.sample(elapsed / enter)
    } else if elapsed < enter + hold {
        1.0
    } else if elapsed < enter + hold + exit {
        1.0 - Easing::STD.sample((elapsed - enter - hold) / exit)
    } else {
        0.0
    };
    h_flex()
        .gap(px(10.0))
        .child(ball(p, px(18.0)).relative().left(px(120.0 * progress)))
        .child(caption(p, "enter, then exit", cx))
        .into_any_element()
}

/// `.m`: surface-1, 1 px line, radius 8, padding 12, min-height 120.
fn tile(p: &Palette, title: &'static str, meta: String, stage: AnyElement, cx: &App) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(120.0))
        .rounded(px(scale::R_MD))
        .border_1()
        .border_color(p.line)
        .bg(p.surface_1)
        .p(px(12.0))
        .child(
            div()
                .mb(px(2.0))
                .text_role(TextRole::Title, cx)
                .role_size(TextRole::Caption, cx)
                .line_height(relative(1.2))
                .text_color(p.ink)
                .child(title),
        )
        .child(
            div()
                .mb(px(10.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.3))
                .text_color(p.fg_muted)
                .child(meta),
        )
        .child(h_flex().h(px(56.0)).items_center().gap(px(10.0)).child(stage))
}

fn caption(p: &Palette, text: &'static str, cx: &App) -> impl IntoElement {
    div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(text)
}

fn ball(p: &Palette, size: Pixels) -> Div {
    div().flex_none().size(size).rounded_full().bg(p.accent)
}

/// Toggles a boolean every `half_period`, which is how the CSS
/// `infinite alternate` samples are reproduced with a real spring.
fn alternating(id: &'static str, half_period: Duration, window: &mut Window, cx: &mut App) -> bool {
    looping((id, "clock"), Loop::linear(half_period * 2), window, cx) >= 0.5
}

// spring · press: scale 1 → .8
fn press_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let on = alternating("m-press", Duration::from_millis(1600), window, cx);
    let t = spring_phase("m-press", on, SpringKind::Press, window, cx);
    let size = px(18.0 * (1.0 - 0.2 * t));
    h_flex()
        .gap(px(10.0))
        .child(div().flex_none().size(px(18.0)).flex().items_center().justify_center().child(ball(p, size)))
        .child(caption(p, "buttons, chips, rows", cx))
        .into_any_element()
}

// spring · swap: translateY 6 → −6, opacity .2 → 1
fn swap_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let on = alternating("m-swap", Duration::from_millis(1400), window, cx);
    let t = spring_phase("m-swap", on, SpringKind::Swap, window, cx);
    h_flex()
        .gap(px(10.0))
        .child(ball(p, px(18.0)).relative().top(px(6.0 - 12.0 * t)).opacity(0.2 + 0.8 * t.clamp(0.0, 1.0)))
        .child(caption(p, "icon morph, chevrons, tab indicator", cx))
        .into_any_element()
}

// spring · layout: width 40 → 160
fn layout_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let on = alternating("m-layout", Duration::from_millis(1800), window, cx);
    let t = spring_phase("m-layout", on, SpringKind::Layout, window, cx);
    div()
        .h(px(18.0))
        .w(px(40.0 + 120.0 * t))
        .rounded(px(scale::R_SM))
        .bg(p.accent_soft)
        .border_1()
        .border_color(p.accent)
        .into_any_element()
}

// spring · gentle: translateX 0 → 120
fn gentle_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let on = alternating("m-gentle", Duration::from_millis(2000), window, cx);
    let t = spring_phase("m-gentle", on, SpringKind::Gentle, window, cx);
    ball(p, px(18.0)).relative().left(px(120.0 * t)).into_any_element()
}

// ease-out: translateX 0 → 120 over 900 ms, alternating
fn ease_out_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let t = looping("m-ease-out", Loop::eased(Duration::from_millis(900), Easing::OUT).alternate(), window, cx);
    ball(p, px(18.0)).relative().left(px(120.0 * t)).into_any_element()
}

// fade-rise: opacity 0 → 1, translateY 4 → 0 over 1.2 s (std), alternating
fn fade_rise_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let t = looping("m-fade", Loop::eased(Duration::from_millis(1200), Easing::STD).alternate().resting(1.0), window, cx);
    h_flex()
        .gap(px(10.0))
        .child(ball(p, px(18.0)).relative().top(px(4.0 * (1.0 - t))).opacity(t))
        .child(caption(p, "streamed chunks, list rows", cx))
        .into_any_element()
}

// icon morph: 28 px accent square, arrow-up ↔ stop on the swap spring, 2.4 s cycle
fn morph_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let phase = looping("m-morph-clock", Loop::linear(Duration::from_millis(2400)), window, cx);
    let show_stop = (0.45..0.95).contains(&phase);
    let sample = icon_morph("m-morph", show_stop, window, cx);
    let glyph = |name: IconName| icon(name).size(px(14.0)).color(gpui::white());
    h_flex()
        .gap(px(10.0))
        .child(
            div()
                .flex_none()
                .size(px(28.0))
                .rounded(px(scale::R_SM))
                .bg(p.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(IconMorph::new(sample, px(14.0), glyph(IconName::ArrowUp), glyph(IconName::Stop))),
        )
        .child(caption(p, "opacity + 3 px + scale .8", cx))
        .into_any_element()
}

// check draw (2 s cycle: draw over the first 30 %, hold, undraw) · shake (500 ms, every 1.1 s)
fn check_shake_stage(p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let phase = looping("m-check-clock", Loop::linear(Duration::from_millis(2000)).resting(0.5), window, cx);
    let progress = if phase < 0.3 {
        Easing::OUT.sample(phase / 0.3)
    } else if phase < 0.8 {
        1.0
    } else {
        1.0 - (phase - 0.8) / 0.2
    };
    let shake_phase = looping("m-shake-clock", Loop::linear(Duration::from_millis(1100)), window, cx);
    // `.shake`: 0/100 % 0, 20 % −4, 40 % +4, 60 % −3, 80 % +3, over the first 500 ms of each 1.1 s.
    let s = (shake_phase * 1100.0 / 500.0).min(1.0);
    let shake_x = if s >= 1.0 {
        0.0
    } else if s < 0.2 {
        -4.0 * (s / 0.2)
    } else if s < 0.4 {
        -4.0 + 8.0 * ((s - 0.2) / 0.2)
    } else if s < 0.6 {
        4.0 - 7.0 * ((s - 0.4) / 0.2)
    } else if s < 0.8 {
        -3.0 + 6.0 * ((s - 0.6) / 0.2)
    } else {
        3.0 - 3.0 * ((s - 0.8) / 0.2)
    };
    h_flex()
        .gap(px(10.0))
        .child(
            div()
                .flex_none()
                .size(px(22.0))
                .rounded_full()
                .bg(p.success_soft)
                .flex()
                .items_center()
                .justify_center()
                .child(CheckDraw::new(px(12.0), progress, icon(IconName::Check).size(px(12.0)).color(p.success))),
        )
        .child(
            div()
                .relative()
                .left(px(shake_x))
                .h(px(scale::H_SM))
                .px(px(9.0))
                .rounded(px(scale::R_SM))
                .border_1()
                .border_color(p.danger_soft)
                .flex()
                .items_center()
                .text_role(TextRole::Body, cx)
                .role_size(TextRole::Caption, cx)
                .line_height(relative(1.0))
                .medium()
                .text_color(p.danger)
                .child("Deny"),
        )
        .into_any_element()
}

/// `.durs`: mono 11 / 1.4 fg-muted with ink 500 numbers, gap 18, margin-top 14.
fn durations_row(p: &Palette, cx: &App) -> impl IntoElement {
    let items = [
        ("fast 120", "hover tints"),
        ("base 180", "toggles, tabs"),
        ("enter 220", "cards, menus"),
        ("exit 160", "dismiss"),
        ("slow 280", "panel width"),
        ("reduced motion", "all 0"),
    ];
    let mut row = h_flex()
        .mt(px(14.0))
        .gap(px(18.0))
        .font_family(scale::FONT_MONO)
        .role_size(TextRole::Micro, cx)
        .line_height(relative(1.4))
        .text_color(p.fg_muted);
    for (bold, rest) in items {
        // Items shrink and their trailing words wrap, as flex items do in the CSS.
        row = row.child(
            h_flex()
                .flex_1()
                .min_w(px(0.0))
                .flex_wrap()
                .gap(px(4.0))
                .child(div().whitespace_nowrap().font_weight(FontWeight::MEDIUM).text_color(p.ink).child(bold))
                .child(div().min_w(px(0.0)).child(rest)),
        );
    }
    row
}

/// Clips `glyph` (a `size` × `size` element) to `progress` of its width: the
/// check mark drawing itself. gpui cannot animate an SVG stroke offset, so
/// the glyph is revealed left to right, which reads the same at 12–14 px.
#[derive(IntoElement)]
struct CheckDraw {
    size: Pixels,
    progress: f32,
    glyph: AnyElement,
}

impl CheckDraw {
    fn new(size: Pixels, progress: f32, glyph: impl IntoElement) -> Self {
        Self { size, progress: progress.clamp(0.0, 1.0), glyph: glyph.into_any_element() }
    }
}

impl RenderOnce for CheckDraw {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .relative()
            .flex_none()
            .size(self.size)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h(self.size)
                    .w(self.size * self.progress)
                    .overflow_hidden()
                    .child(div().size(self.size).child(self.glyph)),
            )
    }
}
