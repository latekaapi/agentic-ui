//! Card 01 · Colour. Both palettes side by side: swatches, agent states, a
//! diff pair and the 16 ANSI colours. Reproduces
//! `design/src/cards/foundations/01-color.html` at 960×720.

use aui_motion::pulse_ring;
use aui_tokens::{dark, light, scale, ActiveAui, AuiStyled, Palette, TextRole};
use gpui::*;
use gpui_kit::base::{h_flex, v_flex};

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    v_flex()
        .w_full()
        .child(
            h_flex()
                .w_full()
                .items_start()
                .gap(px(16.0))
                .child(theme_section("Dark · harness default", dark(), cx))
                .child(theme_section("Light · assistant default", light(), cx)),
        )
        .child(
            div()
                .mt(px(12.0))
                .max_w(px(632.0)) // 80ch at 12 px Geist
                .text_role(TextRole::Caption, cx)
                .text_color(cx.aui().colors.fg_muted)
                .child(
                    "The accent is ink on the ground (the one primary fill); accent-ring is the one blue, for focus, \
                     toggles, links and selection. Status colours carry meaning only: success, warning, danger, info. \
                     Agent states map onto them: running = accent, needs-you = warning, done = success, failed = danger. \
                     Neutrals are plain greys with no tint.",
                ),
        )
        .into_any_element()
}

fn theme_section(title: &'static str, p: Palette, cx: &App) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w(px(0.0))
        .rounded(px(scale::R_LG))
        .border_1()
        .border_color(p.line)
        .bg(p.bg)
        .text_color(p.ink)
        .p(px(16.0))
        .child(
            div()
                .mb(px(12.0))
                .text_role(TextRole::Caption, cx)
                .role_size(TextRole::Caption, cx)

                .text_color(p.fg_muted)
                .child(title),
        )
        .child(swatches(p, cx))
        .child(surface_ladder(p, cx))
        .child(overlay_grid(p, cx))
        .child(labels_row(p, cx))
        .child(states(p, title, cx))
        .child(diff_pair(p, cx))
        .child(ansi_grid(p))
}

