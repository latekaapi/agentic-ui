//! D6's Page screen (docs/43 §2.7; canvas v49 `D6Page`, `D6StatesPage`):
//! the session's one page. Its 44 px nav row (back, forward,
//! reload; the address on the Well; annotate, screenshot to the composer,
//! open in Browse), the page below. While the agent acts, one pill floats 16
//! above the page's foot; annotating outlines elements, pins numbered notes
//! and collects them in a panel 8 in from the bottom. The pill and the panel
//! take the app's theme (docs/83 §8 item 6); the pins stay dark in both, as
//! marks on the page, whose colours are its own. Over a native page every one of them
//! is an overlay window in the host; these draw the content.

use std::rc::Rc;
use aui_tokens::TextRole;

use aui_icons::{icon, provider_mark, IconName, Provider};
use aui_tokens::{scale, ActiveAui, AuiStyled, Palette};
use gpui::{div, prelude::*, px, relative, AnyElement, App, ClickEvent, ElementId, FontWeight, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::{icon_button, spinner};

/// The Page's nav row (owner 2026-10-21, canvas board `D6OneBar`; docs/83
/// §6): back, forward, reload, the address (with the Recent pages chevron),
/// annotate, screenshot, open in Browse. It is the Page's own row — the
/// column header's 44 incl. its line (owner 2026-11-27): in Sessions the
/// pane's title bar, which the host ends with the pane's controls.
pub const PAGE_NAV_H: f32 = scale::BAR_DEFAULT;
/// Under this pane width back / forward, Annotate, Screenshot, Send and Keep
/// leave the nav row (the address needs the room).
pub(crate) const PAGE_NAV_NARROW: f32 = 300.0;
/// Under this width Annotate, Screenshot, Send and Keep leave the nav row but
/// back and forward stay: a row that also ends in the pane's controls (the
/// pane's title bar, owner 2026-11-27) left the address "ex…" at the
/// default pane width with all four beside it. They move into the host's
/// page menu behind a `⋯` ([`PageNavExtras::page_menu`], docs/90 8.6:
/// Annotate is always reachable).
pub(crate) const PAGE_NAV_COMPACT: f32 = 400.0;

/// Whether a nav row `width` wide (what [`page_nav_row_with`] is given) is
/// compact: its Annotate, Screenshot, Send and Keep stand in the page menu.
pub fn page_nav_compact(width: f32) -> bool {
    width > 0.0 && width < PAGE_NAV_COMPACT
}

/// Whether a nav row `width` wide is narrow: back and forward leave, and
/// with a page menu Open in Browse moves into it behind the `⋯`.
pub fn page_nav_narrow(width: f32) -> bool {
    width > 0.0 && width < PAGE_NAV_NARROW
}

/// Where the address field starts in the bar, from the pane's left edge:
/// padding 6, then back, forward and reload (28 each, gap 2) — reload only
/// when the pane is narrow. The Recent pages menu hangs from here.
pub fn page_address_left(width: f32) -> f32 {
    if width > 0.0 && width < PAGE_NAV_NARROW {
        6.0 + 28.0 + 2.0
    } else {
        6.0 + 3.0 * 28.0 + 3.0 * 2.0
    }
}

/// The Recent pages menu's top: 2 px under the nav row.
pub const RECENT_MENU_TOP: f32 = PAGE_NAV_H + 2.0;

/// The Recent pages button at the address field's right end: 22 square,
/// r 4, the chevron 12 muted; hover 5 %, lit 9 % while the menu is open.
/// Its click is its own — it never starts editing the address.
pub fn recent_pages_chevron(id: impl Into<ElementId>, open: bool, on_click: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.aui().colors;
    crate::data::record_ax_label("Recent pages");
    div()
        .id(id.into())
        .size(px(22.0))
        .flex_none()
        .ml_auto()
        .mr(px(-6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .cursor_pointer()
        .role(gpui::Role::Button)
        .aria_label("Recent pages")
        .paint_states(StatePaint::new().selected(open), &p)
        .child(icon(IconName::ChevronDown).size(px(12.0)).color(p.fg_muted))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx)
        })
}

/// What a nav-row control asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNavAction {
    /// Back one page.
    Back,
    /// Forward one page.
    Forward,
    /// Reload.
    Reload,
    /// Edit the address.
    FocusAddress,
    /// Annotate on / off.
    Annotate,
    /// A screenshot of the page into the composer.
    Screenshot,
    /// Open the page in Browse.
    OpenInBrowse,
    /// Send the page to a session.
    SendPage,
    /// Keep this tab: a session's page becomes the person's.
    KeepTab,
    /// `⋯` under the compact width: open the host's page menu, which then
    /// carries the controls the row had no room for.
    More,
}

