//! `.cp`: the composer — context chips, the text area, `+`, provider / model /
//! mode / effort controls, the usage ring, send and a running turn's stop; plus
//! the optional meta strip above it. Baaz draws the flat variant
//! ([`Composer::raised`]): one box with `+` and send inside and
//! one quiet row under it.

use aui_icons::{icon, provider_mark, IconName, Provider};
use aui_motion::{spring_phase, tween, SpringKind, Tween};
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, radians, relative, App, ElementId, Entity, Focusable, IntoElement, SharedString, Window};
use gpui_kit::base::input::{Paste, TextareaState};
use gpui_kit::component::input::Textarea;
use gpui_kit::base::{h_flex, v_flex};

use crate::interact::paint::{PaintStates, StatePaint};
use crate::data::{chip, context_meter, icon_button, ContextMeterState};
use crate::util::named_child;

/// The composer's box: `overlay` fill, a 1 px edge (the caller
/// passes `line-strong` at rest, `accent` while its field has focus),
/// radius 12 (`r-xl`, the reference's composer), full width — no ring, no
/// glow, no shadow. The Changes commit box is the same box, so both draw
/// through here.
pub(crate) fn composer_box(edge: gpui::Hsla, cx: &App) -> gpui::Div {
    let p = cx.aui().colors;
    v_flex().w_full().bg(p.overlay).rounded(px(scale::R_XL)).border_1().border_color(edge)
}

/// The card composer's radius: the flat box's (`r-xl`, harness docs/95 2.3).
const CARD_RADIUS: f32 = scale::R_XL;
/// `.cp .chips{gap:6px;padding:10px 12px 0}`.
const CHIPS_GAP: f32 = 6.0;
const CHIPS_PAD_TOP: f32 = 10.0;
const CHIPS_PAD_X: f32 = 12.0;
/// `.cp textarea{padding:12px 14px 6px;font:14px/1.55;min-height:44px}`; the docked one is 13.5 / min 40.
const TEXT_PAD_TOP: f32 = 12.0;
const TEXT_PAD_X: f32 = 14.0;
const TEXT_PAD_BOTTOM: f32 = 6.0;
const TEXT_MIN_H: f32 = 44.0;
/// `.cp .bar{gap:6px;padding:6px 10px 10px}`.
const BAR_GAP: f32 = 6.0;
const BAR_PAD_TOP: f32 = 6.0;
const BAR_PAD_X: f32 = 10.0;
const BAR_PAD_BOTTOM: f32 = 10.0;
/// The chip's provider mark (12) and glyph (11).
const CHIP_MARK: f32 = 12.0;
const CHIP_GLYPH: f32 = 11.0;
/// The `x` in a context chip: 10 px at ink-4.
const CHIP_X: f32 = 10.0;
/// D4 attachment chips: 32 px, radius 6; the upload sweep's period.
const ATTACH_CHIP_H: f32 = 32.0;
const ATTACH_CHIP_RADIUS: f32 = 6.0;
const UPLOAD_SWEEP: std::time::Duration = std::time::Duration::from_millis(1600);
/// An image chip with a decoded thumbnail: a 30 px tile in a 32 px pill (the
/// 1 px border on each side); the tile sits 1 px off the border while the gap
/// and the right pad match the text chips.
const CHIP_THUMB: f32 = 30.0;
const IMAGE_CHIP_H: f32 = 32.0;
const IMAGE_CHIP_PAD_L: f32 = 1.0;
const IMAGE_CHIP_GAP: f32 = 5.0;
const IMAGE_CHIP_PAD_R: f32 = 8.0;
/// The send glyph (14) and the press scale (.92, the docked composer only).
const SEND_ICON: f32 = 14.0;
/// The stop square, the room between Stop and Send, and the send fill's
/// cross-fade.
const STOP_SQUARE: f32 = 10.0;
const STOP_GAP: f32 = 6.0;
const SEND_FADE: Tween = Tween::new(std::time::Duration::from_millis(80), aui_tokens::Easing::OUT);
/// The `+` rotates 45° while the menu is open.
const PLUS_TURN: f32 = std::f32::consts::FRAC_PI_4;
/// `.meta{gap:10px;padding:0 4px;font:500 11px/1 mono}` with a 48 × 4 context meter.
const META_GAP: f32 = 10.0;
const META_PAD_X: f32 = 4.0;
const METER_W: f32 = 48.0;
const METER_H: f32 = 4.0;
const METER_GAP: f32 = 6.0;
/// The context percentage in the bar: `.subtle{font-size:11px;margin-left:6px}`.
const CONTEXT_MARGIN: f32 = 6.0;
/// The box: 4 between its parts and between the quiet row's
/// controls; quotes and chips 8 px in; text `t-read` (15 / 24, compact 14 / 21); min 44 —
/// one line of text in the kit's editor (26 + 8 + 8) and the 1 px edges.
const RAISED_GAP: f32 = 4.0;
const RAISED_TEXT_PAD_X: f32 = 8.0;
const RAISED_TEXT_MIN_H: f32 = 36.0;
fn box_min_h(cx: &App) -> f32 {
    TextRole::Read.spec(cx).line_height + 2.0 * KIT_EDITOR_PAD_Y + 2.0
}
/// The box's side padding: `＋` and send sit 4 in from its edge.
const FIELD_PAD: f32 = 4.0;
/// The quiet row under the box.
const CONTROLS_TOP: f32 = 6.0;
const CONTROLS_PAD_X: f32 = 2.0;
const RAISED_MARK: f32 = 14.0;
/// Text area rows: grows from 2 to 8 (the docked variant starts at 1).
const MIN_ROWS: usize = 2;
const MAX_ROWS: usize = 8;
/// gpui-kit's multi-line input always pads its editor by these amounts
/// (`Size::Medium`: 8 / 10); the wrapper subtracts them to land on the CSS.
const KIT_EDITOR_PAD_Y: f32 = 8.0;
const KIT_EDITOR_PAD_X: f32 = 10.0;
/// Docked variant: `textarea{min-height:40px;padding-left:32px}`, `.bar{padding-left:28px;padding-right:28px}`.
const DOCKED_TEXT_MIN_H: f32 = 40.0;
const DOCKED_TEXT_PAD_L: f32 = 32.0;
const DOCKED_BAR_PAD_X: f32 = 28.0;

/// What a context chip stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerChipKind {
    /// `@` file or symbol mention.
    Mention,
    /// An image attachment.
    Image,
    /// A file attachment.
    File,
    /// `$` skill.
    Skill,
    /// Words quoted from an answer (D4): `label` holds the first words.
    Quote,
}

/// Where an attachment chip is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ComposerChipState {
    /// Attached and usable.
    #[default]
    Ready,
    /// Still being read or uploaded: the thumbnail at 50 % and a sweep along
    /// the chip's bottom.
    Uploading,
    /// It could not be attached: the name in danger and the reason as the
    /// chip's meta. ✕ removes it; there is no retry.
    Failed(SharedString),
}

