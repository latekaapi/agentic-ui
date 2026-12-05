//! D6 · Page (docs/43 §2.7; canvas v49 `D6Page`, `D6StatesPage`): the nav
//! row (wide, loading, narrow), the agent pill, annotating (outline, pins,
//! the notes panel), no page yet, couldn't load. The page itself is a white
//! stand-in here; in Baaz it is the native page window.

use aui_tokens::TextRole;
use aui::workbench::{
    address_field_frame, agent_pill, annotate_outline, annotate_pin, no_page_state, notes_panel, page_address, page_error_state, page_nav_row,
    recent_pages_menu, PageNote, RecentRow,
};
use aui_icons::Provider;
use aui_tokens::{ActiveAui, AuiStyled};
use gpui::*;
use gpui_kit::base::{h_flex, v_flex};

const W: f32 = 400.0;
const H: f32 = 520.0;

fn page_ground(cx: &App) -> Div {
    div()
        .relative()
        .flex_1()
        .w_full()
        .bg(gpui::white())
        .p(px(24.0))
        .text_color(gpui::rgb(0x18181B))
        .child(div().role_size(TextRole::Display, cx).font_weight(FontWeight::BOLD).child("Simple pricing"))
        .child(div().mt(px(6.0)).role_size(TextRole::Subtitle, cx).text_color(gpui::rgb(0x63636D)).child("Start free, upgrade when your team needs it."))
        .child(
            div()
                .mt(px(20.0))
                .w(px(160.0))
                .p(px(14.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(gpui::rgb(0xE4E4E7))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Starter"))
                .child(div().role_size(TextRole::Body, cx).child("$0 / month"))
                .child(div().mt(px(10.0)).px(px(10.0)).py(px(5.0)).rounded(px(6.0)).bg(gpui::rgb(0x18181B)).text_color(gpui::white()).role_size(TextRole::Caption, cx).child("Try free")),
        )
}

fn screen(label: &str, w: f32, body: impl IntoElement, cx: &App) -> Div {
    let p = cx.aui().colors;
    v_flex().gap(px(6.0)).child(div().role_size(TextRole::Caption, cx).text_color(p.fg_muted).child(label.to_string())).child(
        div()
            .w(px(w))
            .h(px(H))
            .rounded(px(8.0))
            .overflow_hidden()
            .bg(p.surface_2)
            .border_1()
            .border_color(p.line)
            .flex()
            .flex_col()
            .child(super::d6_pane::tab_header(&format!("{label}-tabs"), "Page", None, cx))
            .child(body),
    )
}

/// A Page screen whose title is the Recent pages button, its menu open
/// (owner 2026-10-18, canvas v50 `D6PageRecent`).
fn screen_recent(label: &str, w: f32, body: impl IntoElement, cx: &App) -> Div {
    let p = cx.aui().colors;
    let rows = [
        RecentRow::new("http://localhost:3000/pricing", "Pricing — Acme", true),
        RecentRow::new("http://localhost:3000/login", "Sign in — Acme", false),
        RecentRow::new("http://localhost:3000/app", "Dashboard — Acme", false),
        RecentRow::new("https://docs.stripe.com/payments/checkout", "Checkout | Stripe Documentation", false),
        RecentRow::new("https://tailwindcss.com/docs/grid-template-columns", "", false),
    ];
    let menu = recent_pages_menu(SharedString::from(format!("{label}-menu")), &rows, w, std::rc::Rc::new(|_, _, _| {}), std::rc::Rc::new(|_, _, _| {}), std::rc::Rc::new(|_, _| {})).at_rest();
    v_flex().gap(px(6.0)).child(div().role_size(TextRole::Caption, cx).text_color(p.fg_muted).child(label.to_string())).child(
        div()
            .relative()
            .w(px(w))
            .h(px(H))
            .rounded(px(8.0))
            .overflow_hidden()
            .bg(p.surface_2)
            .border_1()
            .border_color(p.line)
            .flex()
            .flex_col()
            .child(super::d6_pane::tab_header(&format!("{label}-tabs"), "Page", None, cx))
            .child(body)
            .child(div().absolute().left(px(6.0)).top(px(34.0)).child(menu)),
    )
}

pub fn build(window: &mut Window, cx: &mut App) -> AnyElement {
    let _ = window;
    let url = "http://localhost:3000/pricing";
    let nav = |id: &str, w: f32, annot: bool, loading: Option<f32>, cx: &App| {
        page_nav_row(SharedString::from(id.to_string()), page_address(SharedString::from(format!("{id}-addr")), url, cx).into_any_element(), true, false, annot, w, loading, |_, _, _| {}, cx)
    };

    let with_pill = v_flex()
        .flex_1()
        .child(nav("d6-nav-1", W, false, None, cx))
        .child(page_ground(cx).child(div().absolute().left(px(0.0)).right(px(0.0)).bottom(px(16.0)).flex().justify_center().child(agent_pill("d6-pill", Provider::Muse, "Muse is clicking “Choose”", cx))));
    let s1 = screen("Page + the agent pill", W, with_pill, cx);

    let notes = [
        PageNote { index: 1, selector: "h1.title".into(), note: "Make the heading one line on desktop.".into() },
        PageNote { index: 2, selector: "button.try".into(), note: "Use the brand blue here.".into() },
    ];
    let annot = v_flex().flex_1().child(nav("d6-nav-2", W, true, None, cx)).child(
        page_ground(cx)
            .child(div().absolute().left(px(22.0)).top(px(22.0)).child(annotate_outline(236.0, 38.0)))
            .child(div().absolute().left(px(246.0)).top(px(10.0)).child(annotate_pin(1, cx)))
            .child(div().absolute().left(px(124.0)).top(px(178.0)).child(annotate_pin(2, cx)))
            .child(div().absolute().left(px(8.0)).right(px(8.0)).bottom(px(8.0)).child(notes_panel("d6-notes", &notes, "Muse", None, None, false, cx))),
    );
    let s2 = screen("Annotating", W, annot, cx);

    let loading = v_flex().flex_1().child(nav("d6-nav-3", W, false, Some(0.6), cx)).child(page_ground(cx));
    let s3 = screen("Loading", W, loading, cx);

    let empty = no_page_state(
        "d6-nopage",
        address_field_frame(false, cx).child(div().text_color(cx.aui().colors.fg_muted).child("Search or enter an address")),
        "Muse",
    );
    let s4 = screen("No page yet", W, empty, cx);
    let err = div().flex_1().child(page_error_state("d6-err", "localhost:3000", "refused the connection. Is the dev server running?", |_, _, _| {}, cx));
    let s5 = screen("Couldn’t load", W, err, cx);
    let narrow = v_flex().flex_1().child(nav("d6-nav-4", 280.0, false, None, cx)).child(page_ground(cx));
    let s6 = screen("Narrow 280", 280.0, narrow, cx);
    let recent = v_flex().flex_1().child(nav("d6-nav-5", W, false, None, cx)).child(page_ground(cx));
    let s7 = screen_recent("Recent pages", W, recent, cx);
    let recent_narrow = v_flex().flex_1().child(nav("d6-nav-6", 280.0, false, None, cx)).child(page_ground(cx));
    let s8 = screen_recent("Recent pages, narrow", 280.0, recent_narrow, cx);

    v_flex()
        .gap(px(20.0))
        .child(h_flex().gap(px(16.0)).items_start().child(s1).child(s2).child(s3))
        .child(h_flex().gap(px(16.0)).items_start().child(s4).child(s5).child(s6))
        .child(h_flex().gap(px(16.0)).items_start().child(s7).child(s8))
        .into_any_element()
}

/// `workbench/page-nav-offers`: the nav row with its optional controls —
/// Send page to session and Keep this tab — as a session's page offers
/// them, wide and narrow.
pub fn build_offers(_window: &mut Window, cx: &mut App) -> AnyElement {
    let url = "http://localhost:3000/pricing";
    let extras = aui::workbench::PageNavExtras { send_page: true, keep_tab: true, ..Default::default() };
    let nav = |id: &str, w: f32, cx: &App| {
        aui::workbench::page_nav_row_with(
            SharedString::from(id.to_string()),
            page_address(SharedString::from(format!("{id}-addr")), url, cx).into_any_element(),
            true,
            false,
            false,
            w,
            None,
            extras,
            |_, _, _| {},
            cx,
        )
    };
    v_flex()
        .gap(px(16.0))
        .child(div().w(px(W)).child(nav("page-offers-wide", W, cx)))
        .child(div().w(px(280.0)).child(nav("page-offers-narrow", 280.0, cx)))
        .into_any_element()
}

/// `workbench/page-nav-compact` (docs/90 8.6): at 380 — a ~480 pane less
/// its controls — Annotate, Screenshot, Send and Keep stand behind the
/// row's `⋯`, and the page menu it opens leads with them.
pub fn build_compact(_window: &mut Window, cx: &mut App) -> AnyElement {
    let url = "http://localhost:3000/pricing";
    let extras = aui::workbench::PageNavExtras { send_page: true, keep_tab: true, page_menu: true };
    let row = aui::workbench::page_nav_row_with(
        "page-compact",
        page_address("page-compact-addr", url, cx).into_any_element(),
        true,
        false,
        false,
        380.0,
        None,
        extras,
        |_, _, _| {},
        cx,
    );
    let rows = [RecentRow::new(url, "Pricing — Acme", true), RecentRow::new("http://localhost:3000/login", "Sign in — Acme", false)];
    let tools = aui::workbench::PageMenuTools { annotating: true, extras, open_in_browse: false, on_action: std::rc::Rc::new(|_, _, _| {}) };
    let menu = aui::workbench::page_menu("page-compact-menu", Some(tools), &rows, 380.0 - aui::workbench::page_address_left(380.0) + 6.0, std::rc::Rc::new(|_, _, _| {}), std::rc::Rc::new(|_, _, _| {}), std::rc::Rc::new(|_, _| {})).at_rest();
    div()
        .relative()
        .w(px(380.0))
        .h(px(340.0))
        .child(row)
        .child(div().absolute().left(px(aui::workbench::page_address_left(380.0))).top(px(aui::workbench::RECENT_MENU_TOP)).child(menu))
        .into_any_element()
}