/// The nav row's optional controls, each shown only where the host says it
/// works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageNavExtras {
    /// "Send page to session".
    pub send_page: bool,
    /// "Keep this tab".
    pub keep_tab: bool,
    /// The host has a page menu ([`page_menu`]) the row's `⋯` opens: under
    /// [`PAGE_NAV_COMPACT`] Annotate, Screenshot, Send and Keep move there.
    pub page_menu: bool,
}

/// What a nav-row control (or its page-menu row) does.
pub(crate) type NavHandler = Rc<dyn Fn(PageNavAction, &mut Window, &mut App) + 'static>;

/// `https://localhost:3000/pricing?x=1` → (`localhost:3000`, `/pricing?x=1`).
/// A file has no host, and its whole path cuts off before the name: it reads
/// (`index.html`, ` in site`).
pub fn split_url(url: &str) -> (SharedString, SharedString) {
    if let Some(path) = url.strip_prefix("file://") {
        let path = path.split(['?', '#']).next().unwrap_or(path);
        let mut parts = path.trim_end_matches('/').rsplit('/').map(percent_decoded);
        if let Some(name) = parts.next().filter(|name| !name.is_empty()) {
            let folder = parts.next().filter(|folder| !folder.is_empty());
            return (name.into(), folder.map(|folder| format!(" in {folder}")).unwrap_or_default().into());
        }
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    match rest.find('/') {
        Some(i) => (rest[..i].to_string().into(), rest[i..].to_string().into()),
        None => (rest.to_string().into(), SharedString::default()),
    }
}

/// `My%20Site` → `My Site`; an escape that is not one stays as it is.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten();
        match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The address at rest (docs/43 §2.7): the Well, 28, r 6, a field border, padding
/// 0 8, gap 6 — lock 12 muted, the host 13.2 foreground, the path muted
/// (ellipsis). A click starts editing.
pub fn page_address(id: impl Into<ElementId>, url: &str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.aui().colors;
    let (host, path) = split_url(url);
    address_frame(id, cx)
        .role(gpui::Role::Button)
        .aria_label(format!("Address, {url}"))
        .cursor_pointer()
        .child(icon(IconName::Lock).size(px(12.0)).color(p.fg_muted))
        // Host and path ellipsis together, so a chevron after them keeps
        // its place at any width.
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .child(gpui::StyledText::new(format!("{host}{path}")).with_highlights([(0..host.len(), gpui::HighlightStyle { color: Some(p.fg), ..Default::default() }), (host.len()..host.len() + path.len(), gpui::HighlightStyle { color: Some(p.fg_muted), ..Default::default() })])),
        )
}

/// The address's frame, for the host's editing input to sit in. A press on
/// it is the address's own, at rest as while editing: it marks the press as
/// a text control's (`GlobalState::suppress_text_selection`), so a window
/// drag region behind a title bar ([`crate::shell::drag_region`]) never
/// moves the window from it.
pub fn address_frame(id: impl Into<ElementId>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.aui().colors;
    h_flex()
        .id(id.into())
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
            if cx.has_global::<gpui_kit::base::GlobalState>() {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
            }
        })
        .flex_1()
        .min_w(px(0.0))
        .h(px(28.0))
        .px(px(8.0))
        .gap(px(6.0))
        .items_center()
        .rounded(px(6.0))
        .bg(p.well)
        .border_1()
        .border_color(p.line)
        .whitespace_nowrap()
        .font_family(scale::FONT_UI)
        .role_size(TextRole::Body, cx)
}