/// Which toolbar control a [`Composer::chip_menu`] hangs off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComposerChipAnchor {
    /// The provider chip.
    Provider,
    /// The model chip.
    Model,
    /// The approval-mode chip.
    Mode,
    /// The reasoning-effort chip.
    Effort,
    /// The new-session row's folder control ([`Composer::new_row`]).
    Folder,
}

/// Where a new session's worktree toggle stands ([`ComposerNewRow`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerWorktree {
    /// The session runs in the project folder.
    Off,
    /// The session runs in its own worktree.
    On,
    /// The draft is moving (a worktree being made, or the folder
    /// changing): a spinner in place of the glyph, and no click.
    Busy,
}

/// The left side of the quiet row on a new session's unsent draft: the folder control (`name ▾`, opening the menu hung off
/// [`ComposerChipAnchor::Folder`]) and, where the folder can have one, the
/// "Own worktree" toggle. Both are text controls like the right side's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerNewRow {
    /// The project's name, or the folder's last component.
    pub folder: SharedString,
    /// The worktree toggle; `None` hides it (not a git repository, or a
    /// draft that cannot move).
    pub worktree: Option<ComposerWorktree>,
    /// The draft is moving: the folder control is inert too.
    pub busy: bool,
}

/// A chip above the text.
#[derive(Clone, PartialEq)]
pub struct ComposerChip {
    /// Stable id, reported on removal.
    pub id: SharedString,
    /// What it is.
    pub kind: ComposerChipKind,
    /// Label (`src/checkout`, `form.png`, `test-writer`).
    pub label: SharedString,
    /// Whether it shows the remove `x`.
    pub removable: bool,
    /// A decoded preview for [`ComposerChipKind::Image`], drawn as a rounded
    /// tile in place of the glyph. The caller decodes it once at attach time
    /// and drops it on remove/send, so full bytes never ride along.
    pub thumbnail: Option<std::sync::Arc<gpui::RenderImage>>,
    /// Muted suffix for [`ComposerChipKind::File`] (`PDF · 2.1 MB`).
    pub detail: Option<SharedString>,
    /// Ready, uploading or failed.
    pub state: ComposerChipState,
}

impl std::fmt::Debug for ComposerChip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `RenderImage` has no `Debug`, so the thumbnail reports presence only.
        f.debug_struct("ComposerChip")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("label", &self.label)
            .field("removable", &self.removable)
            .field("thumbnail", &self.thumbnail.is_some())
            .field("detail", &self.detail)
            .field("state", &self.state)
            .finish()
    }
}

/// The optional strip above the card.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposerMeta {
    /// Branch name.
    pub branch: SharedString,
    /// Context used, 0..=1.
    pub context: f32,
    /// Session cost label (`$0.31 this session`).
    pub cost: SharedString,
    /// The right-hand hint (`⌘↩ to queue`).
    pub hint: SharedString,
}

/// What the composer asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum ComposerIntent {
    /// Send the text.
    Send,
    /// Interrupt the running turn.
    Stop,
    /// Toggle the `+` menu.
    TogglePlus,
    /// Open the provider picker.
    Provider,
    /// Open the model picker.
    Model,
    /// Open the mode picker.
    Mode,
    /// Open the effort picker.
    Effort,
    /// Remove a chip.
    RemoveChip(SharedString),
    /// Interject into the turn that is already running instead of queueing
    /// behind it (MSP `turn/steer`; the app binds it to Cmd-Enter).
    Steer,
    /// Leave plan mode (the "Plan" pill in the toolbar).
    ExitPlan,
    /// Attach a file or an image.
    Attach,
    /// Compact the context window now, from the context meter.
    Compact,
    /// The context meter's ring was clicked: open (or close) its breakdown
    /// (A-027), usually by pinning it with [`Composer::context_open`].
    Context,
    /// Open the new-session row's folder menu.
    Folder,
    /// Flip the new-session row's worktree toggle (reported only when it
    /// is not [`ComposerWorktree::Busy`]).
    Worktree,
}

type IntentHandler = std::rc::Rc<dyn Fn(ComposerIntent, &mut Window, &mut App)>;

/// Creates the text state a composer renders; keep it in the view (or in
/// window state) and pass it to [`composer`] every frame.
pub fn composer_state(placeholder: impl Into<SharedString>, window: &mut Window, cx: &mut gpui::Context<TextareaState>) -> TextareaState {
    composer_state_rows(placeholder, MIN_ROWS, MAX_ROWS, window, cx)
}

/// Like [`composer_state`] with explicit row bounds (the docked composer starts at one row).
pub fn composer_state_rows(placeholder: impl Into<SharedString>, min_rows: usize, max_rows: usize, window: &mut Window, cx: &mut gpui::Context<TextareaState>) -> TextareaState {
    // Enter submits (emits `PressEnter` + propagates, so the app sends) and
    // Shift+Enter still inserts a newline; single-line states never insert,
    // so the flag is a no-op for them.
    //
    // A tab stop of four: at the textarea's default two
    // a pasted tab after a word like "China" in a proportional face left a
    // pixel or two, so pasted columns read as run together.
    TextareaState::new(window, cx)
        .placeholder(placeholder)
        .auto_grow(min_rows, max_rows)
        .submit_on_enter(true)
        .tab_size(gpui_kit::base::input::TabSize { tab_size: COMPOSER_TAB_STOP, hard_tabs: false })
}

/// Bring the caret into view once a paste has been laid out.
///
/// The kit scrolls to the caret while it pastes, against the height the text
/// had before: a paste that grew past the box kept its last lines hidden
/// until the next key. Two frames on, the new height is known.
fn reveal_caret_after_paste(state: Entity<TextareaState>, window: &mut Window) {
    window.on_next_frame(move |window, _| window.on_next_frame(move |window, cx| reveal_caret(&state, window, cx)));
}

/// Scroll `state` to its caret, against the text as it is laid out now.
/// Nothing happens when the person has left the field, or selected.
fn reveal_caret(state: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        if state.focus_handle(cx).is_focused(window) && state.selected_value().is_empty() {
            let position = state.cursor_position();
            state.set_cursor_position(position, window, cx);
        }
    });
}

/// The composer's tab stop in spaces.
pub(crate) const COMPOSER_TAB_STOP: usize = 4;

/// The composer. Build with [`composer`].
#[derive(IntoElement)]
pub struct Composer {
    id: ElementId,
    state: Entity<TextareaState>,
    chips: Vec<ComposerChip>,
    quotes: Vec<ComposerQuote>,
    provider: Provider,
    model: SharedString,
    mode: SharedString,
    effort: Option<SharedString>,
    context: Option<ContextMeterState>,
    context_open: Option<bool>,
    plan: bool,
    shell: bool,
    streaming: bool,
    can_send: bool,
    focused: bool,
    docked: bool,
    raised: bool,
    knowledge_first: bool,
    plus_open: bool,
    meta: Option<ComposerMeta>,
    plus_menu: Option<gpui::AnyElement>,
    chip_menus: Vec<(ComposerChipAnchor, gpui::AnyElement)>,
    on_intent: Option<IntentHandler>,
    model_choices: Option<usize>,
    single_provider: bool,
    /// The session has started: its provider chip continues it elsewhere
    /// (a hand-off), so the chip says so to assistive tech.
    continue_in: bool,
    new_row: Option<ComposerNewRow>,
}

