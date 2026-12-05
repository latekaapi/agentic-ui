//! The failure card, the live status rows, the needs-you banner and the
//! jump-to-latest pill (D4, docs/41 §2.6, §2.8).

use std::time::Duration;
use aui_tokens::TextRole;

use aui_motion::{looping, presence, shimmer_text, EnterExit, Loop, PresenceStyle};
use aui_tokens::{scale, ActiveAui, AuiStyled};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{record_ax_label, spinner};
use crate::icons::{icon, IconName};
use crate::transcript::controls::{control, control_with, ControlKind};
use crate::util::ClickHandler;

/// `.err{padding:10px 12px;gap:2px 10px;font-size:12.5px}` with a 16 px glyph
/// and a 12 px fg-muted body.
const ERR_PAD_Y: f32 = 10.0;
const ERR_PAD_X: f32 = 12.0;
const ERR_COL_GAP: f32 = 10.0;
const ERR_GLYPH: f32 = 16.0;

/// `.status{gap:8px;height:28px;font-size:12px}`; its spinner is 11 px.
const STATUS_GAP: f32 = 8.0;
const STATUS_H: f32 = 28.0;
const STATUS_SPINNER: f32 = 12.0;
/// The working label's shimmer sweep.
const SHIMMER: Duration = Duration::from_millis(1600);
/// The braille spinner: ten frames at roughly 80 ms each.
const BRAILLE_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const BRAILLE_PERIOD: Duration = Duration::from_millis(800);
/// The frame the design's static card shows (`⠼`), held under reduced motion.
const BRAILLE_RESTING: f32 = 0.45;

/// `.need{gap:10px;padding:8px 10px 8px 12px;font-size:12.5px}`, entering with
/// a 6 px rise.
const NEED_GAP: f32 = 10.0;
const NEED_PAD_Y: f32 = 8.0;
const NEED_PAD_LEFT: f32 = 12.0;
const NEED_PAD_RIGHT: f32 = 10.0;
const NEED_GLYPH: f32 = 14.0;
const NEED_RISE: f32 = 6.0;

/// The pill: 28 px, padding 0 / 12 / 0 / 10, the count cap 10.5 mono at 2 / 6.
const JUMP_H: f32 = 28.0;
const JUMP_GAP: f32 = 6.0;
const JUMP_PAD_LEFT: f32 = 10.0;
const JUMP_PAD_RIGHT: f32 = 12.0;
const JUMP_GLYPH: f32 = 12.0;
const BADGE_PAD_Y: f32 = 2.0;
const BADGE_PAD_X: f32 = 6.0;

/// A failure the person may want to retry. Build with [`error_card`].
#[derive(IntoElement)]
pub struct ErrorCard {
    id: ElementId,
    title: SharedString,
    detail: SharedString,
    link: Option<(SharedString, ClickHandler)>,
    retry: SharedString,
    code: Option<SharedString>,
    on_retry: Option<ClickHandler>,
}

/// An error card: `title` in 600 over the 12 px `detail` line, framed by the
/// attention border (danger at 70 %, no halo).
pub fn error_card(id: impl Into<ElementId>, title: impl Into<SharedString>, detail: impl Into<SharedString>) -> ErrorCard {
    ErrorCard { id: id.into(), title: title.into(), detail: detail.into(), link: None, retry: "Retry now".into(), code: None, on_retry: None }
}

impl ErrorCard {
    /// A danger-coloured link at the end of the detail line (`details`).
    pub fn link(mut self, label: impl Into<SharedString>, on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.link = Some((label.into(), Box::new(on_click)));
        self
    }

    /// The machine-readable line under the detail (`resume_reconcile:…`),
    /// drawn in mono.
    #[expect(dead_code)]
    pub(crate) fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Overrides the retry button's label.
    #[expect(dead_code)]
    pub(crate) fn retry_label(mut self, label: impl Into<SharedString>) -> Self {
        self.retry = label.into();
        self
    }

    /// Shows the retry button and reports its press.
    pub fn on_retry(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Box::new(f));
        self
    }
}

