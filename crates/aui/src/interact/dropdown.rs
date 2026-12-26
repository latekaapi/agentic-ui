//! [`Dropdown`]: the one menu panel. Fluid Functionalism's dropdown
//! (`registry/base/dropdown.tsx`, `registry/default/menu-item.tsx`) on our
//! radii, and the only way the library draws a menu — the sidebar's menus,
//! the Browse menus, the header and group menus, the composer's `+` menu and
//! pickers all build their rows here, so one change reaches every menu.
//!
//! - **Panel:** [`menu_panel`] — `overlay`, 1 px `line-strong`, radius 10,
//!   the one float shadow, 4 px padding; `Role::Menu` and its
//!   accessible name.
//! - **Rows:** [`MENU_ROW_H`] (28) tall, radius `R_MENU_ROW` (6), an
//!   optional 16 px icon on its own axis, labels at full strength, the
//!   icon muted until its row is lit; a second line (Caption, muted) for two-line rows;
//!   checked rows with the check; the current row of a single choice on
//!   `ov-selected`; danger rows red; disabled rows at 50 % and inert.
//! - **Highlight:** the one model ([`StatePaint`]) with the pointer's own
//!   refinement off: the pointer and the keys light ONE row — the row the
//!   pointer last moved over, or the keyboard's ([`Dropdown::highlighted`])
//!   after an arrow press — never two.
//! - **Separators:** 1 px `line-strong`, inset `MENU_SEPARATOR_INSET` (8)
//!   from the panel's sides, 4 px above and below. **Group labels:**
//!   Caption, muted, sentence case, [`MENU_ROW_H`] tall. **Shortcut hints:**
//!   Micro in `ink-4`, right-aligned.
//! - **Motion:** enter = opacity 0 → 1 and a 4 px slide toward the trigger
//!   over spring.fast's 80 ms; exit = back over spring.fast.exit's 60 ms
//!   ([`EnterExit::POPUP`]): the menu appearing, not its hover.
//!
//! The host keeps rendering a closing menu with `Dropdown::open``(false)`
//! until `dropdown_present` says the exit has finished.

use std::rc::Rc;

use aui_icons::{icon, IconName};
use aui_motion::{presence, EnterExit, PresenceStyle};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, IntoElement, Pixels, RenderOnce, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex, PresencePhase};

use super::paint::{PaintStates, StatePaint};
use super::{menu_panel, MENU_ROW_H, MENU_SEPARATOR_INSET, PANEL_PAD, R_MENU_ROW};
use crate::data::record_ax_label;

type HighlightHandler = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;
type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What sits at a row's right edge.
#[derive(Default)]
pub enum DropdownTrailing {
    /// Nothing.
    #[default]
    None,
    /// A value (Caption, muted): a count, "Soon", the current choice.
    Value(SharedString),
    /// A shortcut (Micro, muted): "⌘T".
    Keys(SharedString),
    /// The row opens a submenu: an optional value, then a chevron.
    Submenu(SharedString),
    /// The host's own element (a badge, a meter).
    Element(AnyElement),
}

/// One menu row. Build with [`DropdownItem::new`].
pub struct DropdownItem {
    label: SharedString,
    detail: Option<SharedString>,
    icon: Option<IconName>,
    leading: Option<AnyElement>,
    trailing: DropdownTrailing,
    checked: bool,
    current: bool,
    danger: bool,
    disabled: bool,
    wrap: bool,
    detail_lines: usize,
    on_select: Option<Handler>,
    /// A ✕ at the row's end that removes what the row names
    /// ([`DropdownItem::removable`]): its accessible label and handler.
    on_remove: Option<(SharedString, Handler)>,
}

