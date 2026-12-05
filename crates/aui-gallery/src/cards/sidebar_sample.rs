//! The sidebar mock's data: the "Baaz sidebar v2" canvas populated state,
//! so a gallery capture and the mock PNG can be diffed one to one.

use std::rc::Rc;

use aui::nav::{Grouping, ProjectGroup, RowStatusKind, SessionSummary};
use aui::screens::sidebar::{
    Account, AccountStatus, BrowseFolder, BrowseModel, BrowsePin, BrowseSpace, BrowseTab, Bylines, FolderKind, Mode, NavItem,
    ProviderUsage, RowMenuOffers, SidebarModel, UsageLine, ViewOptions,
};
use aui_icons::IconName;
use aui_tokens::AgentState;

/// The mock's data, exactly: the "Baaz sidebar v2" canvas populated state.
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
    // strongest state of what it hides (task 3.2).
    let sample1 = ProjectGroup::new("sample1", "sample1", "2").state(AgentState::Waiting);
    SidebarModel {
        mode: Mode::Sessions,
        search: None,
        nav: vec![
            NavItem { id: "skills".into(), label: "Skills".into(), icon: IconName::Book, count: Some(23), active: false },
        ],
        pinned,
        pinned_open: true,
        grouping: Rc::new(Grouping::Project(vec![harness, aui, sample1])),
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
                BrowseSpace { id: "sample1".into(), name: "sample1".into(), own_signins: false },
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