/// A nav button that cannot act: the glyph faint at 60 %.
fn dead_button(id: ElementId, glyph: IconName, label: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.aui().colors;
    crate::data::record_ax_label(label);
    div()
        .id(id)
        .size(px(28.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.6)
        .role(gpui::Role::Button)
        .aria_label(label)
        .child(icon(glyph).size(px(14.0)).color(p.ink_4))
}

/// The Page's nav row, its [`PAGE_NAV_H`] sub-header (padding 0 6, gap 2).
/// `address` is the host's slot — [`page_address`] at rest, the editing
/// input in an [`address_frame`].
#[allow(clippy::too_many_arguments)]
pub fn page_nav_row(
    id: impl Into<ElementId>,
    address: AnyElement,
    can_back: bool,
    can_forward: bool,
    annotating: bool,
    width: f32,
    loading: Option<f32>,
    on_action: impl Fn(PageNavAction, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    page_nav_row_with(id, address, can_back, can_forward, annotating, width, loading, PageNavExtras::default(), on_action, cx)
}

/// [`page_nav_row`] with its optional controls: Send page and Keep this tab
/// sit between Screenshot and Open in Browse when `extras` offers them.
#[allow(clippy::too_many_arguments)]
pub fn page_nav_row_with(
    id: impl Into<ElementId>,
    address: AnyElement,
    can_back: bool,
    can_forward: bool,
    annotating: bool,
    width: f32,
    loading: Option<f32>,
    extras: PageNavExtras,
    on_action: impl Fn(PageNavAction, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.aui().colors;
    let id: ElementId = id.into();
    let on: NavHandler = Rc::new(on_action);
    let button = |key: &'static str, glyph: IconName, label: &'static str, action: PageNavAction| {
        let on = on.clone();
        icon_button((id.clone(), key), glyph).ghost().accessibility_label(label).on_click(move |_, w, cx| on(action, w, cx))
    };
    let narrow = width > 0.0 && width < PAGE_NAV_NARROW;
    let compact = page_nav_compact(width);
    let mut row = crate::workbench::pane_subheader(cx).id(id.clone()).relative().px(px(6.0)).gap(px(2.0));
    if !narrow {
        row = row
            .child(if can_back { button("back", IconName::ArrowLeft, "Back", PageNavAction::Back).into_any_element() } else { dead_button((id.clone(), "back").into(), IconName::ArrowLeft, "Back", cx).into_any_element() })
            .child(if can_forward {
                button("forward", IconName::ArrowRight, "Forward", PageNavAction::Forward).into_any_element()
            } else {
                dead_button((id.clone(), "forward").into(), IconName::ArrowRight, "Forward", cx).into_any_element()
            });
    }
    row = row.child(button("reload", IconName::Refresh, "Reload", PageNavAction::Reload)).child(address);
    // Under [`PAGE_NAV_COMPACT`] Annotate, Screenshot, Send and Keep leave
    // the row (under [`PAGE_NAV_NARROW`] back and forward too): beside them
    // the address had room for "ex…". They move into the host's page menu
    // behind a `⋯` (docs/90 8.6, F-049: at the default pane width a person
    // never saw Annotate). A host with no page menu (the gallery's frozen
    // rows) has nowhere to put them.
    if !compact {
        row = row
            .child({
                let on = on.clone();
                icon_button((id.clone(), "annotate"), IconName::MapPin).ghost().toggled(annotating).accessibility_label("Annotate").on_click(move |_, w, cx| on(PageNavAction::Annotate, w, cx))
            })
            .child(button("shot", IconName::Camera, "Screenshot to the composer", PageNavAction::Screenshot))
            .when(extras.send_page, |row| row.child(button("send", IconName::MessagePlus, "Send page to session", PageNavAction::SendPage)))
            .when(extras.keep_tab, |row| row.child(button("keep", IconName::Pin, "Keep this tab", PageNavAction::KeepTab)));
    } else if extras.page_menu && !narrow {
        row = row.child(button("more", IconName::Dots, "More page actions", PageNavAction::More));
    }
    // Under [`PAGE_NAV_NARROW`] the `⋯` stands where Open in Browse stood,
    // and Open in Browse joins the menu: the address keeps the room it had.
    if narrow && extras.page_menu {
        row = row.child(button("more", IconName::Dots, "More page actions", PageNavAction::More));
    } else {
        row = row.child(button("browse", IconName::External, "Open in Browse", PageNavAction::OpenInBrowse));
    }
    if let Some(progress) = loading {
        // A 2 px muted bar grows under the address while the page loads.
        row = row.child(div().absolute().left(px(0.0)).bottom(px(0.0)).h(px(2.0)).w(relative(progress.clamp(0.0, 1.0))).bg(p.fg_muted));
    }
    row
}

// ─────────────────────────────────────────────────────────────── over the page

/// The agent pill (docs/43 §2.7): Floating (`overlay`, a `line-strong` border +
/// the float shadow, full radius), 32 tall, padding 0 14 / 0 10, gap 8 — the
/// provider mark 16, the action 13.2, a 12 px spinner. In the app's theme (it
/// was dark in both until docs/83 §8 item 6: light renders light everywhere);
/// centre it 16 above the page's foot.
pub fn agent_pill(id: impl Into<ElementId>, provider: Provider, text: impl Into<SharedString>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let d = cx.aui().colors;
    let id: ElementId = id.into();
    let text: SharedString = text.into();
    let ring = (d.fg_muted.alpha(0.35), d.fg_muted);
    h_flex()
        .id(id.clone())
        .role(gpui::Role::Status)
        .aria_label(text.clone())
        .h(px(32.0))
        .flex_none()
        .pl(px(10.0))
        .pr(px(14.0))
        .gap(px(8.0))
        .items_center()
        .rounded_full()
        .bg(d.overlay)
        .border_1()
        .border_color(d.line_strong)
        .shadow(d.floating_shadow())
        .font_family(scale::FONT_UI)
        .role_size(TextRole::Body, cx)
        .text_color(d.fg)
        .whitespace_nowrap()
        .child(provider_mark(provider).size(px(16.0)))
        .child(text)
        .child(spinner((id, "spin")).size(px(12.0)).colors(ring.0, ring.1))
}

/// The hovered element while annotating: 1.5 px `annotate` blue, r 4, a 6 %
/// fill. Drawn over the web page, which has no theme, so the token is the
/// same in both palettes.
pub fn annotate_outline(width: f32, height: f32) -> gpui::Div {
    let blue = aui_tokens::dark().annotate;
    div().w(px(width)).h(px(height)).rounded(px(4.0)).border(px(1.5)).border_color(blue).bg(blue.alpha(0.06))
}

/// A pinned note's marker: a 20 px `annotate-pin` circle, 11 / 600 in
/// `paper`, a 2 px `paper` ring. On the web page, so one palette serves both
/// themes.
pub fn annotate_pin(index: usize, cx: &App) -> gpui::Div {
    let p = aui_tokens::dark();
    div()
        .size(px(24.0))
        .flex_none()
        .rounded_full()
        .bg(p.paper)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(20.0))
                .rounded_full()
                .bg(p.annotate_pin)
                .flex()
                .items_center()
                .justify_center()
                .font_family(scale::FONT_UI)
                .role_size(TextRole::Micro, cx)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.paper)
                .child(index.to_string()),
        )
}

