//! The v2 sidebar screen: labels, states, menus, hover actions, counts,
//! density, casing and one real click.
//!
//! Headless windows have no rasterizer, so the AX probe (every control
//! records its human label when built) is the observable surface, plus the
//! intent log for the click test.

use std::cell::RefCell;
use std::rc::Rc;

use aui::data::{arm_ax_probe, take_ax_labels};
use aui::nav::{flatten_sidebar, sidebar_list_state, DateGroup, Grouping, LeadFold, ProjectGroup, RowStatusKind, SessionSummary};
use aui::screens::sidebar::{
    list_row_height, screen_item_count, sidebar_screen, Account, AccountStatus, BrowseFolder, BrowseModel, BrowsePin,
    BrowseSpace, BrowseTab, Bylines, EditingState, FolderKind, Mode, NavItem, ProviderUsage, RowMenuOffers, SidebarIntent,
    SidebarModel, UsageLine, ViewOptions,
};
use aui_icons::IconName;
use aui_tokens::{AgentState, AuiTheme, Density, ThemeKind};
use gpui::{div, point, prelude::*, px, IntoElement, Modifiers, TestAppContext, VisualTestContext, Window};

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| aui::init(ThemeKind::Dark, cx));
}

type Log = Rc<RefCell<Vec<SidebarIntent>>>;

/// A 260 x 900 host around the screen, the shape the gallery gives it.
struct Host {
    model: SidebarModel,
    state: gpui::ListState,
    log: Log,
}

impl Host {
    fn new(model: SidebarModel, log: Log) -> Self {
        let state = sidebar_list_state(screen_item_count(&model));
        Self { model, state, log }
    }
}

impl gpui::Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        div().w(px(260.0)).h(px(900.0)).child(
            sidebar_screen("sb", self.model.clone(), self.state.clone())
                .on_intent(move |intent, _, _| log.borrow_mut().push(intent)),
        )
    }
}

/// Draws `model` once and returns the AX labels the build recorded.
fn labels_of(cx: &mut TestAppContext, model: SidebarModel) -> Vec<String> {
    arm_ax_probe(true);
    take_ax_labels();
    let log: Log = Rc::default();
    cx.add_window_view(|_, _| Host::new(model, log));
    let labels = take_ax_labels();
    arm_ax_probe(false);
    labels
}

fn has(labels: &[String], want: &str) -> bool {
    labels.iter().any(|l| l == want)
}

fn assert_has(labels: &[String], wants: &[&str]) {
    for want in wants {
        assert!(has(labels, want), "missing AX label {want:?} in {labels:?}");
    }
}

#[gpui::test]
fn sessions_mode_labels_every_interactive_element(cx: &mut TestAppContext) {
    init(cx);
    let labels = labels_of(cx, sample_model());
    assert_has(
        &labels,
        &[
            "Search",
            "New session",
            "Skills",
            "Pinned",
            "Open session Design v2 tokens",
            "Project harness",
            "Account Ada · Max",
            "Settings",
        ],
    );
    // Automations is gone until the feature exists.
    assert!(!has(&labels, "Automations"), "{labels:?}");
    assert!(labels.iter().all(|l| !l.is_empty()), "unlabelled control: {labels:?}");
}

/// the trailing slot carries each state the sample holds — a
/// spinner (running), the amber dot (needs you), the blue dot (an idle
/// session that finished unread), the word "Failed" — each with its spoken
/// name (owner, 20 Dec 2026).
#[gpui::test]
fn the_trailing_slot_names_each_state(cx: &mut TestAppContext) {
    init(cx);
    let labels = labels_of(cx, sample_model());
    assert_has(&labels, &["Running", "Needs you", "Finished", "Failed"]);
}

/// A closed project header carries its strongest session state
/// in the same slot a row uses — "Needs you" from a waiting session it
/// hides, "Finished" from one that finished unread — and an open header
/// carries none (its rows say it themselves).
#[gpui::test]
fn a_closed_project_header_names_its_strongest_state(cx: &mut TestAppContext) {
    use aui::nav::ProjectGroup;
    init(cx);
    let waiting = ProjectGroup::new("p-wait", "acme-web", "3").state(AgentState::Waiting);
    let unread = ProjectGroup::new("p-unread", "acme-internal", "2").state(AgentState::Idle).unread(true);
    let open = ProjectGroup::new("p-open", "harness", "1")
        .state(AgentState::Failed)
        .open(vec![SessionSummary::new("s-1", "Fix the header", AgentState::Idle, "2m")]);
    let mut model = sample_model();
    model.grouping = Rc::new(Grouping::Project(vec![waiting, unread, open]));
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Needs you", "Finished"]);
    assert!(!has(&labels, "Failed"), "an open header leaves its state to its rows: {labels:?}");
}