/// The names hosts gave their marks ([`name_provider`]), read before the
/// table below.
static PROVIDER_NAMES: std::sync::RwLock<Vec<(Provider, SharedString)>> = std::sync::RwLock::new(Vec::new());

/// Name the agent that wears `provider`'s mark, for every chip, row and
/// card that prints a provider's name (the composer's provider chip, the
/// connect rows, the default-provider picker, the hand-off cards).
///
/// A mark is an icon, not an identity: a host may hang one on an agent
/// that is not the one the icon set drew it for (an ACP agent wears the
/// neutral block that the table below calls "Cursor"). Without its own
/// name the chip printed the icon's. A host names every
/// agent it registers, from its own declaration; a later name for the same
/// mark replaces the earlier one.
pub fn name_provider(provider: Provider, name: impl Into<SharedString>) {
    let name = name.into();
    let mut names = PROVIDER_NAMES.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    match names.iter_mut().find(|(mark, _)| *mark == provider) {
        Some(slot) => slot.1 = name,
        None => names.push((provider, name)),
    }
}

/// The human label for a provider on the provider chip (`Muse`,
/// `Claude Code`, `Codex`, …): the name its host gave it
/// ([`name_provider`]), else the icon set's own. This is a user-visible
/// string, so it is an explicit table — never the `Debug` form of the enum.
pub fn provider_display_name(provider: Provider) -> SharedString {
    let names = PROVIDER_NAMES.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, name)) = names.iter().find(|(mark, _)| *mark == provider) {
        return name.clone();
    }
    drop(names);
    match provider {
        Provider::Muse => "Muse".into(),
        Provider::Claude => "Claude Code".into(),
        Provider::Codex => "Codex".into(),
        Provider::Grok => "Grok".into(),
        Provider::Gemini => "Gemini".into(),
        Provider::Pi => "Pi".into(),
        Provider::Cursor => "Cursor".into(),
    }
}

/// A composer over `state` for `provider` / `model`.
pub fn composer(id: impl Into<ElementId>, state: &Entity<TextareaState>, provider: Provider, model: impl Into<SharedString>) -> Composer {
    Composer {
        id: id.into(),
        state: state.clone(),
        chips: Vec::new(),
        quotes: Vec::new(),
        provider,
        model: model.into(),
        mode: "Plan".into(),
        effort: None,
        context: None,
        context_open: None,
        plan: false,
        shell: false,
        streaming: false,
        can_send: true,
        focused: false,
        docked: false,
        raised: false,
        knowledge_first: false,
        plus_open: false,
        meta: None,
        plus_menu: None,
        chip_menus: Vec::new(),
        on_intent: None,
        model_choices: None, single_provider: false, continue_in: false,
        new_row: None,
    }
}

impl Composer {
    /// Quote blocks inside the field, above the text, 8 apart in the order
    /// they were added (the quote flow).
    pub fn quotes(mut self, quotes: Vec<ComposerQuote>) -> Self {
        self.quotes = quotes;
        self
    }

    /// Context chips above the text.
    pub fn chips(mut self, chips: Vec<ComposerChip>) -> Self {
        self.chips = chips;
        self
    }

    /// The mode chip label.
    pub fn mode(mut self, mode: impl Into<SharedString>) -> Self {
        self.mode = mode.into();
        self
    }

    /// The effort chip (brain glyph + level).
    pub fn effort(mut self, effort: impl Into<SharedString>) -> Self {
        self.effort = Some(effort.into());
        self
    }

    /// The context meter in the toolbar: the ring, and the hover breakdown
    /// that carries the percentage (or the raw token count when the basis
    /// has no window).
    pub fn context(mut self, context: ContextMeterState) -> Self {
        self.context = Some(context);
        self
    }

    /// Pins the context meter's breakdown open (or shut) instead of letting it
    /// follow the pointer — what the keyboard and a static capture both need.
    pub fn context_open(mut self, open: bool) -> Self {
        self.context_open = Some(open);
        self
    }

    /// Draws the "Plan" pill in the toolbar; clicking it emits
    /// [`ComposerIntent::ExitPlan`].
    ///
    /// Plan mode is a client-side overlay — MSP has no plan mode — so the pill
    /// says what the app is doing, not what the session is.
    pub fn plan(mut self, plan: bool) -> Self {
        self.plan = plan;
        self
    }

    /// The draft is a shell line (it starts with `!`): a quiet
    /// "Shell" chip beside the Plan pill says Enter runs it on this Mac
    /// instead of sending it to the agent. A status, not a control: deleting
    /// the `!` is how the person leaves it.
    pub fn shell(mut self, shell: bool) -> Self {
        self.shell = shell;
        self
    }

    /// A turn is running: a Stop of its own stands beside Send, which stays
    /// Send (a message sent now queues or steers, as the host's ⏎ does).
    pub fn streaming(mut self, streaming: bool) -> Self {
        self.streaming = streaming;
        self
    }

    /// Whether the send button is enabled (surface-3 / ink-4 otherwise).
    pub fn can_send(mut self, can_send: bool) -> Self {
        self.can_send = can_send;
        self
    }

    /// Draws the focused state: a 1 px `accent` edge, no ring, in both
    /// variants. The flat box also reads its field's own focus, so a host
    /// rarely needs this.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// The flat composer: one box — `overlay` fill, a 1 px
    /// `line-strong` edge (`accent` while focused), radius 12, min 44,
    /// `＋` inside at the left and send inside at the right — and one quiet
    /// `t-caption` row under it whose controls are text with a chevron (no
    /// bordered chips). Overrides [`Composer::docked`].
    pub fn raised(mut self, raised: bool) -> Self {
        self.raised = raised;
        self
    }

    /// The docked variant: full width, top hairline only, no radius or shadow.
    pub fn docked(mut self, docked: bool) -> Self {
        self.docked = docked;
        self
    }

    /// Leads the toolbar with what the answer is grounded in instead of the
    /// model: the mode chip moves before the model chip and reads as a
    /// knowledge chip — book glyph, chevron, never the quiet docked style.
    /// The assistant screens use it; the harness leads with the model.
    #[expect(dead_code)]
    pub(crate) fn knowledge_first(mut self, knowledge_first: bool) -> Self {
        self.knowledge_first = knowledge_first;
        self
    }

    /// Whether the `+` menu is open (rotates the button); pass the menu element too.
    pub fn plus_menu(mut self, open: bool, menu: Option<impl IntoElement>) -> Self {
        self.plus_open = open;
        self.plus_menu = menu.map(|m| m.into_any_element());
        self
    }

    /// Hangs a picker off one of the toolbar chips. The menu renders inside
    /// that chip's own positioning holder, so it stays anchored to the control
    /// that opened it however wide the composer is; the menu itself is
    /// responsible for lifting onto [`crate::overlay::popover_layer`].
    pub fn chip_menu(mut self, anchor: ComposerChipAnchor, menu: impl IntoElement) -> Self {
        self.chip_menus.push((anchor, menu.into_any_element()));
        self
    }