/// One pinned note in the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct PageNote {
    /// The pin's number.
    pub index: usize,
    /// The element's selector (`button.choose`).
    pub selector: SharedString,
    /// What the person wrote.
    pub note: SharedString,
}

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The notes panel (docs/43 §2.7): Floating r 10, padding 6, 8 in from the
/// page's bottom and sides; rows 13.2 (number cap 18 at 9 %, selector mono
/// 12.1 muted, the note); a footer over a rule: "Click an element to pin a
/// note" faint, Clear, **Send N to <agent>**. In the app's theme, like the
/// agent pill.
#[allow(clippy::too_many_arguments)]
pub fn notes_panel(
    id: impl Into<ElementId>,
    notes: &[PageNote],
    agent: &str,
    on_clear: Option<Click>,
    on_send: Option<Click>,
    compact: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    notes_panel_with(id, notes, agent, on_clear, on_send, None, compact, cx)
}

/// What a notes-panel row does when clicked: it gets the row's position.
pub type NotePick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// [`notes_panel`] whose rows answer a click (docs/90 8.6, F-049: a tray
/// row did nothing): `on_pick` gets the row's position, and the host
/// selects that pin, scrolls the page to it and opens its note.
#[allow(clippy::too_many_arguments)]
pub fn notes_panel_with(
    id: impl Into<ElementId>,
    notes: &[PageNote],
    agent: &str,
    on_clear: Option<Click>,
    on_send: Option<Click>,
    on_pick: Option<NotePick>,
    compact: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let d: Palette = cx.aui().colors;
    let id: ElementId = id.into();
    let row_key = SharedString::from(format!("{id}-note"));
    let rows = notes.iter().enumerate().map(|(position, n)| {
        let label = if n.note.is_empty() { format!("Note {}: {}", n.index, n.selector) } else { format!("Note {}: {}", n.index, n.note) };
        h_flex()
            .id(ElementId::NamedInteger(row_key.clone(), position as u64))
            .when_some(on_pick.clone(), |row, pick| {
                crate::data::record_ax_label(&label);
                row.role(gpui::Role::Button)
                    .aria_label(label.clone())
                    .paint_states(StatePaint::new(), &d)
                    .on_click(move |_, w, cx| pick(position, w, cx))
            })
            .gap(px(8.0))
            .px(px(6.0))
            .py(px(6.0))
            .items_start()
            .rounded(px(6.0))
            .role_size(TextRole::Body, cx)
            .line_height(px(18.0))
            .child(
                div()
                    .size(px(18.0))
                    .flex_none()
                    .rounded_full()
                    .bg(d.selected_overlay())
                    .flex()
                    .items_center()
                    .justify_center()
                    .role_size(TextRole::Micro, cx)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(n.index.to_string()),
            )
            .child(
                v_flex()
                    .min_w(px(0.0))
                    .child(div().font_family(scale::FONT_MONO).role_size(TextRole::Caption, cx).text_color(d.fg_muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(n.selector.clone()))
                    .child(div().text_color(d.fg).child(n.note.clone())),
            )
    });
    let clear = h_flex()
        .id((id.clone(), "clear"))
        .role(gpui::Role::Button)
        .aria_label("Clear")
        .cursor_pointer()
        .h(px(28.0))
        .px(px(10.0))
        .items_center()
        .rounded(px(6.0))
        .paint_states(StatePaint::new().ink(d.fg_muted, d.fg), &d)
        .child("Clear")
        .when_some(on_clear, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)));
    // `compact` (a narrow page): "Send N" and no hint, so the footer fits
    // (live 2026-10-19: "Send 1 to Claude Code" ran off a 264 px panel).
    let label = if compact { format!("Send {}", notes.len()) } else { format!("Send {} to {agent}", notes.len()) };
    let send = h_flex()
        .id((id.clone(), "send"))
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .cursor_pointer()
        .h(px(28.0))
        .px(px(12.0))
        .items_center()
        .rounded(px(6.0))
        .bg(d.accent)
        .text_color(d.bg)
        .font_weight(FontWeight::SEMIBOLD)
        .when(notes.is_empty(), |b| b.opacity(0.45))
        .child(label)
        .when_some(on_send.filter(|_| !notes.is_empty()), |b, f| b.on_click(move |e, w, cx| f(e, w, cx)));
    v_flex()
        .id(id)
        .role(gpui::Role::Dialog)
        .aria_label("Notes on the page")
        .w_full()
        .p(px(6.0))
        .rounded(px(10.0))
        .bg(d.overlay)
        .border_1()
        .border_color(d.line_strong)
        .shadow(d.floating_shadow())
        .font_family(scale::FONT_UI)
        .role_size(TextRole::Body, cx)
        .text_color(d.fg)
        .children(rows)
        .child(
            h_flex()
                .mt(px(4.0))
                .pt(px(6.0))
                .px(px(4.0))
                .pb(px(2.0))
                .gap(px(6.0))
                .items_center()
                .border_t_1()
                .border_color(d.line)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(d.ink_4)
                        .when(!compact, |d| d.child("Click an element to pin a note")),
                )
                .child(clear)
                .child(send),
        )
}