impl RenderOnce for ErrorCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        // Raised, radius 8; the danger ring only while a retry is on offer —
        // a failure in the past needs nothing from the person.
        let mut lines = v_flex().flex_1().min_w(px(0.0)).ui(TextRole::Caption, cx).text_color(p.fg_muted);
        lines = lines.child(div().w_full().ui(TextRole::Caption, cx).semibold().text_color(p.ink).child(self.title.clone()));
        for line in self.detail.lines().filter(|l| !l.trim().is_empty()) {
            lines = lines.child(div().w_full().child(line.to_owned()));
        }
        if let Some(code) = self.code.clone() {
            lines = lines.child(div().w_full().mono(TextRole::Caption, cx).child(code));
        }
        if let Some((label, on_click)) = self.link {
            record_ax_label(&label);
            lines = lines.child(
                div()
                    .id((id.clone(), "link"))
                    .flex_none()
                    .text_color(p.ink)
                    .underline()
                    .cursor_pointer()
                    .role(gpui::Role::Link)
                    .aria_label(label.clone())
                    .on_click(move |e, window, cx| on_click(e, window, cx))
                    .child(label),
            );
        }
        let ringed = self.on_retry.is_some();
        let mut row = crate::util::flat_block(h_flex().id(id.clone()).w_full().items_center().gap(px(ERR_COL_GAP)).rounded(px(crate::transcript::card::CARD_RADIUS)), &p, p.surface_2)
            .py(px(ERR_PAD_Y))
            .px(px(ERR_PAD_X))
            .when(ringed, |d| d.border_1().border_color(crate::transcript::card::attention_edge(p.danger)))
            .child(icon(IconName::X).size(px(ERR_GLYPH)).color(p.danger).lit(true))
            .child(lines);
        if let Some(on_retry) = self.on_retry {
            row = row.child(control((id, "retry"), self.retry, ControlKind::Secondary, &p, cx).on_click(move |e, window, cx| on_retry(e, window, cx)));
        }
        row
    }
}

/// The glyph that leads a [`StatusRow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusLead {
    /// No glyph.
    #[default]
    None,
    /// The 11 px accent ring spinner.
    Spinner,
    /// The mono braille spinner in accent.
    Braille,
}

/// One live status line under the transcript. Build with [`status_row`].
#[derive(IntoElement)]
pub struct StatusRow {
    id: ElementId,
    lead: StatusLead,
    label: SharedString,
    shimmer: bool,
    elapsed: Option<SharedString>,
    note: Option<SharedString>,
    key: Option<(SharedString, SharedString)>,
}

/// A status row: `Working… · 12 s · esc to interrupt`.
pub fn status_row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> StatusRow {
    StatusRow { id: id.into(), lead: StatusLead::None, label: label.into(), shimmer: false, elapsed: None, note: None, key: None }
}

impl StatusRow {
    /// The leading glyph.
    pub fn lead(mut self, lead: StatusLead) -> Self {
        self.lead = lead;
        self
    }

    /// Whether the label shimmers (it does while the agent is working).
    pub fn shimmer(mut self, shimmer: bool) -> Self {
        self.shimmer = shimmer;
        self
    }

    /// The mono elapsed time after the label.
    pub fn elapsed(mut self, elapsed: impl Into<SharedString>) -> Self {
        self.elapsed = Some(elapsed.into());
        self
    }

    /// A trailing note after the separator (`1 queued message`).
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// A keycap and its trailing text after the separator (`esc to interrupt`).
    pub fn key_hint(mut self, key: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        self.key = Some((key.into(), text.into()));
        self
    }
}