/// A nav row that is an active filter says so to assistive
/// tech; an inactive one reads its plain label.
#[gpui::test]
fn an_active_filter_row_says_it_is_on(cx: &mut TestAppContext) {
    use aui::screens::sidebar::NavItem;
    init(cx);
    let mut model = sample_model();
    model.nav.insert(0, NavItem { id: "needs-you".into(), label: "Needs you".into(), icon: aui_icons::IconName::Bell, count: Some(2), active: true, disabled: false });
    let labels = labels_of(cx, model.clone());
    assert_has(&labels, &["Needs you, on"]);
    model.nav[0].active = false;
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Needs you"]);
}

/// A disabled nav row keeps its place and says there is nothing to do.
#[gpui::test]
fn a_disabled_nav_row_keeps_its_place_and_says_nothing_now(cx: &mut TestAppContext) {
    use aui::screens::sidebar::NavItem;
    init(cx);
    let mut model = sample_model();
    model.nav.insert(0, NavItem { id: "needs-you".into(), label: "Needs you".into(), icon: aui_icons::IconName::Bell, count: Some(0), active: false, disabled: true });
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Needs you, nothing now"]);
}

#[gpui::test]
fn browse_mode_labels_every_interactive_element(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.mode = Mode::Browse;
    let labels = labels_of(cx, model);
    assert_has(
        &labels,
        &[
            "Address",
            "Back",
            "Forward",
            "Reload",
            "New tab",
            "Ask about this page",
            "Page menu",
            "Unified dashboard",
            "Tab State scores 2023-24",
            "Close tab State scores 2023-24",
            "Folder Karnataka review",
            "Space Personal",
            "New space",
        ],
    );
    assert!(labels.iter().all(|l| !l.is_empty()), "unlabelled control: {labels:?}");
}

#[gpui::test]
fn loading_state_shows_no_session_or_project_text(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.loading = true;
    let labels = labels_of(cx, model);
    assert!(!labels.iter().any(|l| l.starts_with("Open session")), "{labels:?}");
    assert!(!labels.iter().any(|l| l.starts_with("Project ")), "{labels:?}");
    assert_has(&labels, &["Search", "New session"]);
}

#[gpui::test]
fn empty_state_says_no_projects_yet(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.grouping = Rc::new(Grouping::Project(vec![]));
    model.pinned.clear();
    let labels = labels_of(cx, model);
    assert_has(&labels, &["No projects yet"]);
    assert!(!labels.iter().any(|l| l.starts_with("Open session")), "{labels:?}");
}


#[gpui::test]
fn view_options_menu_opens_with_its_rows(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.view_menu_open = true;
    let labels = labels_of(cx, model);
    assert_has(&labels, &["View options", "Group by"]);
}

#[gpui::test]
fn account_menu_opens_with_its_rows(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.account.menu_open = true;
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Account menu for Ada", "Settings…", "Providers…"]);
    // Providers sign out on their own cards: no one provider's sign-out
    // stands in the app's account menu.
    assert!(!labels.iter().any(|label| label.contains("Sign out")), "{labels:?}");
}

#[gpui::test]
fn rename_replaces_the_open_label_with_a_rename_label(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.editing = Some(EditingState { session: "token-ladder".into(), draft: "Token ladder audit".into() });
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Rename session Token ladder audit"]);
    assert!(!has(&labels, "Open session Token ladder audit"), "{labels:?}");
}