// ─────────────────────────────────────────────────────────────── states

/// No page yet (docs/43 §2.7): the state block over a 32 px address field
/// "Search or enter an address" (the host's input in a Well frame).
pub fn no_page_state(id: impl Into<ElementId>, field: impl IntoElement, agent: &str) -> gpui::Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(14.0))
        .px(px(24.0))
        .child(
            div().h(px(180.0)).w_full().child(
                super::pane::state_block(id, IconName::Globe, "No page yet")
                    .line(format!("When {agent} opens a page for this session, it shows here. Or type an address.")),
            ),
        )
        .child(div().w_full().max_w(px(320.0)).child(field))
}

/// The address field of [`no_page_state`]: 32 tall on the Well with a field border.
pub fn address_field_frame(focused: bool, cx: &App) -> gpui::Div {
    let p = cx.aui().colors;
    h_flex()
        .w_full()
        .h(px(32.0))
        .px(px(10.0))
        .gap(px(8.0))
        .items_center()
        .rounded(px(6.0))
        .bg(p.well)
        .border_1()
        .border_color(super::pane::field_border(focused, cx))
        .font_family(scale::FONT_UI)
        .role_size(TextRole::Body, cx)
        .child(icon(IconName::Search).size(px(14.0)).color(p.fg_muted))
}

/// Couldn't load (docs/43 §2.7): Baaz's own page on the sheet — "This page
/// couldn’t load", the reason with the host in mono, a secondary Try again.
pub fn page_error_state(id: impl Into<ElementId>, host: &str, reason: &str, on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> super::pane::StateBlock {
    let id: ElementId = id.into();
    let p = cx.aui().colors;
    super::pane::state_block(id.clone(), IconName::Globe, "This page couldn’t load")
        .line_with(
            div()
                .child(div().font_family(scale::FONT_MONO).text_color(p.fg).child(host.to_string()))
                .child(reason.to_string()),
        )
        .action(super::pane::secondary_action((id, "retry"), "Try again", Some(IconName::Refresh), cx).on_click(on_retry))
}

/// What a Recent pages row does when picked: it gets the row's index.
pub type RecentSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The Recent pages menu's "Close page" handler.
pub type RecentClose = Rc<dyn Fn(&mut Window, &mut App)>;

/// One row of the Recent pages menu.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentRow {
    /// What the row says: the page's title, or its host and path when it had none.
    pub(crate) title: SharedString,
    /// The host, muted at the right (hidden under [`PAGE_NAV_NARROW`]).
    pub(crate) host: SharedString,
    /// The page on screen: checked.
    pub(crate) current: bool,
}

impl RecentRow {
    /// A row for `url` titled `title`, current when it is the page on screen.
    pub fn new(url: &str, title: &str, current: bool) -> Self {
        let (host, path) = split_url(url);
        let title = if title.trim().is_empty() { format!("{host}{path}") } else { title.trim().to_string() };
        RecentRow { title: title.into(), host: host.to_string().into(), current }
    }
}

/// The Recent pages menu under the Page row's title (owner 2026-10-18,
/// canvas v50 `D6PageRecent`): the app's one dropdown, a "Recent pages"
/// label, then one row per address, newest first; the page on screen is
/// checked. Width = pane − 12, at most 320. `on_select` gets the row index.
///
/// Owner 2026-11-28: each row's ✕ (on the lit row) takes the address off
/// the list — `on_remove` gets its index; the host closes the page when it
/// is the one on screen — and a "Close page" row under a separator closes
/// the session's page (`on_close`).
pub fn recent_pages_menu(
    id: impl Into<ElementId>,
    rows: &[RecentRow],
    pane_width: f32,
    on_select: RecentSelect,
    on_remove: RecentSelect,
    on_close: RecentClose,
) -> crate::interact::Dropdown {
    page_menu(id, None, rows, pane_width, on_select, on_remove, on_close)
}