    /// The meta strip above the card.
    pub fn meta(mut self, meta: ComposerMeta) -> Self {
        self.meta = Some(meta);
        self
    }

    /// How many models the model chip can pick from. The chip shows its
    /// chevron and stays clickable only with more than one choice; unset
    /// keeps the current behaviour (chevron shown, clickable).
    pub fn model_choices(mut self, n: usize) -> Self {
        self.model_choices = Some(n);
        self
    }

    /// The session has started, so picking another provider continues it
    /// there (a hand-off) rather than switching in place: the provider
    /// chip's label says "Continue in…". An unsent draft keeps "provider".
    pub fn continue_in(mut self, started: bool) -> Self {
        self.continue_in = started;
        self
    }

    /// A host with exactly one provider: no provider chip (there is nothing to
    /// pick), and the model chip carries the provider mark instead.
    pub fn single_provider(mut self, single: bool) -> Self {
        self.single_provider = single;
        self
    }

    /// Whether the model chip opens the model picker: more than one choice,
    /// or unset (which keeps the current behaviour).
    fn model_selectable(&self) -> bool {
        self.model_choices.map(|n| n > 1).unwrap_or(true)
    }

    /// A new session's folder control and worktree toggle at the left of
    /// the quiet row ([`ComposerNewRow`]); drawn by the raised variant only.
    pub fn new_row(mut self, row: Option<ComposerNewRow>) -> Self {
        self.new_row = row;
        self
    }

    /// Intent handler.
    pub fn on_intent(mut self, f: impl Fn(ComposerIntent, &mut Window, &mut App) + 'static) -> Self {
        self.on_intent = Some(std::rc::Rc::new(f));
        self
    }
}

/// A quote waiting in the composer (the quote flow): the
/// selection's text, flattened for display; `code` = (language, lines) for a
/// selection inside one code block or Well output; `location` = where lines
/// quoted from a file or a diff came from, e.g.
/// `src/a.rs:12–18`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerQuote {
    /// Stable id; ✕ reports [`ComposerIntent::RemoveChip`] with it.
    pub id: SharedString,
    /// The quoted text as shown (prose flattened; code as written).
    pub text: SharedString,
    /// A code quote: its language and line count.
    pub code: Option<(SharedString, usize)>,
    /// Lines quoted from a file or a diff: the path and line range, which
    /// the caption reads in place of the language (`src/a.rs:12–18 · 7
    /// lines`). The language still names the prompt's fence.
    pub location: Option<SharedString>,
    /// The person's comment on the quote, drawn
    /// under it in their ink.
    pub note: Option<SharedString>,
}

impl ComposerQuote {
    /// The faint line under a code quote: `rust · 2 lines`, or the
    /// location in place of the language when the lines came from a file.
    pub fn caption(&self) -> Option<String> {
        let (lang, lines) = self.code.as_ref()?;
        let count = format!("{lines} line{}", if *lines == 1 { "" } else { "s" });
        let head = self.location.as_ref().unwrap_or(lang);
        Some(if head.is_empty() { count } else { format!("{head} · {count}") })
    }
}

/// The rule's alpha on a quote (white 18 % in dark: the foreground at 18 %).
const QUOTE_RULE_ALPHA: f32 = 0.18;