/// under the pointer the slot is the `⋯` menu (the age beside
/// it), never the three loose buttons it used to stand in for. Since the
/// 27 Nov round (c20cf81) the tray stands *over* the row's state mark on
/// the row's own fill instead of replacing it: the mark keeps its place, so
/// the title never reflows when the pointer arrives or a press drops gpui's
/// hover report. Hidden under the tray, the mark is still the row's state
/// to assistive tech, and the menu follows it.
#[gpui::test]
fn hovered_session_shows_its_row_menu_button(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.hovered = Some("checklist".into());
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Options for session Checklist run"]);
    assert!(!has(&labels, "Pin session Checklist run"), "{labels:?}");
    // The row's open label, then its mark (unmoved, under the tray), then
    // its menu; the closed quiz header says "Needs you" too, for the
    // session it hides.
    let at = labels.iter().position(|l| l == "Open session Checklist run").expect("the row");
    assert_eq!(
        labels.get(at + 1..at + 3).map(|w| w.iter().map(String::as_str).collect::<Vec<_>>()),
        Some(vec!["Needs you", "Options for session Checklist run"]),
        "{labels:?}"
    );
    assert_eq!(labels.iter().filter(|l| *l == "Needs you").count(), 2, "the row's mark and the closed header's: {labels:?}");
}

#[gpui::test]
fn an_open_row_menu_offers_pin_rename_archive(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.row_menu = Some("checklist".into());
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Options for session Checklist run", "Pin", "Rename", "Archive"]);
}

#[gpui::test]
fn hovered_projects_header_shows_add_and_view_options(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.hovered_projects_header = true;
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Add project", "View options"]);
}

#[gpui::test]
fn hovered_project_head_shows_new_session_and_options(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.hovered_group = Some("harness".into());
    let labels = labels_of(cx, model);
    assert_has(&labels, &["New session in harness", "harness options"]);
}

#[test]
fn screen_item_count_follows_mode_and_loading() {
    let mut model = sample_model();
    let flat = flatten_sidebar(&model.grouping, false).len();
    assert!(flat > 0);
    assert_eq!(screen_item_count(&model), flat);
    model.loading = true;
    assert_eq!(screen_item_count(&model), 4);
    model.loading = false;
    model.mode = Mode::Browse;
    assert_eq!(screen_item_count(&model), 0);
}

#[gpui::test]
fn list_row_height_is_32_comfortable_28_compact(cx: &mut TestAppContext) {
    init(cx);
    assert_eq!(cx.update(|cx| list_row_height(cx)), px(32.0));
    cx.update(|cx| AuiTheme::set_density(Density::Compact, None, cx));
    assert_eq!(cx.update(|cx| list_row_height(cx)), px(28.0));
}

/// All-caps text longer than one character, other than known acronyms.
fn shouty(text: &str) -> bool {
    const ACRONYMS: [&str; 3] = ["PGI", "URL", "UDISE"];
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) && !ACRONYMS.contains(&text.trim())
}

#[gpui::test]
fn no_visible_or_labelled_text_is_all_caps(cx: &mut TestAppContext) {
    init(cx);
    assert!(shouty("NEW SESSION") && !shouty("New session") && !shouty("PGI") && !shouty("A"), "the detector itself");
    let model = sample_model();
    let mut texts: Vec<String> = ["Pinned", "Projects", "Today", "Search", "New session", "New tab"].map(String::from).to_vec();
    for item in &model.nav {
        texts.push(item.label.to_string());
    }
    let mut sessions: Vec<&aui::nav::SessionSummary> = model.pinned.iter().collect();
    if let Grouping::Project(groups) = model.grouping.as_ref() {
        for group in groups {
            texts.push(group.name.to_string());
            sessions.extend(group.sessions.iter());
        }
    }
    for session in sessions {
        texts.push(session.name.to_string());
        if let Some(status) = session.status.as_ref() {
            texts.push(status.text().to_string());
        }
    }
    let mut browse = sample_model();
    browse.mode = Mode::Browse;
    for model in [sample_model(), browse] {
        texts.extend(labels_of(cx, model));
    }
    let shouting: Vec<&String> = texts.iter().filter(|t| shouty(t)).collect();
    assert!(shouting.is_empty(), "all-caps text: {shouting:?}");
}

