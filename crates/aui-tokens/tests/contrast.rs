//! Every text token on every ground it is drawn on reads at 4.5:1 or more,
//! in both themes (WCAG AA for normal text; harness docs/95 2.1, N-42).
//!
//! The pairs are declared here from where the library draws each token:
//! primary and secondary text (`fg`, `fg-muted`, `ink`, `ink-4`, the status
//! colours, `code-ink`) on the content grounds and floating surfaces; the
//! terminal's text on the terminal ground; a status colour on its own `-soft`
//! tint (chips, countdowns), composited over the page ground. A new text
//! token, or a token drawn on a new ground, adds its pair here.

use aui_tokens::{Palette, ThemeKind};

const AA: f32 = 4.5;

const TEXT: &[&str] = &["fg", "fg-muted", "ink", "ink-read", "ink-4", "accent-ink", "code-ink", "info", "success", "warning", "danger"];
const GROUNDS: &[&str] = &["bg", "surface-1", "surface-2", "surface-3", "well", "sidebar", "overlay"];
const TERMINAL: &[(&str, &str)] = &[("term-fg", "term-bg"), ("term-dim", "term-bg")];
const ON_SOFT: &[(&str, &str)] = &[("info", "info-soft"), ("success", "success-soft"), ("warning", "warning-soft"), ("danger", "danger-soft")];

fn rgba(p: &Palette, name: &str) -> gpui::Rgba {
    gpui::Rgba::from(p.color(name).unwrap_or_else(|| panic!("no colour token `{name}`")))
}

/// `top` laid over the opaque `under`.
fn over(top: gpui::Rgba, under: gpui::Rgba) -> gpui::Rgba {
    let mix = |t: f32, u: f32| t * top.a + u * (1.0 - top.a);
    gpui::Rgba { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1.0 }
}

fn luminance(c: gpui::Rgba) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn ratio(a: gpui::Rgba, b: gpui::Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn every_text_token_reads_on_every_ground_it_sits_on() {
    let mut low = Vec::new();
    for kind in [ThemeKind::Dark, ThemeKind::Light] {
        let p = Palette::for_kind(kind);
        let bg = rgba(&p, "bg");
        let mut check = |text: &str, ground: &str, g: gpui::Rgba| {
            let r = ratio(over(rgba(&p, text), g), g);
            if r < AA {
                low.push(format!("{kind:?} `{text}` on `{ground}`: {r:.2}:1"));
            }
        };
        for text in TEXT {
            for ground in GROUNDS {
                check(text, ground, over(rgba(&p, ground), bg));
            }
        }
        for (text, ground) in TERMINAL {
            check(text, ground, over(rgba(&p, ground), bg));
        }
        for (text, soft) in ON_SOFT {
            check(text, soft, over(rgba(&p, soft), bg));
        }
    }
    assert!(low.is_empty(), "text below {AA}:1:\n{}", low.join("\n"));
}

#[test]
fn the_ratio_is_wcag_s() {
    let black = gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let white = gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    assert!((ratio(black, white) - 21.0).abs() < 0.01);
    assert!((ratio(white, white) - 1.0).abs() < 0.001);
}
