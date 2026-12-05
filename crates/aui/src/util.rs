//! Small helpers shared by the components: the pointer-over flag kept in the
//! window, keyed by element id, and element id building.
//!
//! The pointer flag is NOT how anything paints hover or press — that is the
//! one model, [`crate::interact::paint`]. It survives only where hover
//! drives behaviour rather than a tint: the single highlight a menu or the
//! palette shares between the pointer and the keys, a hover-opened
//! breakdown, the toast stack's fan (a layout spring), a dismiss timer that
//! holds while the pointer is over it.

use gpui::{App, ElementId, Entity, Window};

/// The layout helpers every component builds with — a row centred on the
/// cross axis (`h_flex`), a column (`v_flex`) — and the bounds hook
/// (`ElementExt::on_prepaint`). Re-exported so an app lays out its own
/// screens on aui alone and imports the kit only for the text input.
pub use gpui_kit::base::{h_flex, v_flex, ElementExt};

/// The pointer-over flag for one element. Lives in the window's element
/// state, so stateless (`RenderOnce`) components can read it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Interaction {
    /// The pointer is over the element.
    pub(crate) hovered: bool,
}

/// The interaction state for `id`, created on first use.
pub(crate) fn interaction(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Entity<Interaction> {
    let id: ElementId = id.into();
    window.use_keyed_state((id, "aui-interaction"), cx, |_, _| Interaction::default())
}

/// Reads the current flag without keeping the entity.
pub(crate) fn interaction_flags(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> (Entity<Interaction>, Interaction) {
    let state = interaction(id, window, cx);
    let flags = *state.read(cx);
    (state, flags)
}

/// Wires the pointer-over flag into a stateful element (behaviour only —
/// paint hover with [`crate::interact::paint`]).
pub(crate) trait TrackInteraction: gpui::StatefulInteractiveElement + gpui::InteractiveElement + Sized {
    /// Updates `state` on hover enter / leave.
    fn track_interaction(self, state: &Entity<Interaction>) -> Self {
        let hover = state.clone();
        self.on_hover(move |hovered, _, cx| {
            hover.update(cx, |s, cx| {
                if s.hovered != *hovered {
                    s.hovered = *hovered;
                    cx.notify();
                }
            })
        })
    }
}

impl<T: gpui::StatefulInteractiveElement + gpui::InteractiveElement + Sized> TrackInteraction for T {}

/// A click handler stored by a component builder.
pub(crate) type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

// ------------------------------------------------------- element id building

/// Appends `n`'s decimal digits to `buf` without the formatting machinery.
///
/// Element ids are rebuilt for every child on every frame, so the components
/// build them from a single `String` with a known capacity instead of going
/// through `format!`.
pub(crate) fn push_usize(buf: &mut String, n: usize) {
    // 20 digits is `usize::MAX` on a 64-bit target.
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut rest = n;
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    // Every byte written is an ASCII digit.
    buf.push_str(std::str::from_utf8(&digits[at..]).unwrap_or_default());
}

/// `parent` / `{prefix}{index}`: the id of an indexed child, built without a
/// `format!`. The name is the same string `format!("{prefix}{index}")` would
/// produce, so element state keyed by it is unchanged.
pub(crate) fn indexed_child(parent: &ElementId, prefix: &str, index: usize) -> ElementId {
    let mut name = String::with_capacity(prefix.len() + 4);
    name.push_str(prefix);
    push_usize(&mut name, index);
    (parent.clone(), gpui::SharedString::from(name)).into()
}

/// `parent` / `{prefix}{name}`: the id of a child keyed by a string of its
/// own (a row id, a chip id), built without a `format!`.
pub(crate) fn named_child(parent: &ElementId, prefix: &str, name: &str) -> ElementId {
    let mut key = String::with_capacity(prefix.len() + name.len());
    key.push_str(prefix);
    key.push_str(name);
    (parent.clone(), gpui::SharedString::from(key)).into()
}

/// A block that sits *in* a region — a code block, a table, a tool card:
/// a flat `fill` (one or two steps above the ground) inside a 1 px `line`
/// hairline, in both themes (docs/83 §1 rule 3: nothing nested casts a
/// shadow or carries an inset highlight).
pub(crate) fn raised_block<E: gpui::Styled>(el: E, p: &aui_tokens::Palette, fill: gpui::Hsla) -> E {
    el.border_1().border_color(p.line).bg(fill)
}

/// A block *in the transcript* — a tool, question or approval card, a code
/// block, a table: a flat `fill` with no border and no shadow (docs/83 §5).
/// In dark the fill is the object (`surface-2` on the `surface-1` ground).
/// The light ground is white and §2.2's `surface-2` is `#FAFAFA`, a step
/// the eye does not read, so light keeps the 1 px `line` hairline
/// (docs/83 §9, task 2.6). A card that needs the person adds its own
/// [`crate::transcript::attention_edge`] border on top of this.
pub(crate) fn flat_block<E: gpui::Styled>(el: E, p: &aui_tokens::Palette, fill: gpui::Hsla) -> E {
    if p.is_dark() { el.bg(fill) } else { el.border_1().border_color(p.line).bg(fill) }
}

/// The lit band of a raised block (a code block's header, a table's head):
/// v3's **Raised, lit** in dark; `light` in light.
pub(crate) fn raised_lit(p: &aui_tokens::Palette, light: gpui::Hsla) -> gpui::Hsla {
    if p.is_dark() { p.surface_4 } else { light }
}

/// Lock a scroll container's wheel to the axis it scrolls on, one axis per
/// gesture: gpui's opt-in `restrict_scroll_to_axis`.
///
/// Without it gpui moves a container that scrolls only vertically by a
/// wheel's HORIZONTAL delta whenever the vertical one is zero, and lets
/// both deltas of a diagonal gesture through. Owner 2026-10-21: "even moving
/// sideways on the trackpad causes the pane to slightly scroll up and
/// down" (the right pane's Markdown preview) — a sideways swipe (the pane's
/// Shift-swipe screens gesture without Shift) scrolled the content.
pub trait ScrollAxisLock: gpui::Styled + Sized {
    /// See the trait.
    fn scroll_axis_locked(mut self) -> Self {
        self.style().restrict_scroll_to_axis = Some(true);
        self
    }
}

impl<T: gpui::Styled> ScrollAxisLock for T {}

#[cfg(test)]
mod id_tests {
    use super::*;

    #[test]
    fn indexed_and_named_children_match_the_formatted_names() {
        let parent: ElementId = "p".into();
        assert_eq!(
            indexed_child(&parent, "row-", 12),
            (parent.clone(), gpui::SharedString::from(format!("row-{}", 12))).into()
        );
        assert_eq!(
            indexed_child(&parent, "li", 0),
            (parent.clone(), gpui::SharedString::from(format!("li{}", 0))).into()
        );
        assert_eq!(
            named_child(&parent, "chip-x-", "abc"),
            (parent.clone(), gpui::SharedString::from(format!("chip-x-{}", "abc"))).into()
        );
    }

    #[test]
    fn digits_round_trip() {
        for n in [0usize, 1, 9, 10, 99, 100, 1234, usize::MAX] {
            let mut buf = String::new();
            push_usize(&mut buf, n);
            assert_eq!(buf, n.to_string());
        }
    }

    mod axis_lock {
        use super::super::ScrollAxisLock;
        use gpui::{div, point, prelude::*, px, Context, ScrollDelta, ScrollHandle, ScrollEvent, TouchPhase, Window};

        struct Host {
            scroll: ScrollHandle,
            locked: bool,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let list = div().id("list").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(div().h(px(4000.0)).w_full());
                let list = if self.locked { list.scroll_axis_locked() } else { list };
                div().size_full().child(list)
            }
        }

        fn sideways(vc: &mut gpui::VisualTestContext, dx: f32, dy: f32) {
            vc.simulate_event(ScrollEvent {
                position: point(px(100.0), px(100.0)),
                delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            });
            vc.run_until_parked();
        }

        /// A sideways trackpad swipe must not move a vertical list.
        #[gpui::test]
        fn a_sideways_swipe_leaves_a_vertical_list_where_it_is(cx: &mut gpui::TestAppContext) {
            for locked in [false, true] {
                let scroll = ScrollHandle::new();
                let handle = scroll.clone();
                let (_view, vc) = cx.add_window_view(move |_, _| Host { scroll: handle, locked });
                vc.run_until_parked();
                sideways(vc, -60.0, 0.0);
                let moved = scroll.offset().y != px(0.0);
                // gpui's own default moves it — the defect — and the lock keeps it still.
                assert_eq!(moved, !locked, "locked {locked}: offset {:?}", scroll.offset());
            }
        }
    }
}