impl DropdownItem {
    /// A row labelled `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            icon: None,
            leading: None,
            trailing: DropdownTrailing::None,
            checked: false,
            current: false,
            danger: false,
            disabled: false,
            wrap: false,
            detail_lines: 1,
            on_select: None,
            on_remove: None,
        }
    }

    /// The label wraps instead of truncating: a name that must be read
    /// whole (a model name the provider chose), in a panel with a ceiling.
    pub(crate) fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// The detail wraps to at most `lines` laid-out lines instead of
    /// truncating to one: a meaning whose caveat must be read whole.
    pub(crate) fn detail_lines(mut self, lines: usize) -> Self {
        self.detail_lines = lines.max(1);
        self
    }

    /// A second line under the label (Caption, muted): a two-line row.
    pub(crate) fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        let detail = detail.into();
        self.detail = (!detail.is_empty()).then_some(detail);
        self
    }

    /// A 16 px icon before the label, muted at rest, lit with the row.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The host's own leading element (a colour swatch, a mark), in the
    /// icon's slot.
    pub(crate) fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    /// What sits at the right edge.
    pub(crate) fn trailing(mut self, trailing: DropdownTrailing) -> Self {
        self.trailing = trailing;
        self
    }

    /// A shortcut at the right edge (Micro, muted).
    pub fn keys(self, keys: impl Into<SharedString>) -> Self {
        self.trailing(DropdownTrailing::Keys(keys.into()))
    }

    /// A value at the right edge (Caption, muted).
    pub(crate) fn value(self, value: impl Into<SharedString>) -> Self {
        self.trailing(DropdownTrailing::Value(value.into()))
    }

    /// A toggle that is on: foreground ink and the check mark at the right, at
    /// regular weight ( no bold in chrome).
    pub(crate) fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    /// The current row of a single choice: checked, and the `active`
    /// block sits under it.
    pub fn current(mut self, on: bool) -> Self {
        self.current = on;
        self.checked = on;
        self
    }

    /// A destructive row (red label).
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Greys the row to 50 % and makes it inert.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// What a click (or Enter on the highlighted row) does.
    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// A ✕ at the row's very end that removes what the row names (a
    /// recent page): shown on the lit row — the pointer's or the keys' —
    /// and invisible but still taking its room on the others, so nothing
    /// shifts as the pointer moves. A click on it removes and never
    /// selects. `label` is its accessible name ("Remove … from recent
    /// pages").
    pub(crate) fn removable(mut self, label: impl Into<SharedString>, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some((label.into(), Rc::new(f)));
        self
    }

    /// The accessibility role this row answers to.
    fn role(&self) -> gpui::Role {
        if self.current {
            gpui::Role::MenuItemRadio
        } else if self.checked {
            gpui::Role::MenuItemCheckBox
        } else {
            gpui::Role::MenuItem
        }
    }
}

/// One entry of a [`Dropdown`], in order.
pub enum DropdownEntry {
    /// A selectable row.
    Item(DropdownItem),
    /// FF's separator.
    Separator,
    /// FF's group label (Caption, muted, 28 tall).
    Label(SharedString),
    /// A host-drawn block inside the panel that is not a row (the account
    /// menu's identity line and usage cards): measured, never lit.
    Static(AnyElement),
}

impl From<DropdownItem> for DropdownEntry {
    fn from(item: DropdownItem) -> Self {
        DropdownEntry::Item(item)
    }
}

/// Which way the panel opens from its trigger: its 4 px enter slide comes
/// from the trigger's side (FF `--popup-enter-y`, following the resolved
/// side).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DropdownSide {
    /// Below the trigger (or at the pointer): slides down into place.
    #[default]
    Below,
    /// Above the trigger: slides up into place.
    Above,
    /// Beside its parent row (a submenu): no slide, fade only.
    Beside,
}

/// The menu panel. Build with [`dropdown`].
#[derive(IntoElement)]
pub struct Dropdown {
    id: ElementId,
    label: SharedString,
    width: Option<Pixels>,
    min_width: Option<Pixels>,
    entries: Vec<DropdownEntry>,
    open: bool,
    at_rest: bool,
    side: DropdownSide,
    highlighted: Option<usize>,
    on_highlight: Option<HighlightHandler>,
    on_backdrop: Option<Handler>,
    max_height: Option<Pixels>,
    focus: Option<gpui::FocusHandle>,
    row_px: Option<Pixels>,
}

