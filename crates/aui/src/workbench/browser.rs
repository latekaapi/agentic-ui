//! The page annotator's parts the browser view draws: the nav-row actions
//! ([`BrowserAction`]), the note popover that opens on a pinned element
//! ([`note_popover`], [`note_field`]) and the annotations it collects
//! ([`Annotation`], [`AnnotatorAction`]).
//!
//! The browser is an annotator, not a design mode: hovering outlines an
//! element, clicking pins a numbered note, and one action sends the batch —
//! with metadata and a screenshot — to the agent.

use std::rc::Rc;

use aui_motion::{tween, Tween};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{button, ButtonSize, ButtonVariant};

/// `.pop{width:236px;padding:10px;font-size:12px}`.
const POPOVER_WIDTH: f32 = 236.0;
const POPOVER_PAD: f32 = 10.0;
const POPOVER_PATH_GAP: f32 = 6.0;
/// `.pop textarea{padding:6px 8px;rows=2}` in Caption.
const DRAFT_PAD_Y: f32 = 6.0;
const DRAFT_PAD_X: f32 = 8.0;
const DRAFT_ROWS: f32 = 2.0;
/// `.pop .acts{gap:6px;margin-top:8px}`.
const POPOVER_ACTIONS_GAP: f32 = 6.0;
const POPOVER_ACTIONS_TOP: f32 = 8.0;
/// `animation:in var(--d-enter) var(--e-out)` — `from{opacity:0;transform:translateY(4px)}`.
const POPOVER_RISE: f32 = 4.0;

/// A control in the nav row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserAction {
    /// Back one entry in history.
    Back,
    /// Forward one entry.
    Forward,
    /// Reload the page.
    Reload,
    /// Focus the URL field (`⌘L`).
    FocusUrl,
    /// Turn annotate mode on or off (`esc` leaves it).
    ToggleAnnotate,
    /// Capture the page.
    Screenshot,
}

/// What the note popover reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteAction {
    /// Discard the pending note.
    Cancel,
    /// Keep it.
    Save,
}

type NoteHandler = Rc<dyn Fn(NoteAction, &mut Window, &mut App)>;

/// The note popover. Build with [`note_popover`].
#[derive(IntoElement)]
pub struct NotePopover {
    id: ElementId,
    path: SharedString,
    draft: SharedString,
    input: Option<gpui::Entity<gpui_kit::base::input::TextareaState>>,
    visible: bool,
    on_action: Option<NoteHandler>,
}

/// The note's field as [`NotePopover::input`] draws it: two rows that wrap,
/// Enter saving and Shift-Enter starting a line.
pub fn note_field(window: &mut Window, cx: &mut gpui::Context<gpui_kit::base::input::TextareaState>) -> gpui_kit::base::input::TextareaState {
    gpui_kit::base::input::TextareaState::new(window, cx).auto_grow(2, 2).submit_on_enter(true)
}

/// The 236 px popover that opens on a pinned element: its path, the note
/// being typed, Cancel and Save note.
pub fn note_popover(id: impl Into<ElementId>, path: impl Into<SharedString>, draft: impl Into<SharedString>) -> NotePopover {
    NotePopover { id: id.into(), path: path.into(), draft: draft.into(), input: None, visible: true, on_action: None }
}

impl NotePopover {
    /// The note's real text field (D6 follow-up: the box was a stand-in and
    /// Save kept a fixed placeholder). Without one the draft text shows.
    /// A two-row textarea ([`note_field`]): a long note wraps.
    pub fn input(mut self, input: gpui::Entity<gpui_kit::base::input::TextareaState>) -> Self {
        self.input = Some(input);
        self
    }

    /// Whether the popover is open; it fades and rises 4 px on the enter timing.
    #[expect(dead_code)]
    pub(crate) fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Called with [`NoteAction`] when Cancel or Save note is clicked.
    pub fn on_action(mut self, f: impl Fn(NoteAction, &mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for NotePopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        // The enter is a fade and a 4 px rise on the enter timing. It is a
        // tween, not a presence: the first render adopts the state, so a
        // popover built already open draws at rest.
        let shown = tween((id.clone(), "enter"), if self.visible { 1.0f32 } else { 0.0 }, Tween::ENTER, window, cx);
        let handler = self.on_action.clone();
        let action = |key: &'static str, label: &'static str, variant: ButtonVariant, intent: NoteAction, handler: &Option<NoteHandler>| {
            let mut b = button((id.clone(), key), label).size(ButtonSize::Xs).variant(variant);
            if let Some(handler) = handler.clone() {
                b = b.on_click(move |_, window, cx| handler(intent, window, cx));
            }
            b
        };

        v_flex()
            .relative()
            .top(px(POPOVER_RISE * (1.0 - shown)))
            .opacity(shown)
            .w(px(POPOVER_WIDTH))
            .p(px(POPOVER_PAD))
            .rounded(px(scale::R_LG))
            .bg(p.overlay)
            .border_1()
            .border_color(p.line_strong)
            .shadow(p.floating_shadow())
            .text_color(p.ink)
            .ui(TextRole::Caption, cx)
            .child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .truncate()
                    .mb(px(POPOVER_PATH_GAP))
                    .font_family(scale::FONT_MONO)
                    .role_size(TextRole::Micro, cx)
                    .text_color(p.fg_muted)
                    .child(self.path),
            )
            // The textarea stand-in: the draft text on surface-2, two rows tall.
            .child(
                div()
                    .w_full()
                    .min_h(TextRole::Caption.line_height(cx) * DRAFT_ROWS + px(2.0 * DRAFT_PAD_Y))
                    .py(px(DRAFT_PAD_Y))
                    .px(px(DRAFT_PAD_X))
                    .rounded(px(scale::R_SM))
                    .border_1()
                    .border_color(p.line)
                    .bg(p.surface_2)
                    .ui(TextRole::Caption, cx)
                    .child(match &self.input {
                        Some(input) => crate::a11y_text::a11y_text_field((id.clone(), "note-input"), "Note for the agent", input, true, cx)
                            .w_full()
                            .child(gpui_kit::component::input::Textarea::new(input).appearance(false).bordered(false).role_size(TextRole::Caption, cx))
                            .into_any_element(),
                        None => self.draft.clone().into_any_element(),
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .gap(px(POPOVER_ACTIONS_GAP))
                    .mt(px(POPOVER_ACTIONS_TOP))
                    .child(action("cancel", "Cancel", ButtonVariant::Ghost, NoteAction::Cancel, &handler))
                    .child(action("save", "Save note", ButtonVariant::Primary, NoteAction::Save, &handler)),
            )
    }
}

/// One annotation: a numbered note pinned to an element.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// The number carried by its pin.
    pub index: usize,
    /// The element path (`div.card.starter`).
    pub selector: SharedString,
    /// The note text, or what is being typed.
    pub note: SharedString,
    /// Still being written: dashed disc, muted note.
    pub pending: bool,
}

impl Annotation {
    /// A saved annotation.
    pub fn new(index: usize, selector: impl Into<SharedString>, note: impl Into<SharedString>) -> Self {
        Self { index, selector: selector.into(), note: note.into(), pending: false }
    }

    /// Marks it as still being written.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }
}

/// What the notes tray reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotatorAction {
    /// Close the notes tray (and leave annotate mode).
    Close,
    /// Drop every annotation.
    Clear,
    /// Send the batch to the agent.
    Send,
    /// Select the annotation at this position in the list. The Page's
    /// notes tray sends it from a row click: the page scrolls to the pin
    /// and its note opens on the element's measured box (docs/90 8.6).
    Select(usize),
}
