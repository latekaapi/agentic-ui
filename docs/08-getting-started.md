# Getting started

Build an agent app on `aui` in one file. The running thread of this guide is
[`crates/aui/examples/minimal.rs`](../crates/aui/examples/minimal.rs). Run it
from the library checkout:

```sh
cargo run -p aui --example minimal
```

It opens one window with the three-pane shell: a sidebar with a few nav rows, a
transcript in the centre, a docked composer under it, and the right pane closed.
Type something, press the send button, and the app appends your turn, raises one
approval card. Allow it with `Y`, `A` or a click to stream a canned reply
through `Delta`. Press `N` or click Deny to decline the request.

![The minimal example at rest](images/minimal.png)

![The same window with the approval card pending](images/minimal-approval.png)

The example illustrates initialization, data flow and keyboard handling.

---

## 1. Add the crates

Use `aui` for the components and match the gpui dependencies in the workspace
[`Cargo.toml`](../Cargo.toml). These paths assume sibling checkouts.

```toml
[dependencies]
aui = { path = "../agentic-ui/crates/aui" }
gpui = { package = "gpui-pre", version = "=0.3.12" }
gpui-kit = "=0.9.1"
```

Use the re-exports `aui::protocol` for `Session`, `Turn`, `Block` and `Delta`,
`aui::tokens` for theming, `aui::motion` for animations and `aui::icons` for
glyphs. The browser and terminal backends are separate crates. See the
[crate list](../README.md#crates) for their roles.

Build the API reference with `cargo doc --workspace --no-deps --open`.

## 2. The init sequence

Install the asset source and initialize the library before opening a window.
This excerpt assumes the example's `MinimalApp` type is in scope.

```rust
fn main() {
    // 1. The asset source: `aui-icons` layered over gpui-kit's Lucide set.
    gpui_kit::application().with_assets(aui::assets::AuiAssets).run(|cx| {
        // 2. gpui_kit::init → bundled fonts → theme registry → keymap.
        aui::init(aui::tokens::ThemeKind::Dark, cx);
        let options = gpui_kit::component::TitleBar::window_options();
        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| MinimalApp::new(window, cx));
            cx.new(|cx| gpui_kit::component::Root::new(view, window, cx))
        })
        .expect("open window");
        cx.activate(true);
    });
}
```

`AuiAssets` serves the library's icons and falls back to gpui-kit's assets.
`aui::init` initializes gpui-kit, installs fonts and themes, and binds the
keymap. Use `gpui_kit::component::Root` as the window root for overlays.
`TitleBar::window_options()` configures the frameless window for the shell.

## 3. Data in, intents out

The app owns the transcript and view state. The components in this example
read the data they receive and report user actions through closures.

The transcript is an `aui::protocol::Session`. These are some of the fields
the example keeps on its view:

```rust
struct MinimalApp {
    session: Session,               // the transcript, pure data
    composer: Entity<TextareaState>,// gpui-kit's text buffer
    sidebar_open: bool,
    right_open: bool,
    // …focus handles and the tasks that keep timers alive
}
```

A `Session` holds the provider, model, permission mode, working directory
and ordered turns. `Turn::User` carries text and attachments, and
`Turn::Assistant` carries `Block` values. Both variants have an optional
timestamp. The example renders `Block::Text` with `prose` and
`Block::Approval` with `approval_card`.

In a gpui view, `cx.listener` binds a component callback to the view. The
composer emits `ComposerIntent::Send`, which calls the example's `send`
method. The approval card's `on_decide` callback calls `decide` with an
`ApprovalDecision` such as `Once`, `Always` or `Deny`.

### Streaming with `Delta`

The example's timer loop sends `aui::protocol::Delta` values. An app can use
the same data from a provider adapter and fold it in with `Session::apply`.

| delta | what it does |
| --- | --- |
| `TurnStarted { turn }` | appends a turn |
| `BlockAdded { turn_id, block }` | appends a card to a turn |
| `TextDelta { turn_id, block_index, text }` | appends a chunk to a `Block::Text` |
| `BlockUpdated { turn_id, block_index, block }` | replaces a card in place — how an approval goes from pending to resolved |
| `TurnFinished { turn_id, meta }` | clears every `streaming` flag and settles the footer meta |

`Session::apply` ignores updates to missing turns or blocks. The example uses
a separate run counter to stop writing to a stream after the user abandons it:

```rust
if this.run != run { return false; }
```

## 4. Theming

Read colours from the active palette and use named tokens for spacing and
radii. Import `ActiveAui` to read the theme through `cx.aui()` and `AuiStyled`
to apply text roles.

```rust
use aui::tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, px, Styled};

let p = cx.aui().colors;
div()
    .bg(p.surface_1)
    .text_color(p.ink)
    .rounded(px(scale::R_LG))
    .p(px(scale::SP_6))
    .text_role(TextRole::Body, cx)
```

`AuiTheme::set_kind` changes the light or dark palette and
`AuiTheme::set_density` changes the active density. Check components in both
colour themes.

## 5. Text size

Each `TextRole` resolves to a font, size, weight and line height using the
current `Density` and `TextSize`. Use `text_role(role, cx)` or choose the face
with `ui(role, cx)` or `mono(role, cx)`. To apply the larger text setting:

```rust
use aui::tokens::{AuiTheme, TextSize};

AuiTheme::set_text_size(TextSize::Large, Some(window), cx);
```

## 6. Motion

Sample motion as you render the element. The example uses `stream_reveal`
to fade and lift new transcript blocks into view:

```rust
let reveal = stream_reveal(id.clone(), index, settled, window, cx);
div().relative().top(reveal.offset_y).opacity(reveal.opacity).child(body)
```

Use `spring` or `spring_px` for movement, `presence` for enter and exit,
`collapse` for height and `stagger_delay` for the timing between items.
Animations honor the reduced-motion setting. Render overlays that must paint
above later siblings through `aui::overlay::popover_layer`.

## 7. Keyboard

Declare a **key context** on the element that handles a keyboard action.
`aui::init` installs the library's bindings.

| keys | action | context |
| --- | --- | --- |
| `cmd-b` / `cmd-k` / `cmd-\` | `ToggleSidebar` / `TogglePalette` / `ToggleRightPane` | anywhere |
| `up` / `down` / `enter` | `SelectPrev` / `SelectNext` / `Confirm` | `MENU_CONTEXT` |
| `y` / `a` / `n` | `ApproveOnce` / `ApproveAlways` / `Deny` | `APPROVAL_CONTEXT` |
| `escape` | `Cancel` | `MENU_CONTEXT`, `APPROVAL_CONTEXT`, `ROOT_CONTEXT` |
| `tab` / `shift-tab` | `FocusNext` / `FocusPrev` | `ROOT_CONTEXT` |

Put `ROOT_CONTEXT` on the root element. In the example, the pending approval
card gets `APPROVAL_CONTEXT` and gets focused before it handles its actions:

```rust
if *state == ApprovalState::Pending {
    holder = holder
        .key_context(aui::keys::APPROVAL_CONTEXT)
        .track_focus(&self.focus_approval)
        .on_action(cx.listener(|this, _: &ApproveOnce, w, cx| this.decide(ApprovalDecision::Once, w, cx)))
        .on_action(cx.listener(|this, _: &ApproveAlways, w, cx| this.decide(ApprovalDecision::Always, w, cx)))
        .on_action(cx.listener(|this, _: &DenyAction, w, cx| this.decide(ApprovalDecision::Deny, w, cx)));
}
```

Focus itself moves through a `Window`, which an async task does not hold, so
park the request on your state and apply it in `render`:

```rust
if std::mem::take(&mut self.focus_pending_approval) {
    window.focus(&self.focus_approval, cx);
}
```

### The focus ring

The focus ring follows keyboard navigation. `aui::shell::app_shell` installs
`aui::keys::track_pointer` so a mouse press clears the keyboard navigation
flag. A custom shell can install the helper at its root.

Handle `FocusNext` and `FocusPrev` where you own the tab order, and call
`aui::keys::set_keyboard_nav` when moving focus with the keyboard:

```rust
.on_action(|_: &FocusNext, window, cx| {
    aui::keys::set_keyboard_nav(true, cx);
    window.focus_next(cx);
})
```

## Where to go next

- The [component spec](02-component-spec.md) and [parity notes](03-parity-process.md)
  record the original port.
- The [design rules](04-design-rules.md) describe the design conventions.
- `cargo run -p aui-gallery` opens the component storybook.