/// The page menu's controls the nav row had no room for (docs/90 8.6):
/// under [`PAGE_NAV_COMPACT`] Annotate and Screenshot (and Send page / Keep
/// this tab where the host offers them) stand here, above Recent pages.
#[derive(Clone)]
pub struct PageMenuTools {
    /// Annotate mode is on: its row is checked.
    pub annotating: bool,
    /// Which optional controls the host offers.
    pub extras: PageNavExtras,
    /// The row is narrow ([`page_nav_narrow`]): Open in Browse is here too.
    pub open_in_browse: bool,
    /// What a row does: the same action its nav-row button raises.
    pub on_action: NavHandler,
}

/// The Page's menu (the Recent pages chevron and, under the compact width,
/// the nav row's `⋯` open it): `tools` first when given, then Recent pages
/// (when there are any), then "Close page". See [`recent_pages_menu`].
pub fn page_menu(
    id: impl Into<ElementId>,
    tools: Option<PageMenuTools>,
    rows: &[RecentRow],
    pane_width: f32,
    on_select: RecentSelect,
    on_remove: RecentSelect,
    on_close: RecentClose,
) -> crate::interact::Dropdown {
    use crate::interact::{dropdown, DropdownEntry, DropdownItem, DropdownTrailing};
    let narrow = pane_width < PAGE_NAV_NARROW;
    let mut menu = dropdown(id, if tools.is_some() { "Page" } else { "Recent pages" }).width(px(recent_menu_width(pane_width)));
    let label_recent = tools.is_none() || !rows.is_empty();
    if let Some(tools) = tools {
        let item = |label: &'static str, glyph: IconName, action: PageNavAction| {
            let on = tools.on_action.clone();
            DropdownItem::new(label).icon(glyph).on_select(move |w, cx| on(action, w, cx))
        };
        menu = menu
            .entry(item("Annotate", IconName::MapPin, PageNavAction::Annotate).checked(tools.annotating))
            .entry(item("Screenshot to the composer", IconName::Camera, PageNavAction::Screenshot));
        if tools.extras.send_page {
            menu = menu.entry(item("Send page to session", IconName::MessagePlus, PageNavAction::SendPage));
        }
        if tools.extras.keep_tab {
            menu = menu.entry(item("Keep this tab", IconName::Pin, PageNavAction::KeepTab));
        }
        if tools.open_in_browse {
            menu = menu.entry(item("Open in Browse", IconName::External, PageNavAction::OpenInBrowse));
        }
        if !rows.is_empty() {
            menu = menu.entry(DropdownEntry::Separator);
        }
    }
    if label_recent {
        menu = menu.entry(DropdownEntry::Label("Recent pages".into()));
    }
    for (i, row) in rows.iter().enumerate() {
        let pick = on_select.clone();
        let remove = on_remove.clone();
        let mut item = DropdownItem::new(row.title.clone())
            .checked(row.current)
            .on_select(move |w, cx| pick(i, w, cx))
            .removable(format!("Remove {} from recent pages", row.title), move |w, cx| remove(i, w, cx));
        if !narrow {
            item = item.trailing(DropdownTrailing::Value(row.host.clone()));
        }
        menu = menu.entry(item);
    }
    menu.entry(DropdownEntry::Separator)
        .entry(DropdownItem::new("Close page").icon(IconName::X).on_select(move |w, cx| on_close(w, cx)))
}