/// One quote block inside the composer field: a 2 px rule at
/// 18 %, padding 1 / 28 / 1 / 12, text 14.3 / 22 muted clamped to 2 lines,
/// ✕ (20, r 4) top-right "Remove quote". A code quote: mono 12.65 / 20,
/// 3 lines, then `rust · 2 lines` in faint 12.1 — `src/a.rs:12–18 · 7
/// lines` for lines quoted from a file or a diff ([`ComposerQuote::caption`]).
fn composer_quote_block(id: &ElementId, q: &ComposerQuote, p: &aui_tokens::Palette, remove: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> gpui::AnyElement {
    // Between FG and muted: the `code-ink` token.
    let code_ink = p.code_ink;
    let body = match q.caption() {
        Some(caption) => v_flex()
            .child(
                div()
                    .font_family(scale::FONT_MONO)
                    .role_size(TextRole::Caption, cx)
                    .line_height(px(scale::LH_LINE))
                    .text_color(code_ink)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .line_clamp(3)
                    .max_h(px(60.0))
                    .child(q.text.clone()),
            )
            .child(
                div()
                    .mt(px(2.0))
                    .font_family(scale::FONT_UI)
                    .role_size(TextRole::Caption, cx)
                    .line_height(px(scale::LH_CHIP))
                    .text_color(p.ink_4)
                    .child(caption),
            ),
        None => v_flex().child(
            div().font_family(scale::FONT_UI).role_size(TextRole::Body, cx).line_height(px(scale::LH_QUOTE)).text_color(p.fg_muted).line_clamp(2).max_h(px(44.0)).overflow_hidden().child(q.text.clone()),
        ),
    };
    let body = body.when_some(q.note.clone(), |body, note| {
        body.child(div().mt(px(4.0)).ui(TextRole::Body, cx).text_color(p.ink).line_clamp(3).overflow_hidden().child(note))
    });
    div()
        .id(named_child(id, "quote-", &q.id))
        .relative()
        .w_full()
        .pt(px(1.0))
        .pb(px(1.0))
        .pl(px(12.0))
        .pr(px(28.0))
        .border_l(px(2.0))
        .border_color(p.fg.alpha(QUOTE_RULE_ALPHA))
        .role(gpui::Role::Group)
        .aria_label(SharedString::from(match &q.note {
            Some(note) => format!("Comment: {note} on {}", q.text),
            None => format!("Quote: {}", q.text),
        }))
        .child(body)
        .child(
            div()
                .id(named_child(id, "quote-x-", &q.id))
                .absolute()
                .right(px(0.0))
                .top(px(1.0))
                .size(px(20.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .paint_states(StatePaint::new(), p)
                .role(gpui::Role::Button)
                .aria_label("Remove quote")
                .on_click(remove)
                .child(icon(IconName::X).size(px(11.0)).color(p.fg_muted)),
        )
        .into_any_element()
}

/// One attachment chip in the raised composer:
/// Raised-lit, radius 6, a `line` border, 32 tall. An image leads with its 30 px
/// thumbnail (radius 5, 1 px in); a file with its glyph and `TYPE · size`
/// muted; a quote with the edit glyph, its first words and `quote`. While it
/// uploads the thumbnail dims to 50 % and a 2 px foreground sweep runs along
/// the chip's bottom; failed, the name turns danger and the reason is the
/// meta. ✕ removes it.
fn attachment_chip(id: &ElementId, c: &ComposerChip, p: &aui_tokens::Palette, remove: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
    let uploading = c.state == ComposerChipState::Uploading;
    let failed = match &c.state {
        ComposerChipState::Failed(reason) => Some(reason.clone()),
        _ => None,
    };
    let thumb = c.thumbnail.clone().filter(|_| c.kind == ComposerChipKind::Image);
    let mut chip = h_flex()
        .id(named_child(id, "chip-", &c.id))
        .relative()
        .flex_none()
        .h(px(ATTACH_CHIP_H))
        .pl(px(if thumb.is_some() { 1.0 } else { 8.0 }))
        .pr(px(4.0))
        .gap(px(6.0))
        .items_center()
        .rounded(px(ATTACH_CHIP_RADIUS))
        .bg(crate::util::raised_lit(p, p.surface_2))
        .border_1()
        .border_color(p.line)
        .overflow_hidden()
        .font_family(scale::FONT_UI)
        .role_size(TextRole::Body, cx)
        .whitespace_nowrap()
        .text_color(p.ink);
    chip = match (&thumb, c.kind) {
        (Some(image), _) => chip.child(
            div()
                .flex_none()
                .size(px(CHIP_THUMB))
                .rounded(px(5.0))
                .overflow_hidden()
                .when(uploading, |d| d.opacity(0.5))
                .child(gpui::img(image.clone()).object_fit(gpui::ObjectFit::Cover).w_full().h_full()),
        ),
        (None, ComposerChipKind::Image) => chip.child(icon(IconName::Image).size(px(13.0)).color(p.fg_muted)),
        (None, ComposerChipKind::File) => chip.child(icon(IconName::File).size(px(13.0)).color(p.fg_muted)),
        (None, ComposerChipKind::Quote) => chip.child(icon(IconName::Edit).size(px(13.0)).color(p.fg_muted)),
        (None, ComposerChipKind::Mention) => chip.child(div().mono(TextRole::Caption, cx).text_color(p.fg_muted).child("@")),
        (None, ComposerChipKind::Skill) => chip.child(div().mono(TextRole::Caption, cx).text_color(p.fg_muted).child("$")),
    };
    let label: SharedString = if c.kind == ComposerChipKind::Quote { format!("“{}”", c.label).into() } else { c.label.clone() };
    chip = chip.child(div().max_w(px(260.0)).truncate().when(failed.is_some(), |d| d.text_color(p.danger)).child(label));
    let meta: Option<SharedString> = match (&failed, c.kind) {
        (Some(reason), _) => Some(reason.clone()),
        (None, ComposerChipKind::Quote) => Some("quote".into()),
        (None, ComposerChipKind::File) => c.detail.clone(),
        _ => None,
    };
    if let Some(meta) = meta {
        chip = chip.child(div().flex_none().role_size(TextRole::Caption, cx).text_color(p.fg_muted).child(meta));
    }
    if c.removable {
        chip = chip.child(
            div()
                .id(named_child(id, "chip-x-", &c.id))
                .flex_none()
                .size(px(20.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .paint_states(StatePaint::new(), p)
                .role(gpui::Role::Button)
                .aria_label(SharedString::from(format!("Remove {}", c.label)))
                .on_click(remove)
                .child(icon(IconName::X).size(px(CHIP_X)).color(p.fg_muted)),
        );
    }
    if uploading {
        // A 2 px foreground sweep, 35 % of the chip wide, every 1.6 s.
        let phase = aui_motion::looping((named_child(id, "chip-sweep-", &c.id), "sweep"), aui_motion::Loop::linear(UPLOAD_SWEEP), window, cx);
        chip = chip.child(div().absolute().bottom_0().left(gpui::relative(phase * 1.35 - 0.35)).w(gpui::relative(0.35)).h(px(2.0)).bg(p.ink));
    }
    chip.into_any_element()
}

impl RenderOnce for Composer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let id = self.id.clone();
        let model_selectable = self.model_selectable();
        let control = cx.aui().metrics.control_md;
        let handler = self.on_intent.clone();
        let emit = move |intent: ComposerIntent| {
            let handler = handler.clone();
            move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                if let Some(h) = &handler {
                    h(intent.clone(), w, cx)
                }
            }
        };

        // Chips row.
        let mut chips_row = h_flex().w_full().flex_wrap().gap(px(CHIPS_GAP));
        // The flat box: chips sit 8 in from the box's 4 px side padding.
        chips_row = if self.raised { chips_row.px(px(RAISED_TEXT_PAD_X)).pt(px(RAISED_TEXT_PAD_X)) } else { chips_row.pt(px(CHIPS_PAD_TOP)).px(px(CHIPS_PAD_X)) };
        for c in self.chips.iter().filter(|_| self.raised) {
            chips_row = chips_row.child(attachment_chip(&id, c, &p, emit(ComposerIntent::RemoveChip(c.id.clone())), window, cx));
        }
        for c in self.chips.iter().filter(|_| !self.raised) {
            // An image with a decoded preview wears its thumbnail: a rounded
            // tile in place of the glyph, in a pill sized to the tile.
            if c.kind == ComposerChipKind::Image {
                if let Some(thumb) = &c.thumbnail {
                    let tile = div()
                        .size(px(CHIP_THUMB))
                        .rounded(px(scale::R_SM))
                        .overflow_hidden()
                        .child(gpui::img(thumb.clone()).object_fit(gpui::ObjectFit::Cover).w_full().h_full());
                    let mut pill = div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .h(px(IMAGE_CHIP_H))
                        .pl(px(IMAGE_CHIP_PAD_L))
                        .pr(px(IMAGE_CHIP_PAD_R))
                        .gap(px(IMAGE_CHIP_GAP))
                        .rounded(px(scale::R_SM))
                        .border_1()
                        .border_color(p.line)
                        .bg(p.surface_1)
                        .font_family(scale::FONT_UI)
                        .role_size(TextRole::Caption, cx)
                        .line_height(relative(1.0))
                        .medium()
                        .whitespace_nowrap()
                        .text_color(p.fg_muted)
                        .child(tile)
                        .child(c.label.clone());
                    if c.removable {
                        let remove = emit(ComposerIntent::RemoveChip(c.id.clone()));
                        pill = pill.child(
                            div()
                                .id(named_child(&id, "chip-x-", &c.id))
                                .cursor_pointer()
                                .role(gpui::Role::Button)
                                .aria_label(SharedString::from(format!("Remove {}", c.label)))
                                .on_click(remove)
                                .child(icon(IconName::X).size(px(CHIP_X)).color(p.ink_4)),
                        );
                    }
                    chips_row = chips_row.child(pill);
                    continue;
                }
            }
            let leading: gpui::AnyElement = match c.kind {
                ComposerChipKind::Mention => div().mono(TextRole::Caption, cx).line_height(relative(1.0)).text_color(p.accent_ink).child("@").into_any_element(),
                ComposerChipKind::Skill => div().mono(TextRole::Caption, cx).line_height(relative(1.0)).text_color(p.accent_ink).child("$").into_any_element(),
                ComposerChipKind::Image => icon(IconName::Image).size(px(CHIP_GLYPH)).into_any_element(),
                ComposerChipKind::File => icon(IconName::File).size(px(CHIP_GLYPH)).into_any_element(),
                ComposerChipKind::Quote => icon(IconName::Edit).size(px(CHIP_GLYPH)).into_any_element(),
            };
            let mut el = chip(named_child(&id, "chip-", &c.id), c.label.clone()).leading(leading);
            // A file names its kind and size after the glyph, muted.
            if c.kind == ComposerChipKind::File {
                if let Some(detail) = &c.detail {
                    el = el.detail(detail.clone());
                }
            }
            if c.removable {
                let remove = emit(ComposerIntent::RemoveChip(c.id.clone()));
                el = el.trailing(
                    div()
                        .id(named_child(&id, "chip-x-", &c.id))
                        .cursor_pointer()
                        .role(gpui::Role::Button)
                        .aria_label(SharedString::from(format!("Remove {}", c.label)))
                        .on_click(remove).child(icon(IconName::X).size(px(CHIP_X)).color(p.ink_4)));
            }
            chips_row = chips_row.child(el);
        }

        // Text area. The a11y frame is the node assistive technology sees:
        // role, the "Message" label and the live value, with SetValue /
        // ReplaceSelectedText / Focus routed into the state so dictation,
        // VoiceOver and automation write through it instead of into the void.
        let raised = self.raised;
        let docked = self.docked && !raised;
        let text = crate::a11y_text::a11y_text_field((id.clone(), "text"), "Message", &self.state, true, cx)
            .w_full()
            .min_h(px(if raised { RAISED_TEXT_MIN_H } else if docked { DOCKED_TEXT_MIN_H } else { TEXT_MIN_H }))
            .when(!raised, |d| {
                d.pt(px((TEXT_PAD_TOP - KIT_EDITOR_PAD_Y).max(0.0)))
                    .pl(px((if docked { DOCKED_TEXT_PAD_L } else { TEXT_PAD_X }) - KIT_EDITOR_PAD_X))
                    .pr(px(TEXT_PAD_X - KIT_EDITOR_PAD_X))
                    .pb(px((TEXT_PAD_BOTTOM - KIT_EDITOR_PAD_Y).max(0.0)))
                    // The kit pads more than the CSS asks for at the bottom; pull the bar up by the difference.
                    .mb(px((TEXT_PAD_BOTTOM - KIT_EDITOR_PAD_Y).min(0.0)))
            })
            // The kit's own editor padding (8 / 10), less 2 px each side,
            // so the text starts 8 past the `＋`.
            .when(raised, |d| d.mx(px(RAISED_TEXT_PAD_X - KIT_EDITOR_PAD_X)))
            // Composer text is `t-read` in every composer.
            .ui(TextRole::Read, cx)
            .text_color(p.ink)
            .capture_action({
                let state = self.state.clone();
                move |_: &Paste, window, _| reveal_caret_after_paste(state.clone(), window)
            })
            .child(
                Textarea::new(&self.state)
                    .appearance(false)
                    .bordered(false)
                    .text_size(TextRole::Read.size(cx))
                    .line_height(TextRole::Read.line_height(cx)),
            );

        // Toolbar.
        let plus_turn = spring_phase((id.clone(), "plus"), self.plus_open, SpringKind::Swap, window, cx);
        let plus = icon_button((id.clone(), "plus"), IconName::Plus)
            .accessibility_label("Attach or add")
            // Its tooltip would sit on the open menu.
            .menu_open(self.plus_open)
            .on_click(emit(ComposerIntent::TogglePlus));
        // The flat box's `＋` is a ghost icon button inside it, at the left.
        let plus = if raised { plus.ghost() } else { plus };
        let plus_glyph_turn = radians(plus_turn * PLUS_TURN);
        let plus_holder = div()
            .relative()
            .flex_none()
            .child(plus.icon_size(px(0.0)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(IconName::Plus).color(if raised { p.fg_muted } else { p.ink }).rotate(plus_glyph_turn)),
            )
            .children(self.plus_menu);

        let enabled = self.can_send;
        let send = if raised {
            // The composer's only solid fill. Empty: the
            // round 28 px button at Floating with a `line` border and a muted
            // arrow. Ready (a draft, an attachment or a queued line): the
            // foreground fill, a frame-coloured arrow, no border. The fill
            // cross-fades in 80 ms. Nothing moves.
            let bg: gpui::Hsla = tween((id.clone(), "send-fill"), if enabled { p.ink } else { p.overlay }, SEND_FADE, window, cx);
            let ink = if enabled { p.bg } else { p.fg_muted };
            div().flex_none().size(control).flex().items_center().justify_center().child(
                div()
                    .id((id.clone(), "send"))
                    .relative()
                    .size(control)
                    .rounded_full()
                    .when(!enabled, |d| d.border_1().border_color(p.line))
                    .paint_states(StatePaint::new().on(bg), &p)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .debug_selector(|| "composer-send".to_owned())
                    .aria_label("Send")
                    .on_click(emit(ComposerIntent::Send))
                    .child(icon(IconName::ArrowUp).size(px(SEND_ICON)).color(ink).lit(true)),
            )
        } else {
            let glyph_color = if enabled { p.bg } else { p.ink_4 };
            let send_bg = tween((id.clone(), "send-bg"), if enabled { p.accent } else { p.surface_3 }, Tween::FAST, window, cx);
            div().flex_none().size(control).flex().items_center().justify_center().child(
                div()
                    .id((id.clone(), "send"))
                    .size(control)
                    .rounded(px(scale::R_SM))
                    .paint_states(StatePaint::new().on(send_bg), &p)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .debug_selector(|| "composer-send".to_owned())
                    .aria_label("Send")
                    .on_click(emit(ComposerIntent::Send))
                    .child(icon(IconName::ArrowUp).size(px(SEND_ICON)).color(glyph_color)),
            )
        };
        // Stop is a control of its own, left of Send, so Send neither moves
        // nor changes meaning under the pointer.
        let send = h_flex()
            .flex_none()
            .items_center()
            .gap(px(STOP_GAP))
            .when(self.streaming, |row| {
                row.child(
                    div()
                        .id((id.clone(), "stop"))
                        .debug_selector(|| "composer-stop".to_owned())
                        .flex_none()
                        .size(control)
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|d| if raised { d.rounded_full() } else { d.rounded(px(scale::R_SM)) })
                        .border_1()
                        .border_color(p.line_strong)
                        .paint_states(StatePaint::new().on(p.overlay), &p)
                        .cursor_pointer()
                        .role(gpui::Role::Button)
                        .aria_label("Stop")
                        .on_click(emit(ComposerIntent::Stop))
                        .child(div().size(px(STOP_SQUARE)).rounded(px(2.0)).bg(p.ink)),
                )
            })
            .child(send);

        // Each chip sits in its own positioning holder so the picker that
        // hangs off it is anchored to the control, not to the toolbar.
        let mut menus = self.chip_menus;
        let mut anchored = |anchor: ComposerChipAnchor, chip: gpui::AnyElement| {
            let mut holder = div().relative().flex_none().child(chip);
            let mut rest = Vec::new();
            for (at, menu) in menus.drain(..) {
                if at == anchor {
                    holder = holder.child(menu);
                } else {
                    rest.push((at, menu));
                }
            }
            menus = rest;
            holder
        };
        // The quiet row's controls are text with a chevron; the
        // docked and card variants keep their bordered chips.
        let style = |c: crate::data::Chip| if raised { c.text_control() } else { c.composer() };
        // The provider chip carries the mark; the model chip carries only the
        // model name, so the mark is never drawn twice in one row.
        let provider_label = provider_display_name(self.provider);
        let mut provider_chip = style(chip((id.clone(), "provider"), provider_label.clone()))
            .leading(provider_mark(self.provider).size(px(if raised { RAISED_MARK } else { CHIP_MARK })))
            .accessibility_label(SharedString::from(if self.continue_in {
                format!("{provider_label}, continue in…")
            } else {
                format!("{provider_label}, provider")
            }))
            .on_click(emit(ComposerIntent::Provider));
        // `Provider · Model`: in the quiet row the provider reads as the
        // model's prefix, so only the model wears the chevron.
        if !raised {
            provider_chip = provider_chip.chevron();
        }
        let mut model_chip = style(chip((id.clone(), "model"), self.model.clone()))
            .accessibility_label(SharedString::from(format!("{}, model", self.model)));
        if self.single_provider {
            model_chip = model_chip.leading(provider_mark(self.provider).size(px(if raised { RAISED_MARK } else { CHIP_MARK })));
        }
        if model_selectable {
            model_chip = model_chip.chevron().on_click(emit(ComposerIntent::Model));
        }
        let mode_chip = {
            let mode = style(chip((id.clone(), "mode"), self.mode.clone()))
                .accessibility_label(SharedString::from(format!(
                    "{}, {}",
                    self.mode,
                    if self.knowledge_first { "grounding" } else { "approval mode" }
                )))
                .on_click(emit(ComposerIntent::Mode));
            if self.knowledge_first {
                // The grounding chip: what the answer is grounded in, read left to right.
                mode.leading(icon(IconName::Book).size(px(CHIP_GLYPH))).chevron()
            } else if raised {
                mode.chevron()
            } else {
                // The floating card's mode chip is active with a chevron; the
                // docked one is quiet.
                let mode = mode.active(!docked);
                if docked { mode } else { mode.chevron() }
            }
        };
        let provider_chip = anchored(ComposerChipAnchor::Provider, provider_chip.into_any_element());
        let model_chip = anchored(ComposerChipAnchor::Model, model_chip.into_any_element());
        let mode_chip = anchored(ComposerChipAnchor::Mode, mode_chip.into_any_element());
        let effort_chip = self.effort.as_ref().map(|effort| {
            let mut c = style(chip((id.clone(), "effort"), effort.clone()))
                .accessibility_label(SharedString::from(format!("{effort}, reasoning effort")))
                .on_click(emit(ComposerIntent::Effort));
            c = if raised { c.chevron() } else { c.leading(icon(IconName::Brain).size(px(CHIP_GLYPH))) };
            anchored(ComposerChipAnchor::Effort, c.into_any_element())
        });
        // The new-session row: `folder ▾`, then "Own
        // worktree" — its glyph a check when on, the branch when off, a
        // spinner while the draft moves.
        let new_row = self.new_row.as_ref().filter(|_| raised).map(|row| {
            let mut folder = style(chip((id.clone(), "folder"), row.folder.clone()))
                .chevron()
                .accessibility_label(SharedString::from(format!("{}, folder", row.folder)));
            if !row.busy {
                folder = folder.on_click(emit(ComposerIntent::Folder));
            }
            let folder = anchored(ComposerChipAnchor::Folder, folder.into_any_element());
            let worktree = row.worktree.map(|state| {
                let (glyph, word): (gpui::AnyElement, &str) = match state {
                    ComposerWorktree::On => (icon(IconName::Check).size(px(CHIP_GLYPH)).into_any_element(), "on"),
                    ComposerWorktree::Off => (icon(IconName::Branch).size(px(CHIP_GLYPH)).into_any_element(), "off"),
                    ComposerWorktree::Busy => (
                        crate::data::spinner((id.clone(), "worktree-busy")).size(px(CHIP_GLYPH)).muted(cx).into_any_element(),
                        "being set up",
                    ),
                };
                let mut toggle = style(chip((id.clone(), "worktree"), SharedString::from("Own worktree")))
                    .leading(glyph)
                    .active(state == ComposerWorktree::On)
                    .role(gpui::Role::CheckBox)
                    .accessibility_label(SharedString::from(format!("Own worktree, {word}")));
                if state != ComposerWorktree::Busy && !row.busy {
                    toggle = toggle.on_click(emit(ComposerIntent::Worktree));
                }
                toggle
            });
            (folder, worktree)
        });
        let plan_chip = self.plan.then(|| {
            // Plan mode is the app's own overlay, so its pill is an active chip
            // that turns itself off rather than a status pill.
            style(chip((id.clone(), "plan"), SharedString::from("Plan")))
                .active(true)
                .leading(icon(IconName::List).size(px(CHIP_GLYPH)))
                .trailing(icon(IconName::X).size(px(CHIP_X)).color(p.ink_4))
                .accessibility_label("Plan mode on, turn off")
                .on_click(emit(ComposerIntent::ExitPlan))
        });
        let shell_chip = self.shell.then(|| {
            style(chip((id.clone(), "shell"), SharedString::from("Shell")))
                .active(true)
                .leading(icon(IconName::Terminal).size(px(CHIP_GLYPH)))
                .role(gpui::Role::Status)
                .accessibility_label("Shell command: runs on this Mac")
        });
        let meter = self.context.map(|context| {
            let handler = self.on_intent.clone();
            let clicked = self.on_intent.clone();
            let mut meter = context_meter((id.clone(), "context"), context)
                .on_compact(move |w, cx| {
                    if let Some(h) = &handler {
                        h(ComposerIntent::Compact, w, cx)
                    }
                })
                .on_click(move |w, cx| {
                    if let Some(h) = &clicked {
                        h(ComposerIntent::Context, w, cx)
                    }
                });
            if let Some(open) = self.context_open {
                meter = meter.open(open);
            }
            meter
        });

        if raised {
            // one box — `overlay` fill, a 1 px `line-strong` edge
            // that turns `accent` while the field holds the keyboard (no
            // ring, no glow), radius 12, min 44 — with `＋` inside at the left and send
            // inside at the right; quotes and attachments above the text.
            // The focus is read from the field's own handle, so no host has to
            // report it.
            use gpui::Focusable as _;
            let focused = self.focused || self.state.read(cx).focus_handle(cx).contains_focused(window, cx);
            let edge = tween((id.clone(), "field-edge"), if focused { p.accent } else { p.line_strong }, SEND_FADE, window, cx);
            // `＋` and send sit centred on the first line and stay at the
            // bottom as the text grows.
            let control_inset = ((TextRole::Read.spec(cx).line_height + 2.0 * KIT_EDITOR_PAD_Y - f32::from(control)) / 2.0).max(0.0);
            let mut field = composer_box(edge, cx).id(id.clone()).min_h(px(box_min_h(cx))).px(px(FIELD_PAD));
            if !self.quotes.is_empty() {
                let mut stack = v_flex().w_full().gap(px(8.0)).px(px(RAISED_TEXT_PAD_X)).pt(px(RAISED_TEXT_PAD_X));
                for q in &self.quotes {
                    stack = stack.child(composer_quote_block(&id, q, &p, emit(ComposerIntent::RemoveChip(q.id.clone())), cx));
                }
                field = field.child(stack);
            }
            if !self.chips.is_empty() {
                field = field.child(chips_row);
            }
            field = field.child(
                h_flex()
                    .w_full()
                    .items_end()
                    .gap(px(RAISED_GAP))
                    .child(div().flex_none().pb(px(control_inset)).child(plus_holder))
                    .child(div().flex_1().min_w(px(0.0)).child(text))
                    .child(div().flex_none().pb(px(control_inset)).child(send)),
            );
            // One quiet row under the box (`t-caption`): left — what the
            // session is in (the grounding chip on the assistant screens, the
            // Plan pill); right — `Provider · Model`, effort, mode, the ring.
            let mut left = h_flex().flex_none().items_center().gap(px(RAISED_GAP));
            // A narrow column (a worker beside its lead) takes a second row:
            // the mode ran off the window's edge.
            let mut right = h_flex().flex_initial().min_w(px(0.0)).flex_wrap().justify_end().items_center().gap(px(RAISED_GAP));
            let dot = || div().flex_none().text_role(TextRole::Caption, cx).text_color(p.ink_4).child("·");
            if let Some((folder, worktree)) = new_row {
                left = left.child(folder).children(worktree);
            }
            if !self.single_provider {
                right = right.child(provider_chip).child(dot());
            }
            right = right.child(model_chip).children(effort_chip);
            if self.knowledge_first {
                left = left.child(mode_chip);
            } else {
                right = right.child(mode_chip);
            }
            left = left.children(shell_chip).children(plan_chip);
            right = right.children(meter.map(|m| div().relative().flex_none().child(m)));
            let controls = h_flex().w_full().mt(px(CONTROLS_TOP)).px(px(CONTROLS_PAD_X)).child(left).child(div().flex_1()).child(right);
            return v_flex().w_full().child(field).child(controls).into_any_element();
        }

        let mut bar = h_flex().relative().w_full().gap(px(BAR_GAP)).pt(px(BAR_PAD_TOP)).px(px(if docked { DOCKED_BAR_PAD_X } else { BAR_PAD_X })).pb(px(BAR_PAD_BOTTOM));
        bar = bar.child(plus_holder);
        bar = match (self.knowledge_first, self.single_provider) {
            (true, false) => bar.child(mode_chip).child(provider_chip).child(model_chip),
            (true, true) => bar.child(mode_chip).child(model_chip),
            (false, false) => bar.child(provider_chip).child(model_chip).child(mode_chip),
            (false, true) => bar.child(model_chip).child(mode_chip),
        };
        bar = bar.children(effort_chip).children(shell_chip).children(plan_chip);
        if let Some(meter) = meter {
            bar = bar.child(div().ml(px(CONTEXT_MARGIN)).relative().flex_none().child(meter));
        }
        bar = bar.child(div().flex_1()).child(send);

        let mut card = v_flex().id(id.clone()).w_full().bg(p.surface_1);
        card = if docked {
            card.border_t_1().border_color(p.line)
        } else {
            card.rounded(px(CARD_RADIUS)).border_1().border_color(if self.focused { p.accent } else { p.line_strong })
        };
        if !self.chips.is_empty() {
            card = card.child(chips_row);
        }
        card = card.child(text).child(bar);

        let mut root = v_flex().w_full();
        if let Some(meta) = self.meta {
            root = root.child(
                h_flex()
                    .w_full()
                    .gap(px(META_GAP))
                    .px(px(META_PAD_X))
                    .mono(TextRole::Caption, cx)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(p.fg_muted)
                    .whitespace_nowrap()
                    .child(format!("⎇ {}", meta.branch))
                    .child(
                        h_flex()
                            .gap(px(METER_GAP))
                            .child("context")
                            .child(div().w(px(METER_W)).h(px(METER_H)).rounded(px(METER_H / 2.0)).bg(p.surface_3).overflow_hidden().child(div().h_full().w(px(METER_W * meta.context.clamp(0.0, 1.0))).bg(p.accent)))
                            .child(format!("{}%", (meta.context * 100.0).round())),
                    )
                    .child(meta.cost)
                    .child(div().flex_1())
                    .child(meta.hint),
            );
        }
        root.child(card).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ClipboardItem, TestAppContext, VisualTestContext};

    struct Host {
        text: Entity<TextareaState>,
    }

    impl gpui::Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            composer("paste", &self.text, Provider::Codex, "gpt-5").raised(true)
        }
    }

    struct Busy {
        text: Entity<TextareaState>,
        streaming: bool,
        got: std::rc::Rc<std::cell::RefCell<Vec<ComposerIntent>>>,
    }

    impl gpui::Render for Busy {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let got = self.got.clone();
            composer("busy", &self.text, Provider::Codex, "gpt-5").raised(true).streaming(self.streaming).can_send(true).on_intent(move |intent, _, _| got.borrow_mut().push(intent.clone()))
        }
    }

    /// Harness plan 101 F12: Send turned into Stop under the pointer. Send
    /// keeps its place and its meaning while a turn runs; Stop is its own.
    #[gpui::test]
    fn send_stays_send_while_a_turn_runs(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(|window, cx| Busy { text: cx.new(|cx| composer_state("Ask", window, cx)), streaming: false, got: got.clone() });
        cx.run_until_parked();
        let send = cx.debug_bounds("composer-send").expect("Send");
        assert!(cx.debug_bounds("composer-stop").is_none(), "nothing to stop");
        host.update(cx, |host, cx| {
            host.streaming = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("composer-send").expect("Send"), send, "it does not move");
        cx.simulate_click(send.center(), gpui::Modifiers::none());
        let stop = cx.debug_bounds("composer-stop").expect("Stop");
        cx.simulate_click(stop.center(), gpui::Modifiers::none());
        assert_eq!(*got.borrow(), vec![ComposerIntent::Send, ComposerIntent::Stop]);
    }

    /// A test window runs no next-frame callbacks, so the step they
    /// run is called here, after the pasted text has been drawn.
    #[gpui::test]
    fn a_paste_taller_than_the_box_ends_with_its_caret_in_view(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let (host, vcx) = cx.add_window_view(|window, cx| Host { text: cx.new(|cx| composer_state("Ask", window, cx)) });
        let vcx: &mut VisualTestContext = vcx;
        let text = host.read_with(vcx, |host, _| host.text.clone());
        vcx.update(|window, cx| text.update(cx, |text, cx| text.focus(window, cx)));
        vcx.run_until_parked();
        let pasted = (1..=40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(pasted)));
        vcx.dispatch_action(Paste);
        vcx.run_until_parked();
        vcx.update(|window, cx| reveal_caret(&text, window, cx));
        vcx.run_until_parked();
        text.read_with(vcx, |text, _| {
            let (caret, _) = text.cursor_layout().expect("the caret is laid out");
            let field = text.input_bounds();
            assert!(text.value().ends_with("line 40"), "the paste went in");
            // The caret is reported where it lies in the text, before scrolling.
            let (top, bottom) = (caret.top() + text.scroll_offset().y, caret.bottom() + text.scroll_offset().y);
            assert!(top >= field.top() && bottom <= field.bottom(), "caret {top:?}..{bottom:?} outside {field:?}");
        });
    }
}