/// One real click through the window: move onto the New session row
/// (y 84-116 under the 52 px title bar and the 32 px search row), click, and
/// read the intent the screen reported.
#[gpui::test]
fn clicking_new_session_reports_new_session(cx: &mut TestAppContext) {
    init(cx);
    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        |_, _| Host::new(sample_model(), log)
    });
    let vcx: &mut VisualTestContext = vcx;
    // The column has no title bar (the shell's bar sits above it): Search is
    // the first row, New session the second, at the 32 px row height.
    let at = point(px(100.0), px(56.0));
    vcx.simulate_mouse_move(at, None, Modifiers::none());
    vcx.simulate_click(at, Modifiers::none());
    vcx.run_until_parked();
    let got = log.borrow().clone();
    assert!(got.contains(&SidebarIntent::NewSession), "intents: {got:?}");
}

/// One project holding one open session, optionally folded, with no pinned
/// rows or nav items above it.
fn folded_model(fold: Option<(usize, bool)>) -> SidebarModel {
    let mut model = sample_model();
    model.pinned = Vec::new();
    model.nav = Vec::new();
    let mut group = ProjectGroup::new("proj", "acme-web", "1")
        .open(vec![SessionSummary::new("one", "first-session", AgentState::Done, "4h")]);
    group.fold = fold;
    model.grouping = Rc::new(Grouping::Project(vec![group]));
    model
}

/// Clicks down the top of the column of a fresh `fold` window and returns
/// every `ToggleMore` the screen reported. The sweep covers the search and
/// new-session rows, the Projects header, the project head, its session
/// and the fold row under it.
fn toggle_more_clicks(cx: &mut TestAppContext, fold: Option<(usize, bool)>) -> Vec<SidebarIntent> {
    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        |_, _| Host::new(folded_model(fold), log)
    });
    let vcx: &mut VisualTestContext = vcx;
    let mut y = 0.0;
    while y <= 320.0 {
        let at = point(px(100.0), px(y));
        vcx.simulate_click(at, Modifiers::none());
        vcx.run_until_parked();
        y += 4.0;
    }
    let got = log.borrow().iter().filter(|i| matches!(i, SidebarIntent::ToggleMore(_))).cloned().collect();
    got
}

/// Clicking the fold row reports `ToggleMore` for its project, and nothing
/// else in the column does.
#[gpui::test]
fn fold_row_click_reports_toggle_more(cx: &mut TestAppContext) {
    init(cx);
    let got = toggle_more_clicks(cx, Some((12, false)));
    assert!(!got.is_empty(), "no click reached the fold row");
    assert!(got.iter().all(|i| *i == SidebarIntent::ToggleMore("proj".into())), "unexpected report: {got:?}");
}

/// The expanded row ("Show less") reports through the same path.
#[gpui::test]
fn expanded_fold_row_click_reports_toggle_more(cx: &mut TestAppContext) {
    init(cx);
    let got = toggle_more_clicks(cx, Some((3, true)));
    assert!(!got.is_empty(), "no click reached the expanded row");
    assert!(got.iter().all(|i| *i == SidebarIntent::ToggleMore("proj".into())), "unexpected report: {got:?}");
}

/// Nothing held back, no row: no click reports `ToggleMore` for the plain
/// group or for `fold(0, _)`.
#[gpui::test]
fn no_fold_row_when_nothing_is_hidden(cx: &mut TestAppContext) {
    init(cx);
    for fold in [None, Some((0, false))] {
        let got = toggle_more_clicks(cx, fold);
        assert!(got.is_empty(), "fold={fold:?} reported without a fold row: {got:?}");
    }
}

/// Owner 2026-11-28: the new-space field stayed up after a click
/// elsewhere. A press outside it reports `NameLeave` with the field's
/// text; the host keeps a typed name and drops an empty one.
#[gpui::test]
fn a_press_outside_the_space_field_leaves_it(cx: &mut TestAppContext) {
    use aui::screens::sidebar::{BrowseEditing, BrowseIntent, BrowseNaming};
    init(cx);
    let mut model = sample_model();
    model.mode = Mode::Browse;
    model.browse.as_mut().expect("the sample has a Browse model").editing =
        Some(BrowseEditing { target: BrowseNaming::Space(None), draft: "Trip".into() });
    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        |_, _| Host::new(model, log)
    });
    let vcx: &mut VisualTestContext = vcx;
    vcx.run_until_parked();
    // High in the column, far from the spaces row at its foot.
    let at = point(px(100.0), px(300.0));
    vcx.simulate_mouse_move(at, None, Modifiers::none());
    vcx.simulate_click(at, Modifiers::none());
    vcx.run_until_parked();
    let got = log.borrow().clone();
    assert!(
        got.contains(&SidebarIntent::Browse(BrowseIntent::NameLeave(BrowseNaming::Space(None), "Trip".into()))),
        "intents: {got:?}"
    );
}

