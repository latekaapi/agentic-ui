//! The modal dialog: a scrim over the whole window with one card centred in
//! it.
//!
//! The dialog is stateless like the palette. It paints the scrim, centres the
//! card, and hands back three intents — primary, secondary, dismiss. It does
//! **not** trap focus and it does **not** listen for `esc`: a stateless
//! [`gpui::RenderOnce`] element cannot own a focus handle across frames, so
//! the caller does that, which is also the caller that knows whether the
//! dialog is the frontmost layer.
//!
//! The full wrapping a caller owes a dialog:
//!
//! ```ignore
//! use aui::keys::{Cancel, MENU_CONTEXT};
//! use aui::overlay::{dialog, popover_layer, DialogKind};
//!
//! let focus = self.dialog_focus.clone();
//! window.focus(&focus);
//!
//! popover_layer(
//!     div()
//!         .track_focus(&focus)
//!         .key_context(MENU_CONTEXT)
//!         .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close(window, cx)))
//!         .child(
//!             dialog("session-in-use", "Session already in use")
//!                 .kind(DialogKind::Error)
//!                 .body("Another window holds the writer lease on this session.")
//!                 .secondary("Dismiss")
//!                 .primary("Open another session")
//!                 .on_primary(|_, _| {})
//!                 .on_secondary(|_, _| {})
//!                 .on_dismiss(|_, _| {}),
//!         ),
//! )
//! ```

use std::rc::Rc;

use aui_icons::{icon, IconName};
use aui_motion::EnterExit;
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette, TextRole};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, Hsla, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{button, ButtonSize};

use super::card::{modal_card, modal_footer, modal_header, modal_presence, modal_scrim, rest_timing, ModalIntent, MODAL_PAD};
use crate::interact::R_ITEM;

/// The default card width, the same measure as the sign-in card.
const DIALOG_W: f32 = 420.0;
/// The gap between the body's blocks (and the leading element).
const CARD_GAP: f32 = scale::SP_4;
/// The kind tile, the same 26 px square the approval card leads with.
const TILE: f32 = 26.0;
const TILE_RADIUS: f32 = 7.0;
const TILE_GLYPH: f32 = 14.0;
/// The mono detail line.
const DETAIL_PAD_Y: f32 = scale::SP_3;
const DETAIL_PAD_X: f32 = scale::SP_4;

/// What a dialog is about. The kind picks the tile's glyph and its tint;
/// nothing else in the card is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DialogKind {
    /// A fact the person has to acknowledge — info clock on the info tint.
    #[default]
    Info,
    /// Something that will cost them if they carry on — warning shield.
    Warning,
    /// Something failed — danger `x`.
    Error,
}

impl DialogKind {
    /// `(ground, ink, glyph)` for the tile.
    fn tile(self, p: &Palette) -> (Hsla, Hsla, IconName) {
        match self {
            DialogKind::Info => (p.info_soft, p.info, IconName::Clock),
            DialogKind::Warning => (p.warning_soft, p.warning, IconName::Shield),
            DialogKind::Error => (p.danger_soft, p.danger, IconName::X),
        }
    }
}

type Handler = ModalIntent;

/// A structured body drawn in place of the plain paragraph, built with the
/// active palette at render time — for content (lists, marks) that shares
/// its rendering with a transcript card.
type RichBody = Rc<dyn Fn(&Palette, &App) -> AnyElement>;

/// A modal dialog. Build with [`dialog`].
///
/// The rendered element is `absolute().inset_0()`: it covers the window it is
/// rendered into, so render it inside the window's root — through
/// [`super::popover_layer`] when anything else in the tree would paint over
/// it. Focus and `esc` are the caller's, as the module docs spell out.
#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    kind: DialogKind,
    body: Option<SharedString>,
    rich: Option<RichBody>,
    leading: Option<AnyElement>,
    detail: Option<SharedString>,
    primary: SharedString,
    secondary: Option<SharedString>,
    danger: bool,
    width: f32,
    present: bool,
    timing: EnterExit,
    on_primary: Option<Handler>,
    on_secondary: Option<Handler>,
    on_dismiss: Option<Handler>,
}

/// A modal dialog headed `title`, with an `OK` primary until one is set.
pub fn dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Dialog {
    Dialog {
        id: id.into(),
        title: title.into(),
        kind: DialogKind::Info,
        body: None,
        rich: None,
        leading: None,
        detail: None,
        primary: "OK".into(),
        secondary: None,
        danger: false,
        width: DIALOG_W,
        present: true,
        timing: EnterExit::DEFAULT,
        on_primary: None,
        on_secondary: None,
        on_dismiss: None,
    }
}

impl Dialog {
    /// What the dialog is about; picks the tile.
    pub fn kind(mut self, kind: DialogKind) -> Self {
        self.kind = kind;
        self
    }

    /// The body paragraph, in the muted body ink.
    pub fn body(mut self, text: impl Into<SharedString>) -> Self {
        self.body = Some(text.into());
        self
    }