impl RenderOnce for StatusRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        // 28 px, caption muted: the spinner, the label, ` · ` + the key cap
        // and its words, then the trailing notes faint (docs/41 §2.8).
        let mut row = h_flex().id(id.clone()).flex_none().h(px(STATUS_H)).gap(px(STATUS_GAP)).ui(TextRole::Caption, cx).text_color(p.fg_muted).whitespace_nowrap();
        match self.lead {
            StatusLead::None => {}
            StatusLead::Spinner => row = row.child(spinner((id.clone(), "spinner")).size(px(STATUS_SPINNER)).fluid(cx)),
            StatusLead::Braille => {
                let phase = looping((id.clone(), "braille"), Loop::linear(BRAILLE_PERIOD).resting(BRAILLE_RESTING).stepped(BRAILLE_FRAMES.len() as u32), window, cx);
                let frame = BRAILLE_FRAMES[((phase * BRAILLE_FRAMES.len() as f32) as usize).min(BRAILLE_FRAMES.len() - 1)];
                row = row.child(div().flex_none().mono(TextRole::Caption, cx).text_color(p.fg_muted).child(frame));
            }
        }
        row = if self.shimmer {
            row.child(shimmer_text((id.clone(), "label"), self.label.clone(), cx).duration(SHIMMER).role_size(TextRole::Caption, cx))
        } else {
            row.child(div().flex_none().child(self.label.clone()))
        };
        if let Some((key, text)) = self.key {
            row = row.child(div().flex_none().child("·")).child(key_cap(&p, key, cx)).child(div().flex_none().child(text));
        }
        if let Some(note) = self.note {
            row = row.child(div().flex_none().text_color(p.ink_4).child(note));
        }
        if let Some(elapsed) = self.elapsed {
            row = row.child(div().flex_none().mono(TextRole::Caption, cx).text_color(p.ink_4).child(elapsed));
        }
        row
    }
}

/// `esc` in the `.key` cap: faint mono on white 7 %, radius 4, 1 / 6.
fn key_cap(p: &aui_tokens::Palette, key: SharedString, cx: &App) -> impl IntoElement {
    div().flex_none().px(px(6.0)).py(px(1.0)).rounded(px(4.0)).bg(p.line).mono(TextRole::Micro, cx).text_color(p.ink_4).child(key)
}

/// The live row a scheduled retry draws while the provider waits out its
/// backoff: `Attempt 2/5 · retrying in 4 s · rate limited`.
///
/// Pure: `remaining_ms` is derived by the host from MSP's `retryDelayMs` and its
/// own clock, because the wire sends a backoff and never a fire time. Built on
/// [`status_row`]'s own primitives — spinner lead, no shimmer, the reason as the
/// trailing note — so a retry reads like every other live row.
pub fn retry_row(id: impl Into<ElementId>, attempt: u32, max: u32, remaining_ms: u64, reason: impl Into<SharedString>) -> RetryRow {
    RetryRow { id: id.into(), attempt, max, remaining_ms, reason: reason.into() }
}

/// The retry status line. Build with [`retry_row`].
#[derive(IntoElement)]
pub struct RetryRow {
    id: ElementId,
    attempt: u32,
    max: u32,
    remaining_ms: u64,
    reason: SharedString,
}

impl RenderOnce for RetryRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let seconds = self.remaining_ms.div_ceil(1000);
        let mut row = h_flex()
            .id(self.id.clone())
            .flex_none()
            .h(px(STATUS_H))
            .gap(px(STATUS_GAP))
            .ui(TextRole::Caption, cx)
            .text_color(p.fg_muted)
            .whitespace_nowrap()
            .child(spinner((self.id.clone(), "spinner")).size(px(STATUS_SPINNER)).fluid(cx))
            .child(div().flex_none().child(format!("Attempt {}/{}", self.attempt, self.max)))
            .child(div().flex_none().mono(TextRole::Caption, cx).child(format!("retrying in {seconds} s")));
        if !self.reason.is_empty() {
            row = row.child(div().flex_none().text_color(p.ink_4).child(format!("· {}", self.reason)));
        }
        row
    }
}

/// The banner pinned above the composer when the agent is blocked on the
/// person. Build with [`needs_you_banner`].
#[derive(IntoElement)]
pub struct NeedsYouBanner {
    id: ElementId,
    headline: SharedString,
    detail: SharedString,
    action: SharedString,
    at_rest: bool,
    on_jump: Option<ClickHandler>,
}

/// A needs-you banner: bold `headline` then plain `detail`, with a jump action.
pub fn needs_you_banner(id: impl Into<ElementId>, headline: impl Into<SharedString>, detail: impl Into<SharedString>) -> NeedsYouBanner {
    NeedsYouBanner { id: id.into(), headline: headline.into(), detail: detail.into(), action: "Jump".into(), at_rest: false, on_jump: None }
}

impl NeedsYouBanner {
    /// Overrides the action's label.
    #[expect(dead_code)]
    pub(crate) fn action_label(mut self, label: impl Into<SharedString>) -> Self {
        self.action = label.into();
        self
    }

    /// Skips the enter animation and draws the settled banner (static captures).
    pub fn at_rest(mut self) -> Self {
        self.at_rest = true;
        self
    }