/// A host with no plan to show (Baaz offline) labels the footer by name
/// alone — no dangling "·".
#[gpui::test]
fn account_footer_drops_an_empty_plan(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.account.plan = "".into();
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Account Ada"]);
    assert!(!labels.iter().any(|l| l.starts_with("Account Ada ·")), "{labels:?}");
}

fn date_model(groups: Vec<DateGroup>) -> SidebarModel {
    let mut model = sample_model();
    model.grouping = Rc::new(Grouping::Date(groups));
    model
}

fn two_buckets() -> Vec<DateGroup> {
    vec![
        DateGroup::new("Today", vec![SessionSummary::new("a", "Alpha task", AgentState::Idle, "1h")]),
        DateGroup::new(
            "Yesterday",
            vec![
                SessionSummary::new("b", "Beta task", AgentState::Done, "1d"),
                SessionSummary::new("c", "Gamma task", AgentState::Idle, "1d"),
            ],
        ),
    ]
}

#[gpui::test]
fn date_grouping_shows_bucket_labels_session_rows_and_sessions_header(cx: &mut TestAppContext) {
    init(cx);
    let labels = labels_of(cx, date_model(two_buckets()));
    // Date bucket headers are plain section text with no AX label, so "Today" /
    // "Yesterday" are not observable here; the rows under them are.
    assert_has(&labels, &["Open session Alpha task", "Open session Beta task", "Open session Gamma task"]);
}

#[gpui::test]
fn empty_date_grouping_says_no_sessions_yet(cx: &mut TestAppContext) {
    init(cx);
    let mut model = date_model(vec![]);
    model.loading = false;
    let labels = labels_of(cx, model);
    let text_ok = has(&labels, "No sessions yet");
    assert!(text_ok, "missing 'No sessions yet' in {labels:?}");
    assert!(!has(&labels, "No projects yet"), "{labels:?}");
}

#[test]
fn screen_item_count_counts_a_date_groupings_flattened_rows() {
    let model = date_model(two_buckets());
    let flat = flatten_sidebar(&model.grouping, false).len();
    assert!(flat >= 3, "headers + rows: {flat}");
    assert_eq!(screen_item_count(&model), flat);
}

/// The email equal to the name is hidden in the account menu, but the menu
/// records no AX label for the email line, so it is not observable here.
/// Instead pin what is: the footer label never carries the email.
#[gpui::test]
fn account_footer_label_with_email_equal_to_name_is_unchanged(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.account.email = model.account.name.clone();
    let labels = labels_of(cx, model);
    assert_has(&labels, &["Account Ada · Max"]);
    assert!(!labels.iter().any(|l| l.contains("Ada Ada")), "{labels:?}");
}

/// Moving the pointer over a session row reports `Hover(Some(id), Some(bounds))`
/// with real (non-zero) bounds. Scans down the list since row y positions
/// depend on the chrome above.
#[gpui::test]
fn hovering_a_session_row_reports_id_and_bounds(cx: &mut TestAppContext) {
    init(cx);
    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        let model = date_model(two_buckets());
        |_, _| Host::new(model, log)
    });
    let vcx: &mut VisualTestContext = vcx;
    let mut y = 100.0;
    while y < 500.0 {
        vcx.simulate_mouse_move(point(px(100.0), px(y)), None, Modifiers::none());
        vcx.run_until_parked();
        y += 6.0;
    }
    let got = log.borrow().clone();
    let hit = got.iter().find_map(|i| match i {
        SidebarIntent::Hover(Some(id), Some(b)) if id.as_ref() == "a" => Some(*b),
        _ => None,
    });
    let b = hit.unwrap_or_else(|| panic!("no Hover(Some(a), Some(bounds)) in {got:?}"));
    assert!(b.size.width > px(0.0) && b.size.height > px(0.0), "{b:?}");
}