fn swatches(p: Palette, cx: &App) -> impl IntoElement {
    let rows: [[(&str, Hsla, Hsla); 4]; 3] = [
        [
            ("bg", p.bg, p.fg_muted),
            ("surface-1", p.surface_1, p.fg_muted),
            ("surface-2", p.surface_2, p.fg_muted),
            ("surface-3", p.surface_3, p.fg_muted),
        ],
        [
            ("ink", p.ink, p.bg),
            ("fg-muted", p.fg_muted, gpui::white()),
            ("fg-muted", p.fg_muted, gpui::white()),
            ("line-strong", p.line_strong, p.fg_muted),
        ],
        [
            ("accent", p.accent, gpui::white()),
            ("success", p.success, gpui::white()),
            ("warning", p.warning, gpui::white()),
            ("danger", p.danger, gpui::white()),
        ],
    ];
    let mut grid = v_flex().w_full().gap(px(8.0)).mb(px(12.0));
    for row in rows {
        let mut r = h_flex().w_full().gap(px(8.0));
        for (name, fill, label) in row {
            r = r.child(
                div()
                    .flex_1()
                    .h(px(44.0))
                    .rounded(px(scale::R_SM))
                    .border_1()
                    .border_color(p.line)
                    .bg(fill)
                    .flex()
                    .items_end()
                    .px(px(6.0))
                    .py(px(5.0))
                    .font_family(scale::FONT_MONO)
                    .role_size(TextRole::Micro, cx)
                    .line_height(relative(1.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(label)
                    .child(name),
            );
        }
        grid = grid.child(r);
    }
    grid
}

/// The eight-step surface ladder: one tile per step, each on its own ground.
fn surface_ladder(p: Palette, cx: &App) -> impl IntoElement {
    let mut row = h_flex().w_full().gap(px(4.0)).mb(px(12.0));
    for step in 1..=8u8 {
        row = row.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .h(px(44.0))
                .rounded(px(scale::R_SM))
                .border_1()
                .border_color(p.line)
                .bg(p.surface(step))
                .flex()
                .items_end()
                .px(px(6.0))
                .py(px(5.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.fg_muted)
                .child(format!("s{step}")),
        );
    }
    v_flex()
        .w_full()
        .child(
            div()
                .mb(px(4.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.fg_muted)
                .child("Surface · eight steps, relative to the parent"),
        )
        .child(row)
}

/// The state overlays: hover, selected and pressed tints over steps 2, 4
/// and 6. Each cell is the step ground with the tint painted on top.
fn overlay_grid(p: Palette, cx: &App) -> impl IntoElement {
    let tints = [("hover", p.hover_overlay()), ("selected", p.selected_overlay()), ("pressed", p.pressed_overlay())];
    let mut grid = v_flex().w_full().gap(px(4.0)).mb(px(12.0));
    for (name, tint) in tints {
        let mut row = h_flex().w_full().gap(px(4.0));
        for step in [2u8, 4, 6] {
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(30.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface(step))
                    .child(
                        div()
                            .w_full()
                            .h_full()
                            .rounded(px(3.0))
                            .bg(tint)
                            .flex()
                            .items_end()
                            .px(px(6.0))
                            .py(px(5.0))
                            .font_family(scale::FONT_MONO)
                            .role_size(TextRole::Micro, cx)
                            .line_height(relative(1.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child(format!("{name} · s{step}")),
                    ),
            );
        }
        grid = grid.child(row);
    }
    v_flex()
        .w_full()
        .child(
            div()
                .mb(px(4.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.fg_muted)
                .child("Overlays · tint over the step beneath"),
        )
        .child(grid)
}

/// The label ramp: the eight project colours, red through pink.
fn labels_row(p: Palette, cx: &App) -> impl IntoElement {
    let names = ["label-1", "label-2", "label-3", "label-4", "label-5", "label-6", "label-7", "label-8"];
    let mut row = h_flex().w_full().gap(px(4.0)).mb(px(12.0));
    for (i, name) in names.into_iter().enumerate() {
        row = row.child(
            div()
                .flex_1()
                .h(px(30.0))
                .rounded(px(3.0))
                .bg(p.label(i as u8))
                .flex()
                .items_end()
                .px(px(6.0))
                .py(px(5.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.bg)
                .child(name),
        );
    }
    v_flex()
        .w_full()
        .child(
            div()
                .mb(px(4.0))
                .font_family(scale::FONT_MONO)
                .role_size(TextRole::Micro, cx)
                .line_height(relative(1.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.fg_muted)
                .child("Labels · project identity, never status"),
        )
        .child(row)
}

fn states(p: Palette, section: &'static str, cx: &App) -> impl IntoElement {
    // `.dot.pulse` on running and needs-you only.
    let items = [
        ("running", p.accent, true),
        ("needs you", p.warning, true),
        ("done", p.success, false),
        ("failed", p.danger, false),
        ("idle", p.ink_4, false),
    ];
    let mut row = h_flex().flex_wrap().gap(px(10.0)).mb(px(12.0));
    for (label, color, pulse) in items {
        row = row.child(
            h_flex()
                .gap(px(6.0))
                .text_role(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child(pulse_ring(SharedString::from(format!("{section}-{label}")), px(7.0), color, pulse))
                .child(label),
        );
    }
    row
}

fn diff_pair(p: Palette, cx: &App) -> impl IntoElement {
    let line = |bg: Hsla, gutter_color: Hsla, text: &'static str| {
        h_flex()
            .w_full()
            .bg(bg)
            .child(
                div()
                    .w(px(28.0))
                    .pr(px(10.0))
                    .text_right()
                    .text_color(gutter_color)
                    .child("45"),
            )
            .child(div().whitespace_nowrap().child(text))
    };
    v_flex()
        .w_full()
        .rounded(px(scale::R_SM))
        .overflow_hidden()
        .mb(px(12.0))
        .text_role(TextRole::Mono, cx)
        .text_color(p.ink)
        .child(line(p.diff_add, p.success, "+ if (!values.country) return { ok: false }"))
        .child(line(p.diff_del, p.danger, "- if (!values.country) return true;"))
}

fn ansi_grid(p: Palette) -> impl IntoElement {
    let colors = p.ansi16();
    div()
        .grid()
        .grid_cols(8)
        .w_full()
        .gap(px(4.0))
        .children(colors.into_iter().map(|c| div().h(px(18.0)).rounded(px(3.0)).bg(c)))
}