    /// The action was pressed.
    pub fn on_jump(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_jump = Some(Box::new(f));
        self
    }
}

impl RenderOnce for NeedsYouBanner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let style = if self.at_rest {
            PresenceStyle { opacity: 1.0, offset_y: px(0.0), scale: 1.0 }
        } else {
            PresenceStyle::fade_rise(presence((id.clone(), "enter"), true, EnterExit::DEFAULT, window, cx), NEED_RISE)
        };
        // Raised-lit, radius 8, a `line` border: the warning glyph, the headline 600
        // and the detail muted on one line, one Jump control.
        let mut row = h_flex()
            .id(id.clone())
            .relative()
            .top(style.offset_y)
            .opacity(style.opacity)
            .w_full()
            .items_center()
            .gap(px(NEED_GAP))
            .py(px(NEED_PAD_Y))
            .pl(px(NEED_PAD_LEFT))
            .pr(px(NEED_PAD_RIGHT))
            .rounded(px(crate::transcript::card::CARD_RADIUS))
            .bg(crate::util::raised_lit(&p, p.surface_2))
            .border_1()
            .border_color(p.line)
            .ui(TextRole::Caption, cx)
            .text_color(p.ink)
            .child(icon(IconName::Alert).size(px(NEED_GLYPH)).color(p.warning))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(5.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().flex_none().semibold().child(self.headline.clone()))
                    .child(div().min_w(px(0.0)).truncate().text_color(p.fg_muted).child(self.detail.clone())),
            );
        if let Some(on_jump) = self.on_jump {
            row = row.child(
                control_with((id, "jump"), None, self.action.clone(), ControlKind::Text, &p, cx)
                    .h(px(24.0))
                    .child(icon(IconName::ChevronDown).size(px(11.0)))
                    .on_click(move |e, window, cx| on_jump(e, window, cx)),
            );
        }
        row
    }
}

/// The floating jump-to-latest pill. Build with [`jump_pill`].
#[derive(IntoElement)]
pub struct JumpPill {
    id: ElementId,
    label: SharedString,
    count: Option<u32>,
    on_jump: Option<ClickHandler>,
}

/// A jump pill with `label` (`Jump to latest`); [`JumpPill::count`] adds the
/// new-turn badge.
pub fn jump_pill(id: impl Into<ElementId>, label: impl Into<SharedString>) -> JumpPill {
    JumpPill { id: id.into(), label: label.into(), count: None, on_jump: None }
}

impl JumpPill {
    /// The number of new turns below the reader.
    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    /// The pill was pressed.
    pub fn on_jump(mut self, f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_jump = Some(Box::new(f));
        self
    }
}

impl RenderOnce for JumpPill {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        // Floating, fully round, 28 px, a `line-strong` border and the float shadow: ↓, the
        // label in caption, the count in a 9 % cap.
        let mut pill = h_flex()
            .id(self.id)
            .flex_none()
            .h(px(JUMP_H))
            .gap(px(JUMP_GAP))
            .pl(px(JUMP_PAD_LEFT))
            .pr(px(JUMP_PAD_RIGHT))
            .rounded_full()
            .bg(p.overlay)
            .border_1()
            .border_color(p.line_strong)
            .shadow(p.floating_shadow())
            .ui(TextRole::Caption, cx)
            .text_color(p.ink)
            .whitespace_nowrap()
            .child(icon(IconName::ArrowDown).size(px(JUMP_GLYPH)))
            .child(self.label.clone());
        if let Some(count) = self.count {
            pill = pill.child(
                div()
                    .flex_none()
                    .py(px(BADGE_PAD_Y))
                    .px(px(BADGE_PAD_X))
                    .rounded_full()
                    .bg(p.selected_overlay())
                    .font_family(scale::FONT_MONO)
                    .role_size(TextRole::Micro, cx)
                    .line_height(gpui::relative(1.0))
                    .child(count.to_string()),
            );
        }
        if let Some(on_jump) = self.on_jump {
            record_ax_label(&self.label);
            pill = pill.role(gpui::Role::Button).aria_label(self.label.clone()).cursor_pointer().on_click(move |e, window, cx| on_jump(e, window, cx));
        }
        pill
    }
}