#[gpui::test]
fn browse_rows_carry_their_accessible_names(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.mode = Mode::Browse;
    let labels = labels_of(cx, model);
    assert_has(
        &labels,
        &[
            "Address",
            "New tab",
            "Spaces",
            "Tab State scores 2023-24",
            "Folder Karnataka review",
            "Task folder Checklist run, open its chat",
            "Space Personal",
        ],
    );
    assert!(labels.iter().all(|l| !l.is_empty()), "unlabelled control: {labels:?}");
}

#[gpui::test]
fn sessions_mode_still_labels_search_and_new_session(cx: &mut TestAppContext) {
    init(cx);
    let labels = labels_of(cx, sample_model());
    assert_has(&labels, &["Search", "New session"]);
}

#[gpui::test]
fn view_options_menu_wording(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.view_menu_open = true;
    model.view_options = aui::screens::sidebar::ViewOptions::default();
    let labels = labels_of(cx, model);
    assert_has(
        &labels,
        &["Show archived", "Search all projects", "Clear empty sessions", "Group by", "Sort by"],
    );
    // Hide folded into Archive: no "Show hidden" row.
    assert!(!labels.iter().any(|l| l == "Show hidden"), "no Show hidden row: {labels:?}");
    // A row that does nothing ("Show PR status — Soon") is gone;
    // the rows show a pull request's state on their own.
    assert!(!labels.iter().any(|l| l == "Show PR status"), "no dead PR row: {labels:?}");
}

#[gpui::test]
fn account_menu_wording(cx: &mut TestAppContext) {
    init(cx);
    let mut model = sample_model();
    model.account.menu_open = true;
    let name = model.account.name.to_string();
    let labels = labels_of(cx, model);
    let header = format!("Account menu for {name}");
    assert_has(&labels, &["Settings…", "Providers…", header.as_str()]);
}

