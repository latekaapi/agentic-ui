//! Marker rows inside the transcript (D4, docs/41 §2.8) — session started,
//! context compacted, permission mode changed, handed off. One centred
//! caption line in muted between two 7 % rules, 10 above and below, gap 10;
//! a 12 px glyph; a hand-off leads with both provider marks (14) and an
//! arrow. Links are underlined in the foreground and never cut: a line too
//! wide for the column shortens its emphasised words.

use aui_icons::{icon, provider_mark, IconName, Provider};
use aui_tokens::TextRole;
use aui_tokens::{scale, ActiveAui, AuiStyled};
use gpui::{div, prelude::*, px, App, ElementId, Hsla, IntoElement, SharedString, Window};
use gpui_kit::base::h_flex;
use crate::interact::paint::{PaintStates, StatePaint};

/// Gap 10, caption, 10 above and below.
const GAP: f32 = 10.0;
const MARGIN_Y: f32 = 10.0;
/// The leading glyph.
const GLYPH: f32 = 12.0;
/// The hand-off's two marks and the arrow between them.
const HAND_GAP: f32 = 6.0;
const HAND_MARK: f32 = 14.0;
const HAND_ARROW: f32 = 12.0;

/// A hand-off between two agents, shown as a pill with both marks.
#[derive(Debug, Clone, PartialEq)]
pub struct HandOff {
    /// The agent handing off.
    pub from: (Provider, SharedString),
    /// The agent taking over.
    pub to: (Provider, SharedString),
}

/// A marker row. Build with [`marker_row`].
#[derive(IntoElement)]
pub struct MarkerRow {
    id: ElementId,
    glyph: Option<(IconName, Option<Hsla>)>,
    hand_off: Option<HandOff>,
    runs: Vec<Run>,
}

/// A marker with plain text; add emphasis, links or a hand-off with the builders.
pub fn marker_row(id: impl Into<ElementId>) -> MarkerRow {
    MarkerRow { id: id.into(), glyph: None, hand_off: None, runs: Vec::new() }
}

impl MarkerRow {
    /// The 12 px leading glyph, optionally tinted (a warning shield).
    pub fn glyph(mut self, name: IconName, color: Option<Hsla>) -> Self {
        self.glyph = Some((name, color));
        self
    }

    /// The hand-off pill before the text.
    pub fn hand_off(mut self, hand_off: HandOff) -> Self {
        self.hand_off = Some(hand_off);
        self
    }

    /// Plain fg-muted text.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.runs.push(Run::Text(text.into()));
        self
    }

    /// Emphasised text: ink, weight 500.
    pub fn strong(mut self, text: impl Into<SharedString>) -> Self {
        self.runs.push(Run::Strong(text.into()));
        self
    }

    /// An accent-ink link.
    pub fn link(mut self, text: impl Into<SharedString>, on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.runs.push(Run::Link(text.into(), Box::new(on_click)));
        self
    }
}

/// One run of marker text; colours are resolved at render time.
enum Run {
    Text(SharedString),
    Strong(SharedString),
    Link(SharedString, crate::util::ClickHandler),
}

impl RenderOnce for MarkerRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let rule = || div().flex_1().min_w(px(16.0)).h(px(1.0)).bg(p.line);
        let mut row = h_flex().id(self.id.clone()).w_full().my(px(MARGIN_Y)).items_center().gap(px(GAP)).ui(TextRole::Caption, cx).text_color(p.fg_muted).whitespace_nowrap().child(rule());
        if let Some((name, color)) = self.glyph {
            row = row.child(div().flex_none().child(icon(name).size(px(GLYPH)).color(color.unwrap_or(p.fg_muted))));
        }
        if let Some(hand) = self.hand_off {
            row = row.child(
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap(px(HAND_GAP))
                    .child(provider_mark(hand.from.0).size(px(HAND_MARK)))
                    .child(icon(IconName::ArrowRight).size(px(HAND_ARROW)).color(p.fg_muted))
                    .child(provider_mark(hand.to.0).size(px(HAND_MARK))),
            );
        }
        // Runs sit side by side; emphasis and links carry their own colour.
        // What gives way in a narrow column is the emphasis (a session's
        // title, a turn's words), or the line itself when it has none.
        let emphasis = self.runs.iter().any(|run| matches!(run, Run::Strong(_)));
        let mut text = h_flex().min_w_0().gap(px(scale::SP_1)).text_color(p.fg_muted);
        for (i, run) in self.runs.into_iter().enumerate() {
            text = match run {
                Run::Text(t) if emphasis => text.child(div().flex_none().whitespace_nowrap().child(t)),
                Run::Text(t) => text.child(div().min_w_0().truncate().child(t)),
                Run::Strong(t) => text.child(div().min_w_0().truncate().semibold().text_color(p.ink).child(t)),
                Run::Link(t, on_click) => {
                    let id: ElementId = (self.id.clone(), SharedString::from(format!("link-{i}"))).into();
                    crate::data::record_ax_label(&t);
                    text.child(
                        div()
                            .id(id)
                            .debug_selector(|| "marker-link".to_owned())
                            .flex_none()
                            // A link is its own thing, not the next word.
                            .when(i > 0, |d| d.ml(px(GAP - scale::SP_1)))
                            .whitespace_nowrap()
                            .underline()
                            .cursor_pointer()
                            .paint_states(StatePaint::new().tint(false).ink(p.fg_muted, p.ink), &p)
                            .role(gpui::Role::Link)
                            .aria_label(t.clone())
                            .on_click(move |e, w, cx| on_click(e, w, cx))
                            .child(t),
                    )
                }
            };
        }
        row.child(text).child(rule())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{size, Context, TestAppContext};

    struct Host(String);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w_full().child(marker_row("m").glyph(IconName::Git, None).text("Branched from ").strong(self.0.clone()).link("Open the source session", |_, _, _| {}))
        }
    }

    /// docs/90 10.8 (F-156): a long title gives way to the link, which
    /// stands whole inside the column.
    #[gpui::test]
    fn a_long_title_never_cuts_the_link(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let width = px(480.0);
        let (host, cx) = cx.add_window_view(|_, _| Host("Tally".into()));
        cx.simulate_resize(size(width, px(200.0)));
        cx.run_until_parked();
        let short = cx.debug_bounds("marker-link").expect("the link is drawn");
        host.update(cx, |host, cx| {
            host.0 = "A session title that is far too long for any column ".repeat(4);
            cx.notify();
        });
        cx.run_until_parked();
        let long = cx.debug_bounds("marker-link").expect("the link is drawn");
        assert_eq!(long.size.width, short.size.width, "the link keeps its width");
        assert!(long.right() <= width - px(16.0), "inside the column, with its rule: {long:?}");
    }
}