/// A menu panel named `label` (its accessible name).
pub fn dropdown(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Dropdown {
    Dropdown {
        id: id.into(),
        label: label.into(),
        width: None,
        min_width: None,
        entries: Vec::new(),
        open: true,
        at_rest: false,
        side: DropdownSide::Below,
        highlighted: None,
        on_highlight: None,
        on_backdrop: None,
        max_height: None,
        focus: None,
        row_px: None,
    }
}

/// Whether a dropdown keyed `id` still needs drawing: open, or closed with
/// its 60 ms exit not yet finished. A host that closes a menu keeps
/// rendering it (with [`Dropdown::open`]`(false)`) while this is true.
pub(crate) fn dropdown_present(id: impl Into<ElementId>, open: bool, window: &mut Window, cx: &mut App) -> bool {
    let id: ElementId = id.into();
    open || exiting(presence((id, "presence"), open, EnterExit::POPUP, window, cx))
}

/// A closed menu still fading out. gpui-kit samples a presence that has
/// never been open as "exiting" from 0 for its first frames: progress, not
/// the phase, says whether anything is left to draw (a never-opened menu
/// drew itself into a deferred layer and broke cached views' frames).
fn exiting(sample: aui_motion::PresenceSample) -> bool {
    !matches!(sample.phase, PresencePhase::Absent) && sample.progress > 0.0
}

impl Dropdown {
    /// A fixed width (FF: 288; sidebar menus 240, submenus 224).
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// A minimum width (FF: the trigger's width); the panel otherwise sizes
    /// to its rows.
    pub fn min_width(mut self, width: impl Into<Pixels>) -> Self {
        self.min_width = Some(width.into());
        self
    }

    /// Caps the panel's height (FF: min(480, available)); rows scroll.
    pub(crate) fn max_height(mut self, height: impl Into<Pixels>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    /// The rows' side padding; the density's `item_px` when unset. The
    /// composer's pickers and caret menus use 10 (2.10).
    pub(crate) fn row_padding(mut self, padding: impl Into<Pixels>) -> Self {
        self.row_px = Some(padding.into());
        self
    }

    /// Adds one entry.
    pub fn entry(mut self, entry: impl Into<DropdownEntry>) -> Self {
        self.entries.push(entry.into());
        self
    }

    /// Adds entries.
    pub(crate) fn entries(mut self, entries: impl IntoIterator<Item = DropdownEntry>) -> Self {
        self.entries.extend(entries);
        self
    }

    /// Whether the menu is open; `false` plays the 60 ms exit (keep
    /// rendering while [`dropdown_present`] is true).
    pub(crate) fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Skips the enter: drawn at rest on its first frame (a static
    /// composition — the gallery, a capture — not a menu just opened).
    pub fn at_rest(mut self) -> Self {
        self.at_rest = true;
        self
    }

    /// Which side of its trigger it opens on (the enter slide's direction).
    pub(crate) fn side(mut self, side: DropdownSide) -> Self {
        self.side = side;
        self
    }

    /// The keyboard highlight: the row (entry index) the arrows are on.
    /// The pointer takes over when it moves over a row.
    pub fn highlighted(mut self, index: Option<usize>) -> Self {
        self.highlighted = index;
        self
    }

    /// Fires when the pointer moves the highlight (entry index): submenu
    /// triggers open on it, pickers follow it with their selection.
    pub(crate) fn on_highlight(mut self, f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_highlight = Some(Rc::new(f));
        self
    }

    /// The panel takes this focus when pressed, so a host's key context
    /// around it (Escape) reaches it. It must sit on the panel itself: the
    /// panel occludes, so an ancestor's hitbox never sees the press.
    pub(crate) fn track_focus(mut self, focus: &gpui::FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// A click on the panel itself (padding, a separator, a label): the
    /// click never reaches what is under the menu either way.
    pub(crate) fn on_backdrop(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_backdrop = Some(Rc::new(f));
        self
    }
}

/// The separator: 1 px `line-strong`, inset 8 from the panel's sides (the
/// panel's 4 px padding plus 4), 4 px above and below.
pub fn dropdown_separator(cx: &App) -> AnyElement {
    let metrics = cx.aui().metrics;
    div()
        .h(px(1.0))
        .mx(px(MENU_SEPARATOR_INSET - PANEL_PAD))
        .my(metrics.item_px / 2.0)
        .bg(cx.aui().colors.line_strong)
        .into_any_element()
}

/// A group label: Caption, muted, sentence case, [`MENU_ROW_H`] tall.
pub(crate) fn dropdown_label(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let metrics = cx.aui().metrics;
    div()
        .h(px(MENU_ROW_H))
        .px(metrics.item_px)
        .flex()
        .items_center()
        .text_role(TextRole::Caption, cx)
        .text_color(cx.aui().colors.fg_muted)
        .child(text.into())
        .into_any_element()
}

/// The height of a [`Dropdown`] with `rows` single-line rows, `separators`
/// separators and `labels` group labels: what a host sizing a window (an
/// overlay over a native page) needs before the first layout.
#[expect(dead_code)]
pub(crate) fn dropdown_height(rows: usize, separators: usize, labels: usize, cx: &App) -> Pixels {
    let metrics = cx.aui().metrics;
    // The panel's padding and its 1 px edge, above and below.
    let inset = px(2.0 * PANEL_PAD + 2.0);
    let separator = px(1.0) + metrics.item_px; // 1 px + 4 above + 4 below
    px(MENU_ROW_H) * (rows + labels) as f32 + separator * separators as f32 + inset
}

/// [`REMOVE_SIZE`] square, the ✕ glyph [`REMOVE_GLYPH`].
const REMOVE_SIZE: f32 = 18.0;
const REMOVE_GLYPH: f32 = 10.0;

/// A row's ✕ ([`DropdownItem::removable`]): its own press tint, a click that
/// stops at it, invisible (keeping its box) unless `shown`.
fn remove_button(id: ElementId, index: usize, label: SharedString, shown: bool, on_remove: Handler, cx: &App) -> AnyElement {
    let p = cx.aui().colors;
    record_ax_label(&label);
    div()
        .id(id)
        .debug_selector(move || format!("dropdown-remove-{index}"))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(REMOVE_SIZE))
        .rounded(px(R_MENU_ROW - 2.0))
        .when(!shown, |d| d.invisible())
        .paint_states(StatePaint::new(), cx)
        .text_color(p.fg_muted)
        .role(gpui::Role::Button)
        .aria_label(label)
        .cursor_pointer()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_remove(window, cx);
        })
        .child(icon(IconName::X).size(px(REMOVE_GLYPH)))
        .into_any_element()
}

/// One row's body: icon slot, label (+ detail), trailing.
fn row_body(item: DropdownItem, lit: bool, row_px: Option<Pixels>, cx: &App) -> (gpui::Div, Option<Handler>, gpui::Role, SharedString, bool) {
    let p = cx.aui().colors;
    let metrics = cx.aui().metrics;
    let on = lit && !item.disabled;
    // Every row that can be picked reads at full strength; the ground and the
    // tick say which is lit and which is chosen. Muted, a whole menu looked
    // switched off.
    let fg = if item.danger { p.danger } else { p.fg };
    let role = item.role();
    let label = item.label.clone();
    let disabled = item.disabled;
    let mut body = h_flex().w_full().items_center().px(row_px.unwrap_or(metrics.item_px)).gap(metrics.gap);
    body = match item.detail {
        Some(_) => body.min_h(px(MENU_ROW_H)).py(metrics.gap / 2.0),
        None => body.h(px(MENU_ROW_H)),
    };
    if let Some(leading) = item.leading {
        body = body.child(div().flex_none().size(metrics.icon).flex().items_center().justify_center().child(leading));
    } else if let Some(glyph) = item.icon {
        let tint = if item.danger { p.danger } else if on || item.checked { p.fg } else { p.fg_muted };
        body = body.child(icon(glyph).size(metrics.icon).color(tint).lit(on || item.checked));
    }
    let title = div()
        .min_w(px(0.0))
        .when(!item.wrap, |d| d.truncate())
        .text_role(TextRole::Body, cx)
        .text_color(fg)
        .child(item.label);
    let text = match item.detail {
        Some(detail) => v_flex()
            .flex_1()
            .min_w(px(0.0))
            .child(title)
            .child(
                div()
                    .min_w(px(0.0))
                    .when(item.detail_lines <= 1, |d| d.truncate())
                    .when(item.detail_lines > 1, |d| d.line_clamp(item.detail_lines))
                    .text_role(TextRole::Caption, cx)
                    .text_color(p.fg_muted)
                    .child(detail),
            ),
        None => v_flex().flex_1().min_w(px(0.0)).child(title),
    };
    body = body.child(text);
    body = match item.trailing {
        DropdownTrailing::None => body,
        DropdownTrailing::Value(text) => body.child(div().flex_none().text_role(TextRole::Body, cx).text_color(p.fg_muted).child(text)),
        // Shortcut hints: `t-micro` in `ink-4`, right-aligned.
        DropdownTrailing::Keys(keys) => body.child(div().flex_none().text_role(TextRole::Micro, cx).text_color(p.ink_4).child(keys)),
        // The library has no right chevron glyph: the menus' "›" (Caption).
        DropdownTrailing::Submenu(value) => {
            let text: SharedString = if value.is_empty() { "›".into() } else { format!("{value} ›").into() };
            body.child(div().flex_none().text_role(TextRole::Body, cx).text_color(if on { p.fg } else { p.fg_muted }).child(text))
        }
        DropdownTrailing::Element(element) => body.child(div().flex_none().child(element)),
    };
    if item.checked {
        body = body.child(icon(IconName::Check).size(metrics.icon).color(p.fg).lit(true));
    }
    let body = if disabled { body.opacity(0.5) } else { body };
    (body, item.on_select, role, label, disabled)
}

impl RenderOnce for Dropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        record_ax_label(&self.label);
        let timing = if self.at_rest { EnterExit { enter: std::time::Duration::ZERO, ..EnterExit::POPUP } } else { EnterExit::POPUP };
        let sample = presence((self.id.clone(), "presence"), self.open, timing, window, cx);
        let slide = match self.side {
            DropdownSide::Below => -(scale::SP_2),
            DropdownSide::Above => scale::SP_2,
            DropdownSide::Beside => 0.0,
        };
        let style = PresenceStyle::fade_rise(sample, slide);
        // The lit row: ONE row, the pointer's or the keyboard's. The pointer
        // takes over when it moves over a row; a new keyboard row takes it
        // back. Rows paint it through the one model with the pointer's own
        // refinement off, so the pointer and the arrows never light two.
        let lit = window.use_keyed_state((self.id.clone(), "lit"), cx, |_, _| (None::<usize>, None::<usize>));
        let (keys_seen, pointer) = *lit.read(cx);
        let pointer = if keys_seen != self.highlighted {
            lit.update(cx, |state, _| *state = (self.highlighted, None));
            None
        } else {
            pointer
        };
        let lit_now = pointer.or(self.highlighted);
        let mut list = v_flex().w_full();
        for (index, entry) in self.entries.into_iter().enumerate() {
            match entry {
                DropdownEntry::Item(mut item) => {
                    let current = item.current;
                    let remove = item.on_remove.take();
                    let (mut body, on_select, role, label, disabled) = row_body(item, lit_now == Some(index), self.row_px, cx);
                    if let Some((remove_label, on_remove)) = remove.filter(|_| !disabled) {
                        let shown = lit_now == Some(index);
                        body = body.child(remove_button(crate::util::indexed_child(&self.id, "remove", index), index, remove_label, shown, on_remove, cx));
                    }
                    let paint = StatePaint::new()
                        .pointer(false)
                        .highlighted(lit_now == Some(index))
                        .selected(current)
                        .disabled(disabled);
                    let mut row = div()
                        .id(crate::util::indexed_child(&self.id, "row", index))
                        .w_full()
                        .rounded(px(R_MENU_ROW))
                        .paint_states(paint, cx)
                        .role(role)
                        .aria_label(label.clone())
                        .child(body);
                    record_ax_label(&label);
                    if !disabled {
                        // The pointer report: a move over the row lights it
                        // (and tells the host, which opens submenus on it).
                        let state = lit.clone();
                        let report = self.on_highlight.clone();
                        row = row.cursor_pointer().on_mouse_move(move |_, window, cx| {
                            if state.read(cx).1 != Some(index) {
                                state.update(cx, |lit, cx| {
                                    lit.1 = Some(index);
                                    cx.notify();
                                });
                                if let Some(report) = report.as_ref() {
                                    report(Some(index), window, cx);
                                }
                            }
                        });
                        if let Some(on_select) = on_select {
                            row = row.on_click(move |_, window, cx| on_select(window, cx));
                        }
                    }
                    list = list.child(row);
                }
                DropdownEntry::Separator => list = list.child(dropdown_separator(cx)),
                DropdownEntry::Label(text) => list = list.child(dropdown_label(text, cx)),
                DropdownEntry::Static(element) => list = list.child(element),
            }
        }
        // The pointer leaving the rows hands the highlight back to the keys.
        let leave = lit.clone();
        let report = self.on_highlight.clone();
        let list = list.id((self.id.clone(), "rows")).on_hover(move |hovered, window, cx| {
            if !*hovered && leave.read(cx).1.is_some() {
                leave.update(cx, |lit, cx| {
                    lit.1 = None;
                    cx.notify();
                });
                if let Some(report) = report.as_ref() {
                    report(None, window, cx);
                }
            }
        });
        let backdrop = self.on_backdrop.clone();
        let mut panel = v_flex()
            .id((self.id.clone(), "panel"))
            .w_full()
            .role(gpui::Role::Menu)
            .aria_label(self.label.clone())
            .occlude()
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(f) = backdrop.as_ref() {
                    f(window, cx);
                }
            })
            .child(list);
        if let Some(focus) = self.focus.as_ref() {
            panel = panel.track_focus(focus);
        }
        if let Some(max) = self.max_height {
            panel = panel.max_h(max).overflow_y_scroll();
        }
        let mut root = div().relative().top(style.offset_y).opacity(style.opacity);
        root = match self.width {
            Some(width) => root.w(width),
            None => root,
        };
        if let Some(min) = self.min_width {
            root = root.min_w(min);
        }
        // Closed and exited: nothing (the host normally stops rendering).
        if !self.open && !exiting(sample) {
            return div().into_any_element();
        }
        root.child(menu_panel(panel, cx)).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One dropdown row carrying `detail`, its detail allowed `lines`
    /// lines, in a 320-wide column (the mode menu's).
    struct Probe {
        detail: SharedString,
        lines: usize,
    }

    impl gpui::Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().w(px(320.0)).child(
                div().debug_selector(|| "probe".into()).child(
                    dropdown("probe-menu", "Approval mode")
                        .open(true)
                        .at_rest()
                        .entry(DropdownItem::new("Read-only").detail(self.detail.clone()).detail_lines(self.lines)),
                ),
            )
        }
    }

    fn panel_height(detail: &str, lines: usize, cx: &mut gpui::TestAppContext) -> f32 {
        cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
        let detail = SharedString::from(detail.to_owned());
        let (_, vcx) = cx.add_window_view(move |_, _| Probe { detail, lines });
        vcx.run_until_parked();
        f32::from(vcx.debug_bounds("probe").expect("the panel is laid out").size.height)
    }

    /// A detail allowed two lines wraps onto the second instead of being
    /// cut at one: the caveat at its end stays readable.
    #[gpui::test]
    fn a_two_line_detail_wraps_where_a_one_line_detail_truncates(cx: &mut gpui::TestAppContext) {
        let long = "Reads files and searches; never edits or runs commands. MCP tools you always allowed still run.";
        let one = panel_height(long, 1, cx);
        let two = panel_height(long, 2, cx);
        assert!(two > one, "the second line is laid out: one line {one}, two lines {two}");
    }
}