/// The gallery's sidebar sample (the "Baaz sidebar v2" canvas populated
/// state), copied here so these tests do not depend on the gallery.
pub fn sample_model() -> SidebarModel {
    let pinned = vec![
        SessionSummary::new("design-v2", "Design v2 tokens", AgentState::Idle, "12m")
            .pinned()
            .preview("Apply D1 review · four fixes landed"),
        SessionSummary::new("browser-audit", "Browser integration audit", AgentState::Running, "2m")
            .pinned()
            .pulse()
            .status(RowStatusKind::Working, "Running the visual probe"),
    ];
    let mut harness = ProjectGroup::new("harness", "harness", "4")
        .open(vec![
            SessionSummary::new("checklist", "Checklist run", AgentState::Waiting, "")
                .pulse()
                .status(RowStatusKind::NeedsApproval, "approve cargo build"),
            SessionSummary::new("token-ladder", "Token ladder audit", AgentState::Idle, "2h")
                .preview("Audit the ladder · 11 metrics → 7"),
            SessionSummary::new("relay-capture", "Relay capture pass", AgentState::Idle, "3h")
                .preview("Capture the right pane · 5 entries"),
        ])
        .trailing("feedback-mode");
    harness.fold = Some((1, false));
    let aui = ProjectGroup::new("agentic-ui", "agentic-ui", "3")
        .open(vec![
            SessionSummary::new("fluid-glide", "Fluid list glide", AgentState::Done, "1d")
                .unread()
                .preview("Glide between rows · merged"),
            SessionSummary::new("rename-fit", "Rename field fit", AgentState::Failed, "1d")
                .status(RowStatusKind::Failed, "Typecheck failed in sidebar view"),
            SessionSummary::new("skeleton-rows", "Skeleton rows", AgentState::Idle, "1d")
                .preview("Three skeleton rows · looked at"),
        ])
        .trailing("design-v2");
    // Closed, with a session waiting inside: the header carries the
    // strongest state of what it hides.
    let quiz = ProjectGroup::new("quiz", "quiz", "2").state(AgentState::Waiting);
    SidebarModel {
        mode: Mode::Sessions,
        search: None,
        nav: vec![
            NavItem { id: "skills".into(), label: "Skills".into(), icon: IconName::Book, count: Some(23), active: false, disabled: false },
        ],
        pinned,
        pinned_open: true,
        grouping: Rc::new(Grouping::Project(vec![harness, aui, quiz])),
        selected: Some("design-v2".into()),
        hovered: None,
        hovered_group: None,
        hovered_projects_header: false,
        highlighted: None,
        editing: None,
        row_menu: None,
        row_menu_offers: RowMenuOffers::default(),
        row_menu_at: None,
        loading: false,
        view_menu_open: false,
        view_options: ViewOptions::default(),
        bylines: Bylines::Off,
        account: Account {
            name: "Ada".into(),
            email: "ada@example.com".into(),
            plan: "Max".into(),
            initial: "B".into(),
            status: AccountStatus::Ready,
            menu_open: false,
            usage: vec![
                ProviderUsage {
                    name: "Muse".into(),
                    plan: "High Usage".into(),
                    provider: aui_icons::Provider::Muse,
                    lines: vec![UsageLine { label: "Weekly".into(), fraction: Some(0.01), resets: "resets in 47h 59m".into() }],
                },
                ProviderUsage {
                    name: "Claude Code".into(),
                    plan: "Pro".into(),
                    provider: aui_icons::Provider::Claude,
                    lines: vec![
                        UsageLine { label: "Session · 5h".into(), fraction: Some(0.42), resets: "resets in 40m".into() },
                        UsageLine { label: "Weekly".into(), fraction: Some(0.83), resets: "resets in 2d 3h".into() },
                    ],
                },
                ProviderUsage {
                    name: "Codex".into(),
                    plan: "prolite".into(),
                    provider: aui_icons::Provider::Codex,
                    lines: vec![UsageLine { label: "Weekly".into(), fraction: Some(0.19), resets: "resets in 6d 23h".into() }],
                },
            ],
        },
        browse: Some(BrowseModel {
            host: "pgi.udiseplus.gov.in".into(),
            path: "/#/home".into(),
            bookmarked: false,
            can_go_back: true,
            can_go_forward: false,
            pins: vec![
                BrowsePin { id: "u".into(), initial: "U".into(), label: "Unified dashboard".into(), favicon: None },
                BrowsePin { id: "p".into(), initial: "P".into(), label: "Performance grades".into(), favicon: None },
                BrowsePin { id: "d".into(), initial: "D".into(), label: "Open data portal".into(), favicon: None },
                BrowsePin { id: "n".into(), initial: "N".into(), label: "Survey reports".into(), favicon: None },
            ],
            tabs: vec![
                BrowseTab { id: "scores".into(), title: "State scores 2023-24".into(), initial: "S".into(), active: true, loading: false, favicon: None },
                BrowseTab { id: "dashboard".into(), title: "Dashboard 2024-25".into(), initial: "D".into(), active: false, loading: false, favicon: None },
                BrowseTab { id: "cards".into(), title: "State report cards".into(), initial: "S".into(), active: false, loading: false, favicon: None },
            ],
            folders: vec![BrowseFolder {
                id: "karnataka".into(),
                name: "Karnataka review".into(),
                kind: FolderKind::Yours,
                open: true,
                tabs: vec![
                    BrowseTab { id: "board".into(), title: "Board results 2025".into(), initial: "B".into(), active: false, loading: false, favicon: None },
                    BrowseTab { id: "scheme".into(), title: "Scheme review · Karnataka".into(), initial: "S".into(), active: false, loading: false, favicon: None },
                ],
            }],
            task_folders: vec![
                BrowseFolder {
                    id: "checklist".into(),
                    name: "Checklist run".into(),
                    kind: FolderKind::Task { state: AgentState::Waiting, face: aui::browse::TaskFace::NeedsYou, status: "needs you".into(), needs_you: true },
                    open: true,
                    tabs: vec![BrowseTab { id: "ledger".into(), title: "Ledger".into(), initial: "L".into(), active: false, loading: false, favicon: None }],
                },
                BrowseFolder {
                    id: "browser-audit".into(),
                    name: "Browser integration audit".into(),
                    kind: FolderKind::Task { state: AgentState::Running, face: aui::browse::TaskFace::Reading, status: "reading".into(), needs_you: false },
                    open: true,
                    tabs: vec![BrowseTab { id: "pr".into(), title: "Pull request #412 · baaz".into(), initial: "G".into(), active: false, loading: false, favicon: None }],
                },
            ],
            spaces: vec![
                BrowseSpace { id: "personal".into(), name: "Personal".into(), own_signins: false },
                BrowseSpace { id: "work".into(), name: "Work".into(), own_signins: true },
                BrowseSpace { id: "quiz".into(), name: "Quiz".into(), own_signins: false },
            ],
            space: 0,
            editing: None,
            menu: None,
            // A download running, so the sample shows the button (D4).
            downloads: Some(true),
            hovered_today_header: false,
            needs_you: 0,
            last_session: None,
        }),
    }
}

