# agentic-ui (`aui`)

[![CI](https://github.com/latekaapi/agentic-ui/actions/workflows/ci.yml/badge.svg)](https://github.com/latekaapi/agentic-ui/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

`aui` is a [gpui](https://www.gpui.rs) (`gpui-pre` + `gpui-kit`) component
library for macOS agent chat apps. It provides a shell, sidebar, streaming
transcript, composer and workbench panes for terminals, browsers, diffs and
files. Components share the library's design tokens and motion primitives.

![The aui-gallery storybook, showing the App shell card](docs/images/gallery.png)

## Status

`aui` is pre-1.0 and is distributed through Git tags. The Cargo package
version and repository tags are separate. Use the API and dependency versions
from the checkout or tag you build against. This guide follows the current
checkout.

## Requirements

- macOS 14 (Sonoma) or later is the reference consumer's deployment target.
- Use Rust stable. The workspace declares `rust-version = "1.85"`.
- Install the Xcode command line tools with `xcode-select --install`.

## Adding it to a project

Add a path dependency on the checked-out `aui` crate and match the gpui
versions in the root [`Cargo.toml`](Cargo.toml). This example assumes the
application and the library checkout are sibling directories.

```toml
[dependencies]
aui = { path = "../agentic-ui/crates/aui" }
gpui = { package = "gpui-pre", version = "=0.3.12" }
gpui-kit = "=0.9.1"
```

`aui` re-exports `aui-icons`, `aui-motion`, `aui-protocol` and `aui-tokens`.
Add the browser and terminal backends separately if your app uses them.

## Crates

| Crate | What it provides |
| --- | --- |
| `aui` | Shell, navigation, transcript, composer, workbench, data, feedback and overlay components. |
| `aui-tokens` | Light and dark themes, the text role ladder, palette, space, radius and motion tokens. |
| `aui-motion` | Animation primitives including `spring`, `presence`, `collapse`, `stagger_delay`, `shimmer_text`, `icon_morph` and `stream_reveal`. |
| `aui-icons` | Interface icons, provider marks, file-type glyphs and status glyphs. |
| `aui-protocol` | Session data and streaming updates through `Session`, `Turn`, `Block` and `Delta`. |
| `aui-webview` | Browser pane UI, the `WebBackend` interface, a scripted backend and an optional WKWebView backend. |
| `aui-cef` | A Chromium Embedded Framework implementation of `WebBackend` for macOS. Its build is outside the default Cargo workspace. |
| `aui-terminal` | A terminal backend interface, optional login-shell PTY and an optional terminal grid. |
| `aui-gallery` | A component storybook with theme switching and screenshot capture. |

## Getting started

[`docs/08-getting-started.md`](docs/08-getting-started.md) walks through adding
the library to a project and covers initialization, streaming data, theming,
motion and keyboard actions. Run the [minimal example](crates/aui/examples/minimal.rs)
from the library checkout:

```sh
cargo run -p aui --example minimal
```

Build the API reference with `cargo doc --workspace --no-deps --open`.

[`CHANGELOG.md`](CHANGELOG.md) summarizes changes since the latest tagged release.

## Reference consumer

[Baaz](https://github.com/latekaapi/baaz) is a macOS workspace for coding
agents including Claude Code, Codex and Muse Code. It uses `aui` for its shell,
transcript and workbench. The bundled app enables `aui-cef` and can use
WKWebView when CEF is unavailable.

## Build and run

```sh
# browse component examples
cargo run -p aui-gallery

# render one gallery entry at its card size, for the parity loop
cargo run -p aui-gallery -- --screenshot <entry> <out.png>

# other gallery flags
cargo run -p aui-gallery -- --list                          # entry ids and sizes
cargo run -p aui-gallery -- --theme light --entry <id>      # open in a theme / on an entry
cargo run -p aui-gallery -- --screenshot-window <out.png>   # whole window, chrome included
cargo run -p aui-gallery -- --screenshot <entry> <out.png> --screenshot-delay 900   # sample motion later

# compare gallery renders in both themes with design/baseline/
python3 scripts/gallery-baseline.py            # --update regenerates, in its own commit

# regenerate the gpui-kit theme JSON (crates/aui-tokens/themes/agentic-ui.json)
cargo run -p aui-tokens --example dump-theme

# tests across the workspace
cargo test --workspace

# API docs for every crate
cargo doc --workspace --no-deps --open
```

## Features

The features below are opt-in when building the individual crates.

| Crate | Feature | What it turns on |
| --- | --- | --- |
| `aui` | `tree-sitter` | Uses gpui-kit's tree-sitter highlighter for featured languages (five grammar crates and their C sources). |
| `aui-webview` | `wry` | A `wry` WKWebView child view parented to the gpui window. |
| `aui-terminal` | `pty` | A pseudo-terminal running the login shell. This feature also enables `tui`. |
| `aui-terminal` | `tui` | The alacritty grid model behind the agent's TUI pane. |

```sh
# the optional backends CI builds together
cargo build --workspace --features aui-webview/wry,aui-terminal/pty,aui-terminal/tui
```

## Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on `macos-latest`:
the default build, the backend-feature build above, and `cargo test --workspace`.
It runs Clippy and rustdoc with default and all workspace features and treats
warnings as errors.

## Design is the source of truth

- `design/` holds the design system: `design/src/cards/**` are the authored
  cards, `design/dist/` the built HTML, `design/tokens/` the token JSON, and
  `design/baseline/` the checked-in gallery renders that `scripts/gallery-baseline.py` compares.
- The [component spec](docs/02-component-spec.md) and [parity notes](docs/03-parity-process.md)
  record the original port. The [design rules](docs/04-design-rules.md)
  describe the design conventions.

When the design and the code disagree, the design wins; change the spec first,
then the Rust, then regenerate the baselines it changes.

## The parity loop

For each component: read its section of the spec, build it in `aui`, add a
gallery entry covering its relevant states, render it with
`cargo run -p aui-gallery -- --screenshot <entry> <out.png>`, look at it in both
themes, then run `scripts/gallery-baseline.py` to compare with the checked-in
renders in `design/baseline/`. When a design change needs updated baselines,
use `--update` and commit the new renders separately.

## License

MIT — see [`LICENSE`](LICENSE). The bundled Inter and Geist Mono fonts
(`crates/aui-tokens/fonts/*.ttf`) ship under the SIL Open Font License 1.1
(`crates/aui-tokens/fonts/Inter-OFL.txt` and `crates/aui-tokens/fonts/OFL.txt`).
The icon set adapts glyphs from
Lucide (ISC). See [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) for the
full third-party attributions.