    /// A structured body drawn in place of the plain paragraph, built with
    /// the active palette and the `App` when the dialog renders.
    pub fn rich_body(mut self, f: impl Fn(&Palette, &App) -> AnyElement + 'static) -> Self {
        self.rich = Some(Rc::new(f));
        self
    }

    /// Whether a structured body replaces the plain paragraph.
    pub fn has_rich_body(&self) -> bool {
        self.rich.is_some()
    }

    /// The plain body paragraph, if one was set.
    pub fn body_text(&self) -> Option<SharedString> {
        self.body.clone()
    }

    /// The card width in px.
    pub fn width_px(&self) -> f32 {
        self.width
    }

    /// An optional mono detail line under the body (a path, an id, an error
    /// code).
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// The label of the primary button at the far right.
    pub fn primary(mut self, label: impl Into<SharedString>) -> Self {
        self.primary = label.into();
        self
    }

    /// The label of the secondary button; without one only the primary is
    /// drawn.
    pub fn secondary(mut self, label: impl Into<SharedString>) -> Self {
        self.secondary = Some(label.into());
        self
    }

    /// Draws the primary as the outlined danger button instead of the accent
    /// fill, for an action that destroys something.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// The primary was pressed.
    pub fn on_primary(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_primary = Some(Rc::new(f));
        self
    }

    /// The secondary was pressed.
    pub fn on_secondary(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_secondary = Some(Rc::new(f));
        self
    }

    /// The scrim was clicked. A click on the card itself does not reach this.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }

    /// Overrides the card width.
    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Whether the dialog is open; `false` plays the exit.
    #[expect(dead_code)]
    pub(crate) fn present(mut self, present: bool) -> Self {
        self.present = present;
        self
    }

    /// A host element in place of the kind tile (an app's mascot for a
    /// critical error). It is too tall for the 44 px header, so it leads
    /// the body instead: on the body's first line, the text one gap to its
    /// right, and the header keeps the title alone.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    /// Skips the enter: the dialog is drawn at rest on its first frame, for a
    /// static capture.
    pub fn at_rest(mut self) -> Self {
        self.timing = rest_timing(self.timing);
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let style = modal_presence(&id, self.present, self.timing, window, cx);
        let (tile_bg, tile_ink, glyph) = self.kind.tile(&p);

        // The header (44 + its `line-region`): the kind tile and the title.
        // A caller's leading element (the error mascot, 56 pt) is too tall
        // for the header, so it leads the body instead and the header keeps
        // the title alone.
        let tile = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(TILE))
            .rounded(px(TILE_RADIUS))
            .bg(tile_bg)
            .child(icon(glyph).size(px(TILE_GLYPH)).color(tile_ink))
            .into_any_element();
        let (head_lead, body_lead) = match self.leading {
            Some(leading) => (None, Some(leading)),
            None => (Some(tile), None),
        };
        let mut card = modal_card(&p, self.width, &style).child(modal_header(self.title.clone(), head_lead, None, cx));

        let mut text = v_flex().flex_1().min_w(px(0.0)).gap(px(CARD_GAP));
        if let Some(rich) = self.rich.clone() {
            text = text.child(rich(&p, cx));
        } else if let Some(body) = self.body.clone() {
            text = text.child(div().w_full().text_role(TextRole::Body, cx).text_color(p.fg_muted).child(body));
        }
        if let Some(detail) = self.detail.clone() {
            // A nested block: a fill one step up, no edge (docs/83 §1 rule 3).
            text = text.child(
                div()
                    .w_full()
                    .py(px(DETAIL_PAD_Y))
                    .px(px(DETAIL_PAD_X))
                    .rounded(px(R_ITEM))
                    .bg(p.surface_3)
                    .mono(TextRole::Micro, cx)
                    .text_color(p.fg_muted)
                    .child(detail),
            );
        }
        card = card.child(
            h_flex()
                .w_full()
                .items_start()
                .gap(px(CARD_GAP))
                .p(px(MODAL_PAD))
                .children(body_lead.map(|lead| div().flex_none().child(lead)))
                .child(text),
        );

        // The footer: secondary, then primary at the far right.
        let mut actions: Vec<AnyElement> = Vec::new();
        if let Some(label) = self.secondary.clone() {
            let mut b = button((id.clone(), "secondary"), label).size(ButtonSize::Md);
            if let Some(handler) = self.on_secondary.clone() {
                b = b.on_click(move |_, w, cx| handler(w, cx));
            }
            actions.push(b.into_any_element());
        }
        {
            let mut b = button((id.clone(), "primary"), self.primary.clone()).size(ButtonSize::Md);
            b = if self.danger { b.danger() } else { b.primary() };
            if let Some(handler) = self.on_primary.clone() {
                b = b.on_click(move |_, w, cx| handler(w, cx));
            }
            actions.push(b.into_any_element());
        }
        card = card.child(modal_footer(None, actions));

        modal_scrim(id, style.opacity, self.on_dismiss.clone(), card)
    }
}