/// A-070 (9 Dec audit): Tab never reached a session row. Each row is a
/// tab stop now, and enter opens the row Tab reached.
#[gpui::test]
fn tab_reaches_a_session_row_and_enter_opens_it(cx: &mut TestAppContext) {
    init(cx);
    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        move |_, _| Host::new(sample_model(), log)
    });
    vcx.run_until_parked();
    for _ in 0..40 {
        vcx.update(|window, cx| window.focus_next(cx));
        vcx.run_until_parked();
        press_enter(vcx);
        vcx.run_until_parked();
        if log.borrow().iter().any(|intent| matches!(intent, SidebarIntent::Select(_))) {
            return;
        }
    }
    panic!("no tab stop opened a session: {:?}", log.borrow());
}

/// enter, down and up: gpui presses a focused element on the key's release.
fn press_enter(vcx: &mut VisualTestContext) {
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    vcx.simulate_event(gpui::KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    vcx.simulate_event(gpui::KeyUpEvent { keystroke });
}

/// A lead's row: its chevron folds and lists its workers without opening the
/// session, ← and → do the same from the focused row, and folded it says
/// what the workers it hides are doing.
#[gpui::test]
fn a_leads_chevron_folds_its_workers(cx: &mut TestAppContext) {
    init(cx);
    let lead = |open: bool| {
        let mut row = SessionSummary::new("lead", "Fix the header", AgentState::Idle, "2m");
        row.fold = Some(LeadFold { open, running: 2, needs_you: 1, finished: None });
        if open {
            row.children = vec![SessionSummary::new("w-1", "Write the tests", AgentState::Running, "1m")];
        }
        let mut model = sample_model();
        model.pinned = Vec::new();
        model.grouping = Rc::new(Grouping::Project(vec![ProjectGroup::new("p", "harness", "1").open(vec![row])]));
        model
    };
    assert_eq!(LeadFold { open: false, running: 2, needs_you: 1, finished: None }.summary().as_deref(), Some("2 working · 1 needs you"));
    assert_eq!(LeadFold { open: true, running: 2, needs_you: 1, finished: None }.summary(), None, "an open lead's rows speak for themselves");
    assert_eq!(LeadFold { open: false, running: 0, needs_you: 0, finished: None }.summary(), None);
    assert_has(&labels_of(cx, lead(false)), &["Show the sessions under Fix the header"]);
    assert_has(&labels_of(cx, lead(true)), &["Hide the sessions under Fix the header"]);

    let log: Log = Rc::default();
    let (_host, vcx) = cx.add_window_view({
        let log = log.clone();
        let model = lead(true);
        |_, _| Host::new(model, log)
    });
    vcx.run_until_parked();
    let at = vcx.debug_bounds("lead-fold").expect("the lead's chevron").center();
    vcx.simulate_click(at, Modifiers::none());
    vcx.run_until_parked();
    let got = log.borrow().clone();
    assert!(got.contains(&SidebarIntent::FoldLead("lead".into(), false)), "intents: {got:?}");
    assert!(!got.iter().any(|i| matches!(i, SidebarIntent::Select(_))), "folding never opens the session: {got:?}");

    // ← on the focused row folds it too; → has nothing to do on an open one.
    log.borrow_mut().clear();
    for _ in 0..40 {
        vcx.update(|window, cx| window.focus_next(cx));
        vcx.run_until_parked();
        vcx.simulate_keystrokes("right left");
        // The redraw also tells of the pointer, which rests there.
        log.borrow_mut().retain(|i| !matches!(i, SidebarIntent::Hover(..) | SidebarIntent::HoverGroup(_)));
        if !log.borrow().is_empty() {
            break;
        }
    }
    assert_eq!(*log.borrow(), [SidebarIntent::FoldLead("lead".into(), false)]);
}