/// The Recent pages menu's width for a pane `pane_width` wide.
pub fn recent_menu_width(pane_width: f32) -> f32 {
    (pane_width - 12.0).min(320.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_split_into_host_and_path() {
        assert_eq!(split_url("http://localhost:3000/pricing"), ("localhost:3000".into(), "/pricing".into()));
        assert_eq!(split_url("https://example.com"), ("example.com".into(), "".into()));
        assert_eq!(split_url("example.com/a?b=1"), ("example.com".into(), "/a?b=1".into()));
        assert_eq!(split_url("file:///Users/me/My%20Site/a%20100%.html#top"), ("a 100%.html".into(), " in My Site".into()));
        assert_eq!(split_url("file:///a.html"), ("a.html".into(), "".into()));
    }

    mod recent_menu {
        use super::super::{recent_pages_menu, RecentRow};
        use gpui::{div, prelude::*, px, Context, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        type Log = Rc<RefCell<Vec<String>>>;

        struct Host {
            log: Log,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let rows = [RecentRow::new("https://a.example/x", "A page", true), RecentRow::new("https://b.example/y", "B page", false)];
                let (pick, remove, close) = (self.log.clone(), self.log.clone(), self.log.clone());
                div().w(px(400.0)).h(px(300.0)).child(
                    recent_pages_menu(
                        "recent",
                        &rows,
                        400.0,
                        Rc::new(move |i, _, _| pick.borrow_mut().push(format!("open {i}"))),
                        Rc::new(move |i, _, _| remove.borrow_mut().push(format!("remove {i}"))),
                        Rc::new(move |_, _| close.borrow_mut().push("close".into())),
                    )
                    .at_rest(),
                )
            }
        }

        /// Owner 2026-11-28: the lit row's ✕ removes that address and never
        /// opens it; "Close page" closes the page.
        #[gpui::test]
        fn the_x_removes_and_close_page_closes(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let log: Log = Rc::default();
            let l = log.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Host { log: l });
            vc.run_until_parked();
            // Rows sit under the panel's 4 px pad and the 28 px label (entry
            // 0), 28 each: row B is entry 2, at y 60..88. The pointer lights
            // it, which shows its ✕ (an unlit row's keeps its box, unseen).
            vc.simulate_mouse_move(gpui::point(px(100.0), px(74.0)), None, Default::default());
            vc.run_until_parked();
            let second = vc.debug_bounds("dropdown-remove-2").expect("row B's ✕ is laid out");
            assert!(second.top() >= px(60.0) && second.bottom() <= px(88.0), "inside row B: {second:?}");
            vc.simulate_click(second.center(), Default::default());
            vc.run_until_parked();
            assert_eq!(*log.borrow(), ["remove 1"], "the ✕ removes and does not open the row");
            // The row itself still opens.
            vc.simulate_click(gpui::point(px(100.0), px(46.0)), Default::default());
            vc.run_until_parked();
            assert_eq!(log.borrow().last().map(String::as_str), Some("open 0"));
            // "Close page": the last row, under the separator, below row 1.
            vc.simulate_click(gpui::point(px(100.0), second.center().y + px(28.0 + 9.0)), Default::default());
            vc.run_until_parked();
            assert_eq!(log.borrow().last().map(String::as_str), Some("close"));
        }
    }

    mod one_bar {
        use super::super::{page_address, recent_pages_chevron};
        use gpui::{div, point, prelude::*, px, Context, Window};
        use std::cell::Cell;
        use std::rc::Rc;

        struct Host {
            edits: Rc<Cell<u32>>,
            menus: Rc<Cell<u32>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let (edits, menus) = (self.edits.clone(), self.menus.clone());
                div().w(px(300.0)).child(
                    page_address("addr", "https://example.com/pricing", cx)
                        .on_click(move |_, _, _| edits.set(edits.get() + 1))
                        .child(recent_pages_chevron("recent", false, move |_, _| menus.set(menus.get() + 1), cx)),
                )
            }
        }

        /// Owner 2026-10-21 (one bar): Recent pages moved into the address
        /// field. Its chevron opens the menu and never starts an edit; the
        /// rest of the field still does.
        #[gpui::test]
        fn the_chevron_opens_the_menu_without_editing_the_address(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let (edits, menus) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
            let (e, m) = (edits.clone(), menus.clone());
            let (_view, vc) = cx.add_window_view(move |_, _| Host { edits: e, menus: m });
            vc.run_until_parked();
            // The chevron sits at the field's right end (300 wide, 22 square, 6 into the padding).
            vc.simulate_click(point(px(300.0 - 13.0), px(14.0)), Default::default());
            vc.run_until_parked();
            assert_eq!((menus.get(), edits.get()), (1, 0), "the chevron opens the menu only");
            vc.simulate_click(point(px(60.0), px(14.0)), Default::default());
            vc.run_until_parked();
            assert_eq!((menus.get(), edits.get()), (1, 1), "the address text starts an edit");
        }
    }

    /// docs/90 8.6, F-049 part 1: Annotate is always reachable. At 380 pt
    /// (a ~480 pt pane less its controls) the row's tools move behind a
    /// `⋯` that opens the host's page menu, whose first row is Annotate.
    mod compact {
        use super::super::{page_menu, page_nav_row_with, PageMenuTools, PageNavAction, PageNavExtras, RecentRow};
        use gpui::{div, point, prelude::*, px, Context, IntoElement, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        type Log = Rc<RefCell<Vec<PageNavAction>>>;

        struct Row {
            log: Log,
            page_menu: bool,
        }

        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let log = self.log.clone();
                let extras = PageNavExtras { page_menu: self.page_menu, ..Default::default() };
                div().w(px(380.0)).child(page_nav_row_with("nav", div().flex_1().into_any_element(), true, true, false, 380.0, None, extras, move |a, _, _| log.borrow_mut().push(a), cx))
            }
        }

        fn clicks(cx: &mut gpui::TestAppContext, page_menu: bool, xs: &[f32]) -> Vec<PageNavAction> {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let log: Log = Rc::default();
            let l = log.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Row { log: l, page_menu });
            vc.run_until_parked();
            for x in xs {
                vc.simulate_click(point(px(*x), px(super::super::PAGE_NAV_H / 2.0)), Default::default());
                vc.run_until_parked();
            }
            let out = log.borrow().clone();
            out
        }

        // From the right: padding 6, Open in Browse 28, gap 2, then the
        // next button's 28.
        const LAST_BUT_ONE: f32 = 380.0 - 6.0 - 28.0 - 2.0 - 14.0;

        #[gpui::test]
        fn at_380_the_tools_stand_behind_more(cx: &mut gpui::TestAppContext) {
            assert!(super::super::page_nav_compact(380.0));
            assert_eq!(clicks(cx, true, &[LAST_BUT_ONE]), [PageNavAction::More]);
        }

        /// At 280 the `⋯` takes Open in Browse's seat (and its action moves
        /// into the menu), so the address keeps the room it had.
        #[gpui::test]
        fn at_280_more_stands_where_open_in_browse_stood(cx: &mut gpui::TestAppContext) {
            assert!(super::super::page_nav_narrow(280.0) && !super::super::page_nav_narrow(380.0));
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let log: Log = Rc::default();
            let l = log.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Narrow { log: l });
            vc.run_until_parked();
            vc.simulate_click(point(px(280.0 - 6.0 - 14.0), px(super::super::PAGE_NAV_H / 2.0)), Default::default());
            vc.run_until_parked();
            assert_eq!(*log.borrow(), [PageNavAction::More]);
        }

        struct Narrow {
            log: Log,
        }

        impl Render for Narrow {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let log = self.log.clone();
                let extras = PageNavExtras { page_menu: true, ..Default::default() };
                div().w(px(280.0)).child(page_nav_row_with("nav", div().flex_1().into_any_element(), true, true, false, 280.0, None, extras, move |a, _, _| log.borrow_mut().push(a), cx))
            }
        }

        #[gpui::test]
        fn at_380_with_no_page_menu_nothing_stands_there(cx: &mut gpui::TestAppContext) {
            assert!(clicks(cx, false, &[LAST_BUT_ONE]).is_empty());
        }

        struct Menu {
            log: Log,
        }

        impl Render for Menu {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let log = self.log.clone();
                let tools = PageMenuTools { annotating: false, extras: PageNavExtras { send_page: true, ..Default::default() }, open_in_browse: false, on_action: Rc::new(move |a, _, _| log.borrow_mut().push(a)) };
                let rows = [RecentRow::new("https://a.example/x", "A page", true)];
                div().w(px(400.0)).h(px(400.0)).child(page_menu("menu", Some(tools), &rows, 400.0, Rc::new(|_, _, _| {}), Rc::new(|_, _, _| {}), Rc::new(|_, _| {})).at_rest())
            }
        }

        /// The page menu leads with the tools: Annotate, Screenshot, Send.
        #[gpui::test]
        fn the_page_menu_leads_with_annotate(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let log: Log = Rc::default();
            let l = log.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Menu { log: l });
            vc.run_until_parked();
            // Rows 28 each under the panel's 4 px pad, no label above them.
            for y in [18.0, 46.0, 74.0] {
                vc.simulate_click(point(px(100.0), px(y)), Default::default());
                vc.run_until_parked();
            }
            assert_eq!(*log.borrow(), [PageNavAction::Annotate, PageNavAction::Screenshot, PageNavAction::SendPage]);
        }
    }


    /// docs/90 8.6, F-049 part 3: a notes-tray row answers a click with its
    /// position (it was a plain row that did nothing).
    mod tray {
        use super::super::{notes_panel_with, PageNote};
        use gpui::{div, point, prelude::*, px, Context, Window};
        use std::cell::RefCell;
        use std::rc::Rc;

        struct Tray {
            picks: Rc<RefCell<Vec<usize>>>,
        }

        impl Render for Tray {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let picks = self.picks.clone();
                let notes = [PageNote { index: 1, selector: "h1".into(), note: "bigger".into() }, PageNote { index: 2, selector: "p.sub".into(), note: "".into() }];
                div().w(px(400.0)).child(notes_panel_with("notes", &notes, "Codex", None, None, Some(Rc::new(move |i, _, _| picks.borrow_mut().push(i))), false, cx))
            }
        }

        #[gpui::test]
        fn a_tray_row_click_picks_its_pin(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let picks: Rc<RefCell<Vec<usize>>> = Rc::default();
            let p = picks.clone();
            let (_view, vc) = cx.add_window_view(move |_, _| Tray { picks: p });
            vc.run_until_parked();
            // Panel pad 6; each row 6 + 2 lines of 18 + 6 = 48.
            vc.simulate_click(point(px(100.0), px(6.0 + 48.0 + 24.0)), Default::default());
            vc.run_until_parked();
            vc.simulate_click(point(px(100.0), px(6.0 + 24.0)), Default::default());
            vc.run_until_parked();
            assert_eq!(*picks.borrow(), [1, 0]);
        }
    }

}

