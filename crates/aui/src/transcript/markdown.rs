//! Markdown: the block renderer assistant and user turns use — paragraphs,
//! headings, bullet and ordered lists, fenced code blocks, tables, quotes,
//! rules and image placeholders — parsed with pulldown-cmark (no HTML
//! features) and rendered with the same tokens as [`prose`](super::prose).
//!
//! Inline code and fenced blocks highlight through the transcript's own
//! [`syntax_runs`](super::syntax_runs_in), so fences need no extra backend.
//! Raw HTML has no card in the design and no native element to land on, so
//! HTML blocks and inline tags are dropped while their surrounding text is
//! kept. An unclosed fence is an in-progress code block, not raw text: the
//! parser closes it at the end of input, which is exactly what a streaming
//! turn holds mid-chunk.
//!
//! Links: `[label](destination)` and `<autolink>` destinations starting with
//! `http://` or `https://` become [`LinkTarget::Url`]; every other explicit
//! destination becomes [`LinkTarget::Path`]. Bare `http(s)://` URLs and bare
//! workspace paths (`a/b.rs`, with an optional `:line` or `:line:col`
//! suffix) inside plain text are linkified too. A code span is a link only
//! when the whole span is one: a URL, an absolute / home / dot-relative path
//! (`/Users/x/site/index.html`, `~/notes`, `./src/`), or a workspace path as
//! above — it keeps its code face and gains the link underline
//! ([`Span::CodeLink`]). Code that merely contains a path (`open a/b.html`)
//! stays code: that is a command to copy, not a place to go. (Owner
//! 2026-10-21: "the files or links should be clickable in the transcript" —
//! answers write paths in backticks, so the old "code is never linkified"
//! rule left nearly every path dead.)
//! Clicks leave the component as [`Markdown::on_link`] intents — data in,
//! intents out — so the app (which owns the workspace root and the browser)
//! resolves them; the hover pointer comes free from
//! `InteractiveText::on_click`, which paints `PointingHand` over its ranges.
//!
//! Memoisation: [`parsed_markdown`] parses once per distinct source and
//! shares the blocks across frames through an [`Arc`]. The key is the source
//! alone — blocks do not depend on the style, because runs are built at
//! render time, so one parse serves every style and both themes — and hits
//! are verified against the stored source, so a hash collision cannot hand
//! back another turn's blocks. The bound is [`PARSED_CACHE_CAP`] entries,
//! evicted one at a time by least-recent use: a streaming turn churns a new
//! source per chunk, and per-entry eviction is what keeps that churn from
//! throwing out the settled turns above it, which are re-read every frame and
//! so are always the most recently used. See [`super::memo`].

use std::ops::Range;
use aui_tokens::TextRole;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use aui_icons::{icon, IconName};
use aui_tokens::{scale, ActiveAui, AuiStyled};
use gpui::{
    div, font, prelude::*, px, App, ElementId, FontStyle, FontWeight, Hsla, IntoElement,
    SharedString, StrikethroughStyle, TextRun, UnderlineStyle, Window,
};
use gpui_kit::base::{h_flex, v_flex, ElementExt as _};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use super::code::{CodeBlockAction, code_block};
use super::memo::Memo;
use super::selectable::{
    clamp_range, selectable_text, MessageSelection, SelectableText, SelectionEndpoint, SelectionHandler,
    SelectionKey, SpanEvent, SpanHandler, TextSelection,
};
use super::ProseStyle;
use crate::interact::paint::{PaintStates, StatePaint};
use crate::util::push_usize;

/// How many parsed sources the memo holds before evicting the least recently
/// used one. Streaming turns churn one source per chunk, so the bound is what
/// keeps the cache from growing with the transcript; 128 is comfortably more
/// than the turns one virtualised viewport can show at once, so every visible
/// turn stays resident while a streaming turn churns through the rest.
const PARSED_CACHE_CAP: usize = 128;
/// Maximum nesting of block quotes (and other recursive block parsing).
/// Markdown from a model never nests this deep; the cap turns adversarial
/// input into flat text instead of a stack overflow.
const MAX_NESTING: u8 = 32;
/// List indent: the marker column — 24, the owner's one
/// answer rhythm (line 23 / paragraph 12 / indent 24, 2026-10-14).
const LIST_INDENT: f32 = 24.0;
/// Gap after a list block: prose gives lists a 6 px trailing margin where
/// paragraphs get the full paragraph gap, and the markdown renderer keeps
/// both so turns that only ever held prose do not move a pixel.
/// Quote rail inset from the rail.
const LIST_AFTER_GAP: f32 = 6.0;
const QUOTE_INDENT: f32 = 14.0;
/// Table cell padding (10 / 14, header and body alike).
const CELL_PAD_X: f32 = 14.0;
/// Table cell vertical padding.
const CELL_PAD_Y: f32 = 10.0;
/// Narrowest a table column of sentences gets before the table's own
/// horizontal scroll takes over instead of squeezing the text further. A
/// column whose longest cell is shorter still is only as wide as that cell,
/// and none is narrower than its longest word ([`column_floors`]).
const TABLE_MIN_COL: f32 = 140.0;
/// The fade at a side a table goes on past.
const TABLE_FADE: f32 = 24.0;
/// The longest word a column makes room for: past it (an address, a hash) the
/// word breaks.
const TABLE_MAX_WORD: f32 = 240.0;
/// What a column asks for at most: past it a cell wraps, so one long column
/// never starves the others.
const TABLE_MAX_COL: f32 = 420.0;
/// A character's share of the text size, on the wide side: a short cell
/// must fit its column without wrapping.
const TABLE_CHAR_W: f32 = 0.62;
/// Image placeholder geometry: 16 px glyph in a bordered tile.
const IMAGE_GLYPH: f32 = 16.0;
/// Link underline thickness.
const LINK_UNDERLINE: f32 = 1.0;
/// The underline's alpha over the link ink: the faint step.
const LINK_UNDERLINE_ALPHA: f32 = 0.42;
/// Headings at the 15 / 24 reading scale: h2 28 above
/// and 10 below, h3 22 above and 8 below. A heading that opens the answer
/// has nothing above it.
const H2_ABOVE: f32 = 28.0;
const H2_BELOW: f32 = 10.0;
const H3_ABOVE: f32 = 22.0;
const H3_BELOW: f32 = 8.0;
/// A rule keeps 22 above and below.
const RULE_GAP: f32 = 22.0;
/// List items sit 4 apart.
const LIST_ITEM_GAP: f32 = 4.0;
/// The quote: a 2 px rule at white 12 %, padded 2 / 0 / 2 / 14.
const QUOTE_RULE: f32 = 2.0;
const QUOTE_RULE_ALPHA: f32 = 0.12;
const QUOTE_PAD_Y: f32 = 2.0;
/// An image: edge to edge in a Raised block, at most 480 tall, its caption
/// inside at 8 / 12.
const IMAGE_MAX_H: f32 = 480.0;
const IMAGE_CAPTION_PAD_Y: f32 = 8.0;
const IMAGE_CAPTION_PAD_X: f32 = 12.0;
/// Heading roles in the reading scale: h1 22 / 30, h2 19 /
/// 28, h3 17 / 26, all 600; h4–h6 stay at the body's `t-read` and read as
/// headings through weight alone.
const HEADING_ROLES: [TextRole; 6] = [TextRole::H1, TextRole::H2, TextRole::H3, TextRole::Read, TextRole::Read, TextRole::Read];
/// Extensions that make a `slash/path` token a workspace-path link.
const PATH_EXTENSIONS: &[&str] = &[
    "rs", "md", "toml", "json", "jsonl", "txt", "py", "ts", "tsx", "js", "css", "html", "htm", "yaml",
    "yml", "sh", "svg", "png", "jpg", "jpeg", "gif", "webp", "pdf", "csv", "xml", "log",
];

/// Where a link points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An `http(s)` URL: `[t](http…)` (explicit) or a bare `https?://` token.
    Url(String),
    /// A workspace path: `[t](relative/path)`, a bare `a/b.rs`, or a bare
    /// `a/b.rs:line` token. The app resolves it against the session workspace.
    Path(String),
}

/// One inline segment.
#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    /// Plain text.
    Text(String),
    /// An inline code span (mono face on the code ground).
    Code(String),
    /// Strong emphasis (semibold).
    Bold(String),
    /// Emphasis (italic).
    Italic(String),
    /// `~struck~` (strikethrough in the body face).
    Strikethrough(String),
    /// An inline code span that is wholly a URL or a path: drawn as code,
    /// underlined and clickable like a link (see the module docs).
    CodeLink {
        /// The code, drawn in the mono face on the code ground.
        code: String,
        /// Where a click goes.
        target: LinkTarget,
    },
    /// A clickable run: explicit `[label](dest)` / `<autolink>`, or a
    /// linkified bare URL / workspace path. The label is flattened text —
    /// emphasis inside a label does not get its own run, because gpui runs
    /// cannot nest and the link style already marks the range.
    Link {
        /// What is drawn (and underlined).
        label: String,
        /// Where a click goes.
        target: LinkTarget,
    },
}

/// Column alignment of a table, from the delimiter row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlign {
    /// No alignment marker (`---`).
    None,
    /// `:--`.
    Left,
    /// `:-:`.
    Center,
    /// `--:`.
    Right,
}

/// What a list item is marked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMarker {
    /// A bullet: `•` at the top level, `◦` below it.
    Bullet,
    /// An ordered item's number.
    Number(u64),
}

/// One list item: its words, how deep it sits (0 = the list's own items,
/// 1 = a sub-list under one of them …) and its marker. A sub-list of the
/// other kind keeps its own markers (`1.` under `-` and the reverse).
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    /// 0 for the list's own items; one more per sub-list.
    pub(crate) depth: u8,
    /// Bullet or number.
    pub(crate) marker: ListMarker,
    /// The item's inline text.
    pub(crate) spans: Vec<Span>,
}

impl ListItem {
    /// The marker as drawn: `•` / `◦` or `N.`.
    pub(crate) fn marker_text(&self) -> String {
        match self.marker {
            ListMarker::Bullet if self.depth == 0 => "•".to_string(),
            ListMarker::Bullet => "◦".to_string(),
            ListMarker::Number(n) => format!("{n}."),
        }
    }

    /// The marker a copy writes before the item's text: two spaces per
    /// level, then `- ` or `N. `.
    fn copy_marker(&self) -> String {
        let indent = "  ".repeat(self.depth as usize);
        match self.marker {
            ListMarker::Bullet => format!("{indent}- "),
            ListMarker::Number(n) => format!("{indent}{n}. "),
        }
    }
}

/// How deep a sub-list draws before it stops indenting further: past this a
/// deeper item sits at the deepest indent (its marker still says it is an
/// item), so an adversarial ladder cannot push text off the column.
const LIST_MAX_INDENT_DEPTH: u8 = 6;

/// One block of a parsed transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A paragraph of inline spans.
    Paragraph(Vec<Span>),
    /// `#`–`######`: `level` is 1–6.
    Heading {
        /// 1–6.
        level: u8,
        /// The heading text.
        spans: Vec<Span>,
    },
    /// A `-`/`*` list, its nested lists flattened into the same item vector
    /// in document order, each item carrying its depth and its own marker
    /// (a sub-list draws nested, never run into its parent's
    /// line). Other blocks nested inside an item (a second paragraph, a
    /// fence) are flattened to space-joined text: list items keep their
    /// words, and full sub-block rendering would need recursive rows the
    /// transcript never fills from model output.
    BulletList(Vec<ListItem>),
    /// A `1.` list starting at `start`; nested lists as in
    /// [`Block::BulletList`].
    OrderedList {
        /// The first item's number.
        start: u64,
        /// The items, nested ones included, in document order.
        items: Vec<ListItem>,
    },
    /// A fenced or indented code block. Renders through [`code_block`], so it
    /// highlights exactly like every other code block in the transcript.
    CodeBlock {
        /// The fence info string's first word, if any.
        lang: Option<String>,
        /// The code without the trailing newline the parser includes.
        text: String,
    },
    /// A pipe table.
    Table {
        /// One span vector per header cell.
        header: Vec<Vec<Span>>,
        /// Rows of cells; each row is padded/truncated to the header width.
        rows: Vec<Vec<Vec<Span>>>,
        /// One alignment per column, from the delimiter row.
        align: Vec<TableAlign>,
    },
    /// `>` lines; nested blocks render recursively, dimmed one ink step.
    Quote(Vec<Block>),
    /// `---` / `***` / `___`: a hairline rule.
    Rule,
    /// `![alt](url)`: a placeholder tile, never a fetch — the native view
    /// has no image loader, and a transcript must not hit the network to
    /// paint.
    Image {
        /// The alt text, or empty when the markup carries none.
        alt: String,
        /// The destination, shown as a tag so it stays scrutable.
        url: String,
    },
}

/// A link's byte range inside its paragraph's shaped text, with its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkRange {
    /// Byte range of the label inside the paragraph text.
    pub(crate) range: Range<usize>,
    /// Where a click on the range goes.
    pub(crate) target: LinkTarget,
}

/// What `Markdown::on_link` receives.
pub type LinkHandler = std::rc::Rc<dyn Fn(LinkTarget, &mut Window, &mut App)>;

/// Inline fragments: styled spans, plus images, which cannot ride inside a
/// text run and become their own blocks at the paragraph level.
enum Frag {
    Span(Span),
    Image { alt: String, url: String },
}

/// Pushes a fragment, merging adjacent plain-text spans so runs stay short.
fn push_frag(out: &mut Vec<Frag>, frag: Frag) {
    if let Frag::Span(Span::Text(next)) = &frag {
        if let Some(Frag::Span(Span::Text(prev))) = out.last_mut() {
            prev.push_str(next);
            return;
        }
    }
    out.push(frag);
}

/// Classifies an explicit `[label](dest)` / `<autolink>` destination.
fn classify_dest(link_type: LinkType, dest_url: &str) -> LinkTarget {
    // Email autolinks arrive with a `mailto:` destination, which only a
    // browser can resolve, so they ride the Url arm like every other
    // non-workspace destination.
    if link_type == LinkType::Email {
        return LinkTarget::Url(dest_url.to_string());
    }
    if dest_url.starts_with("http://") || dest_url.starts_with("https://") {
        LinkTarget::Url(dest_url.to_string())
    } else {
        LinkTarget::Path(dest_url.to_string())
    }
}

/// Strips one `:line` / `:line:col` suffix for extension detection; the
/// target keeps the full token including the suffix.
fn strip_line_suffix(core: &str) -> &str {
    let mut rest = core;
    for _ in 0..2 {
        let Some(ix) = rest.rfind(':') else {
            break;
        };
        if rest[ix + 1..].is_empty() || !rest[ix + 1..].bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        rest = &rest[..ix];
    }
    rest
}

/// Whether a bare word token (affixes already stripped) is a workspace path.
fn is_path_token(core: &str) -> bool {
    if !core.contains('/') {
        return false;
    }
    let base = strip_line_suffix(core);
    let after_slash = base.rsplit('/').next().unwrap_or("");
    let Some(dot) = after_slash.rfind('.') else {
        return false;
    };
    if dot == 0 || dot + 1 == after_slash.len() {
        return false;
    }
    PATH_EXTENSIONS.contains(&after_slash[dot + 1..].to_lowercase().as_str())
}

/// Where a whole code span points, when it is one URL or one path (see the
/// module docs): `http(s)://` and `file://` URLs; absolute (`/a/b`), home
/// (`~/a`) and dot-relative (`./a`, `../a`) paths, folders included; and
/// workspace paths [`is_path_token`] accepts. A single-segment `/word` is a
/// slash command, never a path.
fn code_link_target(code: &str) -> Option<LinkTarget> {
    if code.is_empty() || code.chars().any(char::is_whitespace) {
        return None;
    }
    if code.starts_with("http://") || code.starts_with("https://") {
        return (code.len() > "https://".len()).then(|| LinkTarget::Url(code.to_string()));
    }
    if code.starts_with("file://") {
        return Some(LinkTarget::Path(code.to_string()));
    }
    let rooted = if let Some(rest) = code.strip_prefix('/') {
        rest.trim_end_matches('/').contains('/') || (code.ends_with('/') && rest.len() > 1)
    } else if let Some(rest) = code.strip_prefix("~/").or_else(|| code.strip_prefix("./")).or_else(|| code.strip_prefix("../")) {
        !rest.is_empty()
    } else {
        false
    };
    (rooted || is_path_token(code)).then(|| LinkTarget::Path(code.to_string()))
}

/// Whether a code span without an explicit link target
/// names a file the host may own: a bare `name.ext` with a known extension,
/// or a path with spaces in it (`docs/My Notes.md`). The library never
/// decides that such a file exists — a host's [`CodeLinkProbe`] does, and
/// only then is it drawn as a link (A-003: no dead links).
pub fn code_file_candidate(code: &str) -> bool {
    let code = code.trim();
    if code.is_empty() || code.len() > 240 || code.contains('\n') || code.starts_with('-') || code.contains("://") {
        return false;
    }
    if code_link_target(code).is_some() {
        return false;
    }
    let base = strip_line_suffix(code);
    let name = base.rsplit('/').next().unwrap_or("");
    let Some(dot) = name.rfind('.') else { return false };
    if dot == 0 || dot + 1 == name.len() {
        return false;
    }
    // A bare name is one word; spaces only inside a path.
    if !base.contains('/') && name.chars().any(char::is_whitespace) {
        return false;
    }
    PATH_EXTENSIONS.contains(&name[dot + 1..].to_lowercase().as_str())
}

/// The host's answer for a [`code_file_candidate`]: the path a click opens
/// (it resolves it like any link path), or `None` to leave it plain code.
pub type CodeLinkProbe = Rc<dyn Fn(&str) -> Option<String>>;

/// `blocks` with every candidate code span the probe resolves drawn as a
/// [`Span::CodeLink`]; the text is unchanged, so selection and copy offsets
/// stay as they were. `None` when nothing changed (the parsed blocks are
/// shared, so this copies only when it must).
fn probe_code_links(blocks: &[Block], probe: &CodeLinkProbe) -> Option<Vec<Block>> {
    fn spans(spans: &[Span], probe: &CodeLinkProbe, changed: &mut bool) -> Vec<Span> {
        spans
            .iter()
            .map(|span| match span {
                Span::Code(code) if code_file_candidate(code) => match probe(code) {
                    Some(path) => {
                        *changed = true;
                        Span::CodeLink { code: code.clone(), target: LinkTarget::Path(path) }
                    }
                    None => span.clone(),
                },
                other => other.clone(),
            })
            .collect()
    }
    fn block(this: &Block, probe: &CodeLinkProbe, changed: &mut bool) -> Block {
        match this {
            Block::Paragraph(s) => Block::Paragraph(spans(s, probe, changed)),
            Block::Heading { level, spans: s } => Block::Heading { level: *level, spans: spans(s, probe, changed) },
            Block::BulletList(items) => Block::BulletList(items.iter().map(|item| ListItem { spans: spans(&item.spans, probe, changed), ..item.clone() }).collect()),
            Block::OrderedList { start, items } => Block::OrderedList {
                start: *start,
                items: items.iter().map(|item| ListItem { spans: spans(&item.spans, probe, changed), ..item.clone() }).collect(),
            },
            Block::Table { header, rows, align } => Block::Table {
                header: header.iter().map(|cell| spans(cell, probe, changed)).collect(),
                rows: rows.iter().map(|row| row.iter().map(|cell| spans(cell, probe, changed)).collect()).collect(),
                align: align.clone(),
            },
            Block::Quote(inner) => Block::Quote(inner.iter().map(|b| block(b, probe, changed)).collect()),
            other => other.clone(),
        }
    }
    let mut changed = false;
    let out: Vec<Block> = blocks.iter().map(|b| block(b, probe, &mut changed)).collect();
    changed.then_some(out)
}

/// An inline code span: a [`Span::CodeLink`] when the whole span is a URL
/// or a path, else plain [`Span::Code`].
fn code_span(code: &str) -> Span {
    match code_link_target(code) {
        Some(target) => Span::CodeLink { code: code.to_string(), target },
        None => Span::Code(code.to_string()),
    }
}

/// Splits plain text into text spans and bare-URL / bare-path links.
/// Whitespace runs pass through untouched so offsets stay honest.
fn linkify_text(text: &str) -> Vec<Frag> {
    let mut out = Vec::new();
    let mut word_start: Option<usize> = None;
    let flush = |out: &mut Vec<Frag>, word: &str| {
        if word.is_empty() {
            return;
        }
        // Leading affixes (`(`, `"`, …) stay plain text.
        let lead = word.len() - word.trim_start_matches("([{<'\"").len();
        // Trailing sentence punctuation stays plain; a `)` only counts as
        // punctuation when nothing opened one inside the token, so
        // `https://en.wikipedia.org/wiki/X_(disambiguation)` survives.
        let mut trail = word.len();
        while trail > lead {
            let c = word[..trail].chars().next_back().unwrap_or(' ');
            let is_paren = c == ')';
            if ".,;:!?'\"`]}>".contains(c) || (is_paren && !word[lead..trail].contains('(')) {
                trail -= c.len_utf8();
            } else {
                break;
            }
        }
        if lead > 0 {
            push_frag(out, Frag::Span(Span::Text(word[..lead].to_string())));
        }
        let core = &word[lead..trail];
        let target = if core.starts_with("http://") || core.starts_with("https://") {
            Some(LinkTarget::Url(core.to_string()))
        } else if is_path_token(core) {
            Some(LinkTarget::Path(core.to_string()))
        } else {
            None
        };
        match target {
            Some(target) => out.push(Frag::Span(Span::Link {
                label: core.to_string(),
                target,
            })),
            None => {
                if !core.is_empty() {
                    push_frag(out, Frag::Span(Span::Text(core.to_string())));
                }
            }
        }
        if trail < word.len() {
            push_frag(out, Frag::Span(Span::Text(word[trail..].to_string())));
        }
    };
    for (ix, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(start) = word_start.take() {
                let word = &text[start..ix];
                flush(&mut out, word);
            }
            push_frag(&mut out, Frag::Span(Span::Text(c.to_string())));
        } else if word_start.is_none() {
            word_start = Some(ix);
        }
    }
    if let Some(start) = word_start {
        flush(&mut out, &text[start..]);
    }
    out
}

/// Flattens fragments to plain text, for link labels and image alts.
fn frag_text(frags: &[Frag]) -> String {
    let mut s = String::new();
    for frag in frags {
        match frag {
            Frag::Span(Span::Text(t))
            | Frag::Span(Span::Code(t))
            | Frag::Span(Span::Bold(t))
            | Frag::Span(Span::Italic(t))
            | Frag::Span(Span::Strikethrough(t)) => s.push_str(t),
            Frag::Span(Span::Link { label, .. }) | Frag::Span(Span::CodeLink { code: label, .. }) => s.push_str(label),
            Frag::Image { alt, .. } => s.push_str(alt),
        }
    }
    s
}

/// Drops fragments' images into alt text, for cells and headings, which have
/// no block structure to host a tile.
fn frag_spans(frags: Vec<Frag>) -> Vec<Span> {
    frags
        .into_iter()
        .filter_map(|frag| match frag {
            Frag::Span(span) => Some(span),
            Frag::Image { alt, .. } if alt.is_empty() => None,
            Frag::Image { alt, .. } => Some(Span::Text(alt)),
        })
        .collect()
}

/// Applies one emphasis level to already-parsed fragments. Code and links
/// keep their own style — a path inside `*…*` still copies as code and still
/// clicks as a link — and `**bold**` wins over `*italic*`, because `Span`
/// carries one style per run and weight reads louder than slant in the
/// transcript.
fn apply_emphasis(frags: Vec<Frag>, strong: bool) -> Vec<Frag> {
    frags
        .into_iter()
        .map(|frag| match frag {
            Frag::Span(Span::Text(t)) if strong => Frag::Span(Span::Bold(t)),
            Frag::Span(Span::Text(t)) => Frag::Span(Span::Italic(t)),
            other => other,
        })
        .collect()
}

/// Applies `~…~` to already-parsed fragments, with the same code/link
/// precedence as [`apply_emphasis`].
fn apply_strikethrough(frags: Vec<Frag>) -> Vec<Frag> {
    frags
        .into_iter()
        .map(|frag| match frag {
            Frag::Span(Span::Text(t)) => Frag::Span(Span::Strikethrough(t)),
            other => other,
        })
        .collect()
}

/// Parser options: CommonMark plus tables and strikethrough. Everything else
/// (footnotes, task lists, math, superscript, heading attributes, definition
/// lists, metadata blocks) stays off, so that markup arrives as literal text
/// instead of structure the transcript cannot render.
pub(super) fn parser_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH
}

/// Consumes events through the matching `end`, dropping them. Used for HTML
/// blocks and other structure the transcript has no card for.
fn skip_until(events: &[Event], pos: &mut usize, end: &TagEnd) {
    while let Some(event) = events.get(*pos) {
        *pos += 1;
        if let Event::End(found) = event {
            if found == end {
                return;
            }
        }
    }
}

/// Gathers text through the matching `end`, flattening any nested structure
/// to space-joined words. Used past [`MAX_NESTING`] and for blocks nested
/// inside list items, where keeping the words beats keeping the tree.
fn flatten_until(events: &[Event], pos: &mut usize, end: &TagEnd) -> String {
    let mut s = String::new();
    let push = |s: &mut String, word: &str| {
        if !s.is_empty() && !word.is_empty() {
            s.push(' ');
        }
        s.push_str(word);
    };
    while let Some(event) = events.get(*pos) {
        match event {
            Event::Text(t) | Event::Code(t) => {
                *pos += 1;
                for word in t.split_whitespace() {
                    push(&mut s, word);
                }
            }
            Event::End(found) => {
                *pos += 1;
                if found == end {
                    return s;
                }
            }
            Event::Start(_) => {
                *pos += 1;
            }
            _ => {
                *pos += 1;
            }
        }
    }
    s
}

/// `[label](/a path/with spaces.ts)`, which CommonMark reads as plain text:
/// the engine hands back its pieces, `[` at `at`. Agents write it whenever
/// the folder has a space in its name (a Baaz worktree lives under
/// "Application Support"), and a person read the whole address. The label,
/// the path, the text after the `)` and the event after the link; `None`
/// when it is anything but a rooted path on one line.
fn spaced_path_link(events: &[Event], at: usize) -> Option<(String, String, String, usize)> {
    let mut label = String::new();
    let mut ix = at + 1;
    let mut tail = loop {
        match events.get(ix)? {
            Event::Text(text) if text.starts_with(']') => break text[1..].to_string(),
            Event::Text(text) | Event::Code(text) => label.push_str(text),
            _ => return None,
        }
        ix += 1;
    };
    ix += 1;
    let opens = |tail: &str| ["(/", "(~/", "(file:///"].iter().any(|start| tail.starts_with(start) || start.starts_with(tail));
    loop {
        if !opens(&tail) {
            return None;
        }
        // The `)` that closes it: a path may hold a pair of its own.
        let mut depth = 0usize;
        for (i, c) in tail.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                let dest = tail[1..i].trim();
                let linked = !label.trim().is_empty() && dest.contains(' ');
                return linked.then(|| (label, dest.to_string(), tail[i + 1..].to_string(), ix));
            }
        }
        match events.get(ix)? {
            Event::Text(text) => tail.push_str(text),
            _ => return None,
        }
        ix += 1;
    }
}

/// Collects inline fragments through the matching `end`, consuming it.
/// `nested` counts enclosing block parsers so adversarial input flattens
/// instead of recursing without bound.
fn inline_until(events: &[Event], pos: &mut usize, end: &TagEnd, nested: u8) -> Vec<Frag> {
    let mut out = Vec::new();
    while let Some(event) = events.get(*pos) {
        match event {
            Event::Start(Tag::Emphasis) => {
                *pos += 1;
                let inner = inline_until(events, pos, &TagEnd::Emphasis, nested);
                out.extend(apply_emphasis(inner, false));
            }
            Event::Start(Tag::Strong) => {
                *pos += 1;
                let inner = inline_until(events, pos, &TagEnd::Strong, nested);
                out.extend(apply_emphasis(inner, true));
            }
            Event::Start(Tag::Strikethrough) => {
                *pos += 1;
                let inner = inline_until(events, pos, &TagEnd::Strikethrough, nested);
                out.extend(apply_strikethrough(inner));
            }
            // Superscript/subscript need their options, which stay off, so
            // these arms are defensive: the content is kept, the style lost.
            Event::Start(Tag::Superscript) => {
                *pos += 1;
                out.extend(inline_until(events, pos, &TagEnd::Superscript, nested));
            }
            Event::Start(Tag::Subscript) => {
                *pos += 1;
                out.extend(inline_until(events, pos, &TagEnd::Subscript, nested));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                let target = classify_dest(*link_type, dest_url);
                *pos += 1;
                let inner = inline_until(events, pos, &TagEnd::Link, nested);
                let label = frag_text(&inner);
                if label.is_empty() {
                    push_frag(&mut out, Frag::Span(Span::Text(dest_url.to_string())));
                } else {
                    out.push(Frag::Span(Span::Link { label, target }));
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                *pos += 1;
                let inner = inline_until(events, pos, &TagEnd::Image, nested);
                out.push(Frag::Image {
                    alt: frag_text(&inner),
                    url: dest_url.to_string(),
                });
            }
            Event::Text(text) if text.ends_with('[') && !text.ends_with("![") && nested <= MAX_NESTING => {
                let Some((label, dest, rest, next)) = spaced_path_link(events, *pos) else {
                    *pos += 1;
                    out.extend(linkify_text(text));
                    continue;
                };
                *pos = next;
                out.extend(linkify_text(&text[..text.len() - 1]));
                out.push(Frag::Span(Span::Link { label, target: LinkTarget::Path(dest) }));
                out.extend(linkify_text(&rest));
            }
            Event::Text(text) => {
                *pos += 1;
                if nested > MAX_NESTING {
                    push_frag(&mut out, Frag::Span(Span::Text(text.to_string())));
                } else {
                    out.extend(linkify_text(text));
                }
            }
            Event::Code(code) => {
                *pos += 1;
                push_frag(&mut out, Frag::Span(code_span(code)));
            }
            // A single newline is a line break: chat text is not hard-wrapped prose, and a poem, an
            // address or a pasted table keeps its lines. A document opts back
            // into CommonMark's joining space ([`Markdown::commonmark_breaks`]).
            Event::SoftBreak => {
                *pos += 1;
                push_frag(&mut out, Frag::Span(Span::Text("\n".to_string())));
            }
            Event::HardBreak => {
                *pos += 1;
                push_frag(&mut out, Frag::Span(Span::Text("\n".to_string())));
            }
            // No HTML rendering in the transcript: the tag goes, the words
            // around it stay.
            Event::Html(_) | Event::InlineHtml(_) => {
                *pos += 1;
            }
            // Footnotes, math and task markers need their options, which stay
            // off; the reference arm below is defensive only.
            Event::FootnoteReference(label) => {
                let label = format!("[^{label}]");
                *pos += 1;
                push_frag(&mut out, Frag::Span(Span::Text(label)));
            }
            Event::InlineMath(math) | Event::DisplayMath(math) => {
                *pos += 1;
                push_frag(&mut out, Frag::Span(Span::Text(math.to_string())));
            }
            Event::TaskListMarker(_) | Event::Rule => {
                *pos += 1;
            }
            // A block nested inside inline content (a loose list's second
            // paragraph, a sub-list, a fence inside an item): flatten to
            // words rather than drop them.
            Event::Start(Tag::Paragraph) => {
                *pos += 1;
                if !out.is_empty() {
                    push_frag(&mut out, Frag::Span(Span::Text(" ".to_string())));
                }
                out.extend(inline_until(events, pos, &TagEnd::Paragraph, nested + 1));
            }
            // A sub-list inside a list item: hand back to `list_items`,
            // which draws it nested. Past the nesting cap it
            // flattens to words like any other block below.
            Event::Start(Tag::List(_)) if *end == TagEnd::Item && nested <= MAX_NESTING => {
                return out;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                *pos += 1;
                let text = flatten_until(events, pos, &TagEnd::CodeBlock);
                if !text.is_empty() {
                    push_frag(&mut out, Frag::Span(Span::Code(text)));
                }
            }
            Event::Start(_) => {
                *pos += 1;
            }
            Event::End(found) => {
                *pos += 1;
                if found == end {
                    return out;
                }
            }
        }
    }
    out
}

/// Collects one list's items into `items` (the list's `Start` already
/// consumed, its `End` consumed on return), recursing into sub-lists at
/// `depth + 1` so they follow their parent item in document order. Text an
/// item carries after its sub-list (a loose item's closing paragraph) joins
/// the parent item's words. An empty item with no sub-list is dropped, as
/// before nesting existed; numbering counts only the items kept.
fn list_items(
    events: &[Event],
    pos: &mut usize,
    first: Option<u64>,
    depth: u8,
    nested: u8,
    items: &mut Vec<ListItem>,
) {
    let mut number = first;
    while let Some(event) = events.get(*pos) {
        match event {
            Event::Start(Tag::Item) => {
                *pos += 1;
                let spans = frag_spans(inline_until(events, pos, &TagEnd::Item, nested));
                let marker = number.map_or(ListMarker::Bullet, ListMarker::Number);
                let parent = items.len();
                items.push(ListItem { depth, marker, spans });
                // `inline_until` stops in front of a sub-list (and consumes
                // the item's end otherwise): after the end, the next event
                // is a sibling or the list's end, never a list start.
                while let Some(Event::Start(Tag::List(sub))) = events.get(*pos) {
                    *pos += 1;
                    list_items(events, pos, *sub, depth.saturating_add(1), nested + 1, items);
                    let rest = frag_spans(inline_until(events, pos, &TagEnd::Item, nested));
                    if !rest.is_empty() {
                        let spans = &mut items[parent].spans;
                        if !spans.is_empty() {
                            spans.push(Span::Text(" ".to_string()));
                        }
                        spans.extend(rest);
                    }
                }
                if items[parent].spans.is_empty() && items.len() == parent + 1 {
                    items.pop();
                } else {
                    number = number.map(|n| n + 1);
                }
            }
            Event::End(TagEnd::List(_)) => {
                *pos += 1;
                return;
            }
            // A blank line inside a list can surface as a stray nested
            // event; skip it rather than end the list.
            _ => {
                *pos += 1;
            }
        }
    }
}

/// Splits a paragraph's fragments into blocks: text runs stay a paragraph,
/// each image becomes its own [`Block::Image`] in place.
fn paragraph_blocks(frags: Vec<Frag>) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut spans = Vec::new();
    let flush = |spans: &mut Vec<Span>, blocks: &mut Vec<Block>| {
        if spans.is_empty() {
            return;
        }
        let text: String = spans
            .iter()
            .map(|span| match span {
                Span::Text(t)
                | Span::Code(t)
                | Span::Bold(t)
                | Span::Italic(t)
                | Span::Strikethrough(t) => t.as_str(),
                Span::Link { label, .. } | Span::CodeLink { code: label, .. } => label.as_str(),
            })
            .collect();
        if !text.trim().is_empty() {
            blocks.push(Block::Paragraph(std::mem::take(spans)));
        } else {
            spans.clear();
        }
    };
    for frag in frags {
        match frag {
            Frag::Span(span) => spans.push(span),
            Frag::Image { alt, url } => {
                flush(&mut spans, &mut blocks);
                blocks.push(Block::Image { alt, url });
            }
        }
    }
    flush(&mut spans, &mut blocks);
    blocks
}

/// Parses one table row: each `TableCell` becomes a span vector.
fn parse_row(events: &[Event], pos: &mut usize, end: &TagEnd, nested: u8) -> Vec<Vec<Span>> {
    let mut row = Vec::new();
    while let Some(event) = events.get(*pos) {
        match event {
            Event::Start(Tag::TableCell) => {
                *pos += 1;
                let frags = inline_until(events, pos, &TagEnd::TableCell, nested);
                row.push(frag_spans(frags));
            }
            Event::End(found) => {
                *pos += 1;
                if found == end {
                    return row;
                }
            }
            _ => {
                *pos += 1;
            }
        }
    }
    row
}

/// Collects blocks through the matching `end` (or the end of input when
/// `end` is `None`), consuming the terminator.
pub(super) fn blocks_until(events: &[Event], pos: &mut usize, end: Option<&TagEnd>, nested: u8) -> Vec<Block> {
    let mut blocks = Vec::new();
    while let Some(event) = events.get(*pos) {
        match event {
            Event::Start(Tag::Paragraph) => {
                *pos += 1;
                let frags = inline_until(events, pos, &TagEnd::Paragraph, nested);
                blocks.extend(paragraph_blocks(frags));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let level = *level as u8;
                *pos += 1;
                let frags = inline_until(
                    events,
                    pos,
                    &TagEnd::Heading(level_as_heading(level)),
                    nested,
                );
                let spans = frag_spans(frags);
                if !spans.is_empty() {
                    blocks.push(Block::Heading { level, spans });
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                *pos += 1;
                if nested > MAX_NESTING {
                    let text = flatten_until(events, pos, &TagEnd::BlockQuote(None));
                    if !text.trim().is_empty() {
                        blocks.push(Block::Paragraph(vec![Span::Text(text)]));
                    }
                } else {
                    let inner =
                        blocks_until(events, pos, Some(&TagEnd::BlockQuote(None)), nested + 1);
                    if !inner.is_empty() {
                        blocks.push(Block::Quote(inner));
                    }
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Indented => None,
                    CodeBlockKind::Fenced(info) => {
                        let lang = info.split_whitespace().next().unwrap_or("");
                        if lang.is_empty() {
                            None
                        } else {
                            Some(lang.to_string())
                        }
                    }
                };
                *pos += 1;
                let mut text = String::new();
                while let Some(event) = events.get(*pos) {
                    match event {
                        Event::Text(t) | Event::Code(t) => {
                            *pos += 1;
                            text.push_str(t);
                        }
                        Event::End(found) => {
                            *pos += 1;
                            if *found == TagEnd::CodeBlock {
                                break;
                            }
                        }
                        _ => {
                            *pos += 1;
                        }
                    }
                }
                // The parser includes the fence's closing newline; the block
                // renderer numbers lines, so a trailing blank line would
                // number nothing.
                let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
                blocks.push(Block::CodeBlock { lang, text });
            }
            Event::Start(Tag::List(first)) => {
                let start = (*first).unwrap_or(1);
                let ordered = first.is_some();
                *pos += 1;
                let mut items = Vec::new();
                list_items(events, pos, *first, 0, nested, &mut items);
                if !items.is_empty() {
                    if ordered {
                        blocks.push(Block::OrderedList { start, items });
                    } else {
                        blocks.push(Block::BulletList(items));
                    }
                }
            }
            Event::Start(Tag::Table(alignments)) => {
                let align: Vec<TableAlign> = alignments
                    .iter()
                    .map(|alignment| match alignment {
                        Alignment::None => TableAlign::None,
                        Alignment::Left => TableAlign::Left,
                        Alignment::Center => TableAlign::Center,
                        Alignment::Right => TableAlign::Right,
                    })
                    .collect();
                *pos += 1;
                // The head holds bare cells with no row wrapper.
                let mut header = Vec::new();
                while let Some(event) = events.get(*pos) {
                    match event {
                        Event::Start(Tag::TableHead) => {
                            *pos += 1;
                        }
                        Event::Start(Tag::TableCell) => {
                            *pos += 1;
                            let frags = inline_until(events, pos, &TagEnd::TableCell, nested);
                            header.push(frag_spans(frags));
                        }
                        Event::End(found) => {
                            *pos += 1;
                            if *found == TagEnd::TableHead {
                                break;
                            }
                        }
                        _ => {
                            *pos += 1;
                        }
                    }
                }
                let mut rows = Vec::new();
                while let Some(event) = events.get(*pos) {
                    match event {
                        Event::Start(Tag::TableRow) => {
                            *pos += 1;
                            rows.push(parse_row(events, pos, &TagEnd::TableRow, nested));
                        }
                        Event::End(found) => {
                            *pos += 1;
                            if *found == TagEnd::Table {
                                break;
                            }
                        }
                        _ => {
                            *pos += 1;
                        }
                    }
                }
                if !header.is_empty() {
                    let width = header.len();
                    let mut align = align;
                    align.resize(width, TableAlign::None);
                    let rows: Vec<Vec<Vec<Span>>> = rows
                        .into_iter()
                        .map(|mut row| {
                            row.resize(width, Vec::new());
                            row
                        })
                        .collect();
                    blocks.push(Block::Table {
                        header,
                        rows,
                        align,
                    });
                }
            }
            Event::Start(Tag::HtmlBlock) => {
                *pos += 1;
                skip_until(events, pos, &TagEnd::HtmlBlock);
            }
            // Definition lists, footnotes and metadata need their options,
            // which stay off; skip them structurally if they ever appear.
            Event::Start(Tag::FootnoteDefinition(_)) => {
                *pos += 1;
                skip_until(events, pos, &TagEnd::FootnoteDefinition);
            }
            Event::Start(_) => {
                *pos += 1;
            }
            Event::Rule => {
                *pos += 1;
                blocks.push(Block::Rule);
            }
            // Inline events never open a block, but a defensive paragraph
            // keeps stray text visible instead of dropping it.
            Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak => {
                let mut frags = Vec::new();
                while let Some(event) = events.get(*pos) {
                    match event {
                        Event::Text(text) => {
                            *pos += 1;
                            frags.extend(linkify_text(text));
                        }
                        Event::Code(code) => {
                            *pos += 1;
                            push_frag(&mut frags, Frag::Span(code_span(code)));
                        }
                        Event::SoftBreak => {
                            *pos += 1;
                            push_frag(&mut frags, Frag::Span(Span::Text("\n".to_string())));
                        }
                        Event::HardBreak => {
                            *pos += 1;
                            push_frag(&mut frags, Frag::Span(Span::Text("\n".to_string())));
                        }
                        _ => break,
                    }
                }
                blocks.extend(paragraph_blocks(frags));
            }
            Event::End(found) => {
                *pos += 1;
                if end.is_some_and(|end| found == end) {
                    return blocks;
                }
            }
            _ => {
                *pos += 1;
            }
        }
    }
    blocks
}

/// Rebuilds a [`pulldown_cmark::HeadingLevel`] from its number for end-tag
/// matching; the parser only ever emits 1–6, anything else closes as H1.
fn level_as_heading(level: u8) -> pulldown_cmark::HeadingLevel {
    use pulldown_cmark::HeadingLevel::*;
    match level {
        1 => H1,
        2 => H2,
        3 => H3,
        4 => H4,
        5 => H5,
        _ => H6,
    }
}

/// Parses `source` into blocks, uncached. Prefer [`parsed_markdown`], which
/// memoises this across frames.
pub fn parse_markdown(source: &str) -> Vec<Block> {
    let events: Vec<Event> = Parser::new_ext(source, parser_options()).collect();
    let mut pos = 0;
    blocks_until(&events, &mut pos, None, 0)
}

/// Parses `source` as a document: [`parse_markdown`], except a soft break (a
/// single newline inside a paragraph) joins its lines with a space, as
/// CommonMark specifies, so a hard-wrapped README reads as paragraphs. The
/// chat parse draws it as a line break instead. A settled whole-JSON source
/// still draws as one `json` code block.
pub(crate) fn parse_markdown_document(source: &str) -> Vec<Block> {
    if let Some(pretty) = aui_protocol::json::pretty_json_document(source) {
        return vec![Block::CodeBlock { lang: Some("json".into()), text: pretty }];
    }
    let events: Vec<Event> = Parser::new_ext(&source[front_matter_end(source)..], parser_options())
        .map(|event| match event {
            Event::SoftBreak => Event::Text(" ".into()),
            other => other,
        })
        .collect();
    let mut pos = 0;
    blocks_until(&events, &mut pos, None, 0)
}

/// Where a document's text starts: past a YAML front matter block at its very
/// top (a note's or a skill's fields, which CommonMark reads as a rule and a
/// heading), else 0.
fn front_matter_end(source: &str) -> usize {
    let mut lines = source.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| line.trim_end() == "---") else { return 0 };
    let mut at = first.len();
    let mut fields = false;
    for line in lines {
        at += line.len();
        let text = line.trim_end();
        match text {
            "---" | "..." => return if fields { at } else { 0 },
            _ if text.is_empty() || text.starts_with([' ', '\t', '#', '-']) => {}
            _ if text.split_once(':').is_some_and(|(key, _)| !key.contains(char::is_whitespace)) => fields = true,
            _ => return 0,
        }
    }
    0
}

/// Parses `source` into blocks for a message known to be `settled` (complete).
/// When `settled` and the whole trimmed source is a JSON object or array (see
/// [`aui_protocol::json::pretty_json_document`]), the result is a single
/// `json` [`Block::CodeBlock`] with the 2-space pretty-printed document —
/// otherwise this is exactly [`parse_markdown`].
///
/// Streaming turns must pass `false` (or use [`parse_markdown`]): partial
/// JSON is not valid JSON, so gating on `settled` keeps a streaming message
/// from flipping between paragraph and code block on every chunk. Hosts mark
/// a view settled with `Markdown::settled`; the transcript entry wires it
/// automatically — [`AssistantTurn`](super::AssistantTurn) passes
/// `!streaming`, [`UserTurn`](super::UserTurn) passes `true` — so plain hosts
/// get it for free.
///
/// Selection and copy stay consistent with what is drawn: the code cell's
/// content IS the pretty-printed text, and every selection/copy lookup below
/// (`selected_text`, span text, select-all, fences) resolves through the same
/// settled-aware blocks via `blocks_for`, so offsets address the drawn
/// code, never the raw source.
pub fn parse_markdown_settled(source: &str, settled: bool) -> Vec<Block> {
    if settled {
        if let Some(pretty) = aui_protocol::json::pretty_json_document(source) {
            return vec![Block::CodeBlock { lang: Some("json".into()), text: pretty }];
        }
    }
    parse_markdown(source)
}

/// The settled-aware blocks for `source`: the memoised [`parsed_blocks`]
/// unless `settled` and the whole source is a JSON document, in which case a
/// single-`json`-code-block vec. Settled sources are memoised under their own
/// scope, so the JSON check and pretty-print run once per settled source, not
/// once per frame; streaming sources share the plain markdown memo.
fn blocks_for(source: &str, settled: bool) -> Arc<Vec<Block>> {
    if settled {
        return PARSED.get_or_insert("settled", source, |source| {
            match aui_protocol::json::pretty_json_document(source) {
                Some(pretty) => vec![Block::CodeBlock { lang: Some("json".into()), text: pretty }],
                None => parse_markdown(source),
            }
        });
    }
    parsed_blocks(source)
}

/// [`parse_markdown_document`], memoised under its own scope: what a view
/// with [`Markdown::commonmark_breaks`] paints and copies from.
fn document_blocks(source: &str) -> Arc<Vec<Block>> {
    PARSED.get_or_insert("document", source, parse_markdown_document)
}

/// The memo behind [`parsed_markdown`].
static PARSED: LazyLock<Memo<Vec<Block>>> = LazyLock::new(|| Memo::new(PARSED_CACHE_CAP));

/// Parses `source` into shared blocks, memoised across frames: every render
/// of the same turn hits the memo instead of re-running the parser, which is
/// the per-delta re-parse the transcript diagnosis attributes the scroll jank
/// to. See the module docs for the key and the bound.
///
/// `style` is accepted for call-site symmetry with the renderers and is **not**
/// part of the key: [`Block`]s carry no colours or sizes, so blocks parsed
/// under one style are exactly the blocks another style would parse.
pub fn parsed_markdown(source: &str, style: &ProseStyle) -> Arc<Vec<Block>> {
    let _ = style;
    parsed_blocks(source)
}

/// [`parsed_markdown`] without the vestigial style argument: the one entry
/// point every in-crate caller (renderers and the copy path alike) uses.
///
/// A miss goes through [`MarkdownStream`](super::MarkdownStream)'s small
/// cache: when `source` extends a source parsed recently (the previous chunk
/// of a streaming turn) only its open tail is re-parsed. The result is
/// identical to [`parse_markdown`].
pub(super) fn parsed_blocks(source: &str) -> Arc<Vec<Block>> {
    PARSED.get_or_insert("", source, super::markdown_stream::streamed_blocks)
}

/// The blocks a still-streaming turn paints ([`Markdown::streaming`]),
/// memoised under their own scope.
fn live_blocks(source: &str) -> Arc<Vec<Block>> {
    PARSED.get_or_insert("live", source, super::markdown_stream::live_blocks)
}

/// One fenced code block in a markdown source, in document order.
///
/// `index` numbers every fenced or indented code block from 0 in the order
/// the renderer paints them — quoted fences included — while tables, lists
/// and inline code never take a number; see [`markdown_fences`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownFence {
    /// The fence's number in document order, from 0.
    pub index: usize,
    /// The fence info string's first word, if any.
    pub language: Option<String>,
    /// The code without the trailing newline the parser includes.
    pub(crate) code: String,
}

/// Lists `source`'s fenced code blocks in document order. Memoised through
/// the same parse the renderer paints, so the list cannot disagree with what
/// is shown.
pub fn markdown_fences(source: &str) -> Vec<MarkdownFence> {
    let mut out = Vec::new();
    collect_fences(&parsed_blocks(source), &mut out);
    out
}

/// [`markdown_fences`] for a message known to be `settled`: a settled
/// whole-JSON message reports its single `json` block as fence 0, matching
/// the renderer.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn markdown_fences_settled(source: &str, settled: bool) -> Vec<MarkdownFence> {
    let mut out = Vec::new();
    collect_fences(&blocks_for(source, settled), &mut out);
    out
}

/// Pushes one [`MarkdownFence`] per code block in render order, recursing
/// into quotes exactly like [`render_block`], so the indices match the
/// `host_action` indices the renderer assigns.
fn collect_fences(blocks: &[Block], out: &mut Vec<MarkdownFence>) {
    for block in blocks {
        match block {
            Block::CodeBlock { lang, text } => {
                out.push(MarkdownFence {
                    index: out.len(),
                    language: lang.clone(),
                    code: text.clone(),
                });
            }
            Block::Quote(inner) => collect_fences(inner, out),
            _ => {}
        }
    }
}

/// The UI face, built once. `font(name)` is cheap but not free, and the run
/// builders below call it twice per text block per frame; a `Font` is a
/// handle (`SharedString` family plus feature and fallback lists), so cloning
/// the shared one is an atomic bump instead of a rebuild.
static UI_FONT: LazyLock<gpui::Font> = LazyLock::new(|| font(scale::FONT_UI));
/// The mono face, built once. See [`UI_FONT`].
static MONO_FONT: LazyLock<gpui::Font> = LazyLock::new(|| font(scale::FONT_MONO));

/// A clone of the shared UI face.
pub(super) fn ui_font() -> gpui::Font {
    UI_FONT.clone()
}

/// A clone of the shared mono face.
pub(super) fn mono_font() -> gpui::Font {
    MONO_FONT.clone()
}

/// Builds the shaped text, runs and link ranges for `spans`. This is the one
/// run builder for both [`prose`](super::prose) and [`Markdown`]: `link_ink`
/// colours link runs, and callers that never emit links pass a shaping-only
/// stand-in, which is safe because colour and underline do not change glyph
/// shaping.
pub(crate) fn span_runs(
    spans: &[Span],
    style: &ProseStyle,
    link_ink: Hsla,
) -> (String, Vec<TextRun>, Vec<LinkRange>) {
    let ui: gpui::Font = ui_font();
    let mono: gpui::Font = mono_font();
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut links = Vec::new();
    for span in spans {
        let run = match span {
            Span::Text(s) => TextRun {
                len: s.len(),
                font: ui.clone(),
                color: style.ink,
                background_color: None,
                underline: None,
                strikethrough: None,
            },
            Span::Code(s) => TextRun {
                len: s.len(),
                font: mono.clone(),
                color: style.code_ink,
                background_color: Some(style.code_bg),
                underline: None,
                strikethrough: None,
            },
            Span::Bold(s) => {
                let mut bold = ui.clone();
                bold.weight = FontWeight::SEMIBOLD;
                TextRun {
                    len: s.len(),
                    font: bold,
                    color: style.ink,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }
            }
            Span::Italic(s) => {
                let mut italic = ui.clone();
                italic.style = FontStyle::Italic;
                TextRun {
                    len: s.len(),
                    font: italic,
                    color: style.ink,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }
            }
            // The colour is explicit: gpui paints a `None` strikethrough
            // colour as transparent, so it would silently not draw.
            Span::Strikethrough(s) => TextRun {
                len: s.len(),
                font: ui.clone(),
                color: style.ink,
                background_color: None,
                underline: None,
                strikethrough: Some(StrikethroughStyle {
                    thickness: px(LINK_UNDERLINE),
                    color: Some(style.ink),
                }),
            },
            // Code that is a link: the code face and ground, with the link's
            // faint underline so it reads as clickable.
            Span::CodeLink { code, .. } => TextRun {
                len: code.len(),
                font: mono.clone(),
                color: style.code_ink,
                background_color: Some(style.code_bg),
                underline: Some(UnderlineStyle {
                    thickness: px(LINK_UNDERLINE),
                    color: Some(style.code_ink.alpha(LINK_UNDERLINE_ALPHA)),
                    wavy: false,
                }),
                strikethrough: None,
            },
            Span::Link { label, .. } => TextRun {
                len: label.len(),
                font: ui.clone(),
                color: link_ink,
                background_color: None,
                // The link in the foreground, its underline faint —
                // the foreground at 42 % lands on the faint step (#6E6E78)
                // over the sheet, and stays right in light.
                underline: Some(UnderlineStyle {
                    thickness: px(LINK_UNDERLINE),
                    color: Some(link_ink.alpha(LINK_UNDERLINE_ALPHA)),
                    wavy: false,
                }),
                strikethrough: None,
            },
        };
        let (s, is_link) = match span {
            Span::Text(s)
            | Span::Code(s)
            | Span::Bold(s)
            | Span::Italic(s)
            | Span::Strikethrough(s) => (s, None),
            Span::Link { label, target } | Span::CodeLink { code: label, target } => (label, Some(target)),
        };
        if let Some(target) = is_link {
            let start = text.len();
            text.push_str(s);
            if start != text.len() {
                links.push(LinkRange {
                    range: start..text.len(),
                    target: target.clone(),
                });
            }
        } else {
            text.push_str(s);
        }
        runs.push(run);
    }
    (text, runs, links)
}

/// The text and runs of the block that closes `source`, built exactly as
/// [`Markdown`] builds them, so a caller that has to measure where the text
/// ends (the streaming caret) shapes the same glyphs that are painted.
/// `None` when a list, code block, table, rule or image closes the text: the
/// caret does not follow those. Headings count as text — a turn can stream a
/// heading first. Reads the blocks a streaming turn paints.
pub(crate) fn last_block_runs(
    source: &str,
    style: &ProseStyle,
    link_ink: Hsla,
) -> Option<(String, Vec<TextRun>)> {
    let blocks = live_blocks(source);
    let spans = match blocks.last()? {
        Block::Paragraph(spans) => spans,
        Block::Heading { spans, .. } => spans,
        _ => return None,
    };
    let (text, runs, _) = span_runs(spans, style, link_ink);
    if text.is_empty() {
        None
    } else {
        Some((text, runs))
    }
}

/// Render state threaded through block rendering: the link ink, the app's
/// stored selection, the intents, and the highlight colour. `prefix` scopes
/// cell keys inside nested quotes; see [`SelectionKey::quote_prefix`].
#[derive(Clone)]
struct SelCtx {
    link_ink: Hsla,
    /// Where relative image paths resolve ([`Markdown::image_root`]).
    image_root: Option<SharedString>,
    selection: Option<TextSelection>,
    on_change: Option<SelectionHandler>,
    on_link: Option<LinkHandler>,
    color: Hsla,
    prefix: String,
    span: Option<SpanCtx>,
    /// Find marks for this view and their two tints.
    find: Option<FindCtx>,
}

/// A view's find marks and their two tints (every match, the current one).
type FindCtx = (Rc<Vec<super::find::FindMark>>, (Hsla, Hsla));

/// Code-block intents arriving from fences ([`CodeBlockAction::Copy`]).
type FenceCodeHandler = Rc<dyn Fn(CodeBlockAction, &mut Window, &mut App)>;

/// Fence state threaded through block rendering alongside [`SelCtx`]: the
/// handler that receives the fences' [`CodeBlockAction`]s and the running
/// fence number.
#[derive(Clone, Default)]
struct FenceCtx {
    /// The handler for fence code actions, if the host set one.
    on_action: Option<FenceCodeHandler>,
    /// The next fence number: incremented for every code block in render
    /// order, so the renderer assigns the same indices [`collect_fences`]
    /// reports. Mutable, hence the `&mut` threading through the block
    /// renderer.
    next: usize,
}

/// Cross-cell selection state threaded through block rendering alongside
/// [`SelCtx`]: the held span, the cells' document order, and the app's
/// span-event handler. When present, cells highlight from the span and report
/// [`SpanEvent`](super::SpanEvent)s; the legacy single-cell selection above
/// is ignored, so a view never mixes the two paths.
#[derive(Clone)]
struct SpanCtx {
    /// The selectable cells in render order; see [`walk_units`].
    order: Rc<Vec<SelectionKey>>,
    /// The span the app holds for this view.
    current: Option<MessageSelection>,
    /// The app's span-event handler; `None` highlights a scripted span with
    /// no interaction.
    on_event: Option<SpanHandler>,
}

/// Applies the selection state to a freshly built cell element: the visible
/// range when the app's selection sits on `key`, link ranges with their click
/// intent, and the selection-change intent. A cross-cell span's slice of this
/// cell is resolved against the element's own text, so it lands on that
/// text's char boundaries.
fn finish_cell(
    mut element: SelectableText,
    key: &SelectionKey,
    links: Vec<LinkRange>,
    sel: &SelCtx,
) -> SelectableText {
    let text = element.text().clone();
    if let Some((marks, colors)) = &sel.find {
        let local = super::find::cell_marks(marks, key, *colors);
        if !local.is_empty() {
            element = element.marks(local);
        }
    }
    if let Some(span) = &sel.span {
        if let Some(range) = span
            .current
            .as_ref()
            .and_then(|current| current.range_for_cell(key, &text, &span.order))
        {
            element = element.selection(Some(range));
        }
        if !links.is_empty() {
            element = element.links(links);
            if let Some(handler) = &sel.on_link {
                let handler = handler.clone();
                element = element.on_link(move |target, window, cx| handler(target, window, cx));
            }
        }
        if let Some(handler) = &span.on_event {
            let handler = handler.clone();
            element = element.on_span_event(move |event, window, cx| handler(event, window, cx));
        }
        return element;
    }
    if let Some(range) = sel
        .selection
        .as_ref()
        .filter(|current| current.cell == *key)
        .map(|current| current.range.clone())
    {
        element = element.selection(Some(range));
    }
    if !links.is_empty() {
        element = element.links(links);
        if let Some(handler) = &sel.on_link {
            let handler = handler.clone();
            element = element.on_link(move |target, window, cx| handler(target, window, cx));
        }
    }
    if let Some(handler) = &sel.on_change {
        let handler = handler.clone();
        element = element.on_selection_change(move |next, window, cx| handler(next, window, cx));
    }
    element
}

/// Renders `spans` as one selectable text cell: the selection paints behind
/// the glyphs when the app's selection sits on `key`, and a press-release
/// without movement on a link range still clicks through `on_link`.
fn inline_element(
    id: ElementId,
    key: SelectionKey,
    spans: &[Span],
    style: &ProseStyle,
    sel: &SelCtx,
) -> gpui::AnyElement {
    let (text, runs, links) = span_runs(spans, style, sel.link_ink);
    if text.is_empty() {
        return div().into_any_element();
    }
    let element = selectable_text(id, key.clone(), text)
        .runs(runs)
        .selection_color(sel.color);
    div()
        .w_full()
        .child(finish_cell(element, &key, links, sel))
        .into_any_element()
}

/// Renders one list item row: a fixed marker cell in `marker_ink` (ordered
/// markers are muted) plus the item text.
fn list_item_marked(
    marker: String,
    marker_ink: Hsla,
    spans: &[Span],
    style: &ProseStyle,
    id: ElementId,
    key: SelectionKey,
    sel: &SelCtx,
) -> gpui::AnyElement {
    h_flex()
        .w_full()
        .items_start()
        .child(
            div()
                .flex_none()
                .w(px(LIST_INDENT))
                .flex()
                .justify_center()
                .text_color(marker_ink)
                .child(marker),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(inline_element(id, key, spans, style, sel)),
        )
        .into_any_element()
}

/// The width each column asks for: its longest cell's, padding included, at
/// most [`TABLE_MAX_COL`]. Every column was as wide as every other, so a row
/// number took as much as the sentence beside it.
fn column_widths(header: &[Vec<Span>], rows: &[Vec<Vec<Span>>], size: f32) -> Vec<f32> {
    let mut widths = vec![0.0_f32; header.len()];
    for row in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)) {
        for (width, cell) in widths.iter_mut().zip(row) {
            let chars: usize = cell.iter().map(|span| span_text(span).chars().count()).sum();
            *width = width.max((chars as f32 * size * TABLE_CHAR_W + 2.0 * CELL_PAD_X).min(TABLE_MAX_COL));
        }
    }
    widths
}

/// The width each column never goes under: its longest word's, so no word is
/// cut in half, and [`TABLE_MIN_COL`] where a body cell has that much to say.
fn column_floors(header: &[Vec<Span>], rows: &[Vec<Vec<Span>>], size: f32) -> Vec<f32> {
    let px_of = |chars: usize| chars as f32 * size * TABLE_CHAR_W + 2.0 * CELL_PAD_X;
    let mut floors = vec![0.0_f32; header.len()];
    for (r, row) in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)).enumerate() {
        for (floor, cell) in floors.iter_mut().zip(row) {
            let (mut chars, mut word, mut longest) = (0usize, 0usize, 0usize);
            for c in cell.iter().flat_map(|span| span_text(span).chars()) {
                chars += 1;
                word = if matches!(c, ' ' | '/' | '\n') { 0 } else { word + 1 };
                longest = longest.max(word);
            }
            *floor = floor.max(px_of(longest).min(TABLE_MAX_WORD));
            if r > 0 {
                *floor = floor.max(px_of(chars).min(TABLE_MIN_COL));
            }
        }
    }
    floors
}

/// Renders one table cell with its column alignment, in a column that asks
/// for `width` and never goes under `floor`: left-over room is shared out by
/// what each column asks for, and so is a shortage.
#[allow(clippy::too_many_arguments)]
fn table_cell(
    spans: &[Span],
    align: TableAlign,
    header: bool,
    style: &ProseStyle,
    id: ElementId,
    key: SelectionKey,
    sel: &SelCtx,
    (width, floor): (f32, f32),
) -> gpui::AnyElement {
    // Headers are uniformly semibold: map plain text onto the bold run
    // rather than threading a weight flag through the run builder.
    let bolded;
    let spans = if header {
        bolded = spans
            .iter()
            .map(|span| match span {
                Span::Text(t) => Span::Bold(t.clone()),
                Span::Italic(t) => Span::Bold(t.clone()),
                other => other.clone(),
            })
            .collect::<Vec<_>>();
        &bolded
    } else {
        spans
    };
    let mut cell = div()
        .flex_basis(px(width))
        .flex_grow(width)
        .flex_shrink(1.0)
        .min_w(px(floor))
        .px(px(CELL_PAD_X))
        .py(px(CELL_PAD_Y))
        .child(inline_element(id, key, spans, style, sel));
    cell = match align {
        TableAlign::None | TableAlign::Left => cell.text_left(),
        TableAlign::Center => cell.text_center(),
        TableAlign::Right => cell.text_right(),
    };
    cell.into_any_element()
}

/// Element ids nest one `(parent, name)` level at a time, so block children
/// key off a name under the turn id. The name is built into one `String` of
/// known capacity rather than through `format!`: this runs for every block of
/// every visible turn on every frame.
pub(super) fn block_id(id: &ElementId, index: usize, name: &str) -> ElementId {
    (id.clone(), SharedString::from(block_name(index, name, None, None))).into()
}

/// `block_id` for a block's `item`-th row (a list item), without the
/// intermediate `format!("li{item}")` the name used to be built with.
fn block_item_id(id: &ElementId, index: usize, name: &str, item: usize) -> ElementId {
    (id.clone(), SharedString::from(block_name(index, name, Some(item), None))).into()
}

/// `block_id` for a table cell: `md-{index}-h{col}` for a header cell,
/// `md-{index}-c{row}-{col}` for a body cell.
fn block_cell_id(id: &ElementId, index: usize, row: Option<usize>, col: usize) -> ElementId {
    let name = match row {
        None => block_name(index, "h", Some(col), None),
        Some(row) => block_name(index, "c", Some(row), Some(col)),
    };
    (id.clone(), SharedString::from(name)).into()
}

/// [`block_item_id`] under a name the measurement module can reach.
#[cfg(test)]
pub(super) fn block_item_id_for_bench(id: &ElementId, index: usize, name: &str, item: usize) -> ElementId {
    block_item_id(id, index, name, item)
}

/// [`markdown_selected_text`] as it was before it went through the memo: a
/// full uncached parse per copy. Kept for the measurement module.
#[cfg(test)]
pub(super) fn selected_text_uncached_for_bench(source: &str, selection: &TextSelection) -> Option<String> {
    selected_text_in_blocks(&parse_markdown(source), selection)
}

/// `md-{index}-{name}{first}{-second}` in one allocation.
fn block_name(index: usize, name: &str, first: Option<usize>, second: Option<usize>) -> String {
    let mut out = String::with_capacity(8 + name.len() + 8);
    out.push_str("md-");
    push_usize(&mut out, index);
    out.push('-');
    out.push_str(name);
    if let Some(first) = first {
        push_usize(&mut out, first);
    }
    if let Some(second) = second {
        out.push('-');
        push_usize(&mut out, second);
    }
    out
}

/// Rendered blocks with the gap applied between (never after) them.
fn render_blocks(
    id: &ElementId,
    blocks: &[Block],
    style: &ProseStyle,
    palette: &aui_tokens::Palette,
    sel: &SelCtx,
    fence: &mut FenceCtx,
    cx: &App,
) -> Vec<gpui::AnyElement> {
    let mut out = Vec::new();
    let count = blocks.len();
    for (index, block) in blocks.iter().enumerate() {
        let child = render_block(id, index, block, style, palette, sel, fence, cx);
        if index + 1 == count {
            out.push(child);
        } else {
            out.push(div().w_full().mb(px(block_gap(block, &blocks[index + 1], style))).child(child).into_any_element());
        }
    }
    out
}

/// The space between two consecutive blocks: a heading
/// keeps its own above and below, a each side, a list its short
/// trailing gap, everything else the paragraph gap.
fn block_gap(block: &Block, next: &Block, style: &ProseStyle) -> f32 {
    let above = |b: &Block| match b {
        Block::Heading { level: 2, .. } => Some(H2_ABOVE),
        Block::Heading { level: 3, .. } => Some(H3_ABOVE),
        Block::Rule => Some(RULE_GAP),
        _ => None,
    };
    let below = match block {
        Block::Heading { level: 2, .. } => Some(H2_BELOW),
        Block::Heading { level: 3, .. } => Some(H3_BELOW),
        Block::Rule => Some(RULE_GAP),
        Block::BulletList(_) | Block::OrderedList { .. } => Some(LIST_AFTER_GAP),
        _ => None,
    };
    match (below, above(next)) {
        (Some(b), Some(a)) => a.max(b),
        (Some(b), None) => b,
        (None, Some(a)) => a,
        (None, None) => style.paragraph_gap,
    }
}

/// Renders one block. `index` keys element ids within the turn; selection
/// keys scope under `sel.prefix`, so quoted cells never collide.
#[allow(clippy::too_many_arguments)]
fn render_block(
    id: &ElementId,
    index: usize,
    block: &Block,
    style: &ProseStyle,
    palette: &aui_tokens::Palette,
    sel: &SelCtx,
    fence: &mut FenceCtx,
    cx: &App,
) -> gpui::AnyElement {
    match block {
        Block::Paragraph(spans) => inline_element(
            block_id(id, index, "p"),
            SelectionKey::paragraph(&sel.prefix, index),
            spans,
            style,
            sel,
        ),
        Block::Heading { level, spans } => {
            let step = (level.saturating_sub(1) as usize).min(HEADING_ROLES.len() - 1);
            let role = HEADING_ROLES[step];
            let (text, mut runs, links) = span_runs(spans, style, sel.link_ink);
            // Headings are uniformly semibold; code spans keep the mono
            // face at its own weight so code still reads as code.
            let mono = font(scale::FONT_MONO);
            for run in runs.iter_mut() {
                if run.font.family != mono.family {
                    run.font.weight = FontWeight::SEMIBOLD;
                }
            }
            if text.is_empty() {
                return div().into_any_element();
            }
            let key = SelectionKey::heading(&sel.prefix, index);
            let element = selectable_text(block_id(id, index, "h"), key.clone(), text)
                .runs(runs)
                .selection_color(sel.color);
            let body = div()
                .w_full()
                .child(finish_cell(element, &key, links, sel))
                .into_any_element();
            div()
                .w_full()
                .ui(role, cx)
                .text_color(style.ink)
                .child(body)
                .into_any_element()
        }
        Block::BulletList(items) | Block::OrderedList { items, .. } => {
            let ordered = matches!(block, Block::OrderedList { .. });
            let mut list = v_flex().w_full().gap(px(LIST_ITEM_GAP));
            for (n, item) in items.iter().enumerate() {
                // Ordered markers are muted, bullets keep the ink.
                let marker_ink = match item.marker {
                    ListMarker::Number(_) => palette.fg_muted,
                    ListMarker::Bullet => style.ink,
                };
                let row = list_item_marked(
                    item.marker_text(),
                    marker_ink,
                    &item.spans,
                    style,
                    block_item_id(id, index, "li", n),
                    SelectionKey::list_item(&sel.prefix, index, ordered, n),
                    sel,
                );
                let depth = item.depth.min(LIST_MAX_INDENT_DEPTH);
                list = list.child(div().w_full().pl(px(LIST_INDENT * f32::from(depth))).child(row));
            }
            list.into_any_element()
        }
        Block::CodeBlock { lang, text } => {
            // The header keeps the `code_block` shape (name plus language
            // tag); a fence carries no filename, so the name stays `code`
            // and the info string feeds the tag and the highlighter.
            let mut fenced =
                code_block(block_id(id, index, "code"), "code", text.clone()).fold_long(true);
            if let Some(lang) = lang {
                fenced = fenced.language(lang.clone());
            }
            // The counter numbers every code block in render order, so this
            // index is the one `markdown_fences` reports for the same fence:
            // tables, lists and inline code never touch it.
            fence.next += 1;
            if let Some(on_code) = &fence.on_action {
                let on_code = on_code.clone();
                fenced =
                    fenced.on_action(move |action, window, cx| on_code(action, window, cx));
            }
            // Fences select like every other cell: the block's lines share
            // one key with byte offsets over the whole block text.
            let key = SelectionKey::code(&sel.prefix, index);
            fenced = fenced.selection_key(key.clone()).selection_color(sel.color);
            if let Some((marks, colors)) = &sel.find {
                fenced = fenced.find_marks(super::find::cell_marks(marks, &key, *colors));
            }
            if let Some(span) = &sel.span {
                if let Some(range) = span
                    .current
                    .as_ref()
                    .and_then(|current| current.range_for_cell(&key, text, &span.order))
                {
                    fenced = fenced.selection(Some(range));
                }
                if let Some(handler) = &span.on_event {
                    let handler = handler.clone();
                    fenced =
                        fenced.on_span_event(move |event, window, cx| handler(event, window, cx));
                }
            } else {
                if let Some(range) = sel
                    .selection
                    .as_ref()
                    .filter(|current| current.cell == key)
                    .map(|current| current.range.clone())
                {
                    fenced = fenced.selection(Some(range));
                }
                if let Some(handler) = &sel.on_change {
                    let handler = handler.clone();
                    fenced =
                        fenced.on_selection_change(move |next, window, cx| handler(next, window, cx));
                }
            }
            fenced.into_any_element()
        }
        Block::Table {
            header,
            rows,
            align,
        } => {
            let widths = column_widths(header, rows, f32::from(style.role.size(cx)));
            let floors = column_floors(header, rows, f32::from(style.role.size(cx)));
            let width_of = |n: usize| (widths.get(n).copied().unwrap_or(TABLE_MIN_COL), floors.get(n).copied().unwrap_or(TABLE_MIN_COL));
            // As wide as its columns need, so a row's ground and lines reach
            // its end where the table scrolls.
            let mut grid = v_flex().w_full().min_w(px(floors.iter().sum()));
            // Its headings are bold over one line: no band of their own, which
            // made a table heavier than the prose around it.
            let mut head = h_flex().w_full();
            for (n, cell) in header.iter().enumerate() {
                head = head.child(table_cell(
                    cell,
                    align.get(n).copied().unwrap_or(TableAlign::None),
                    true,
                    style,
                    block_cell_id(id, index, None, n),
                    SelectionKey::table_cell(&sel.prefix, index, None, n),
                    sel,
                    width_of(n),
                ));
            }
            grid = grid.child(
                div()
                    .w_full()
                    .border_b_1()
                    .border_color(palette.line)
                    .child(head),
            );
            for (r, row) in rows.iter().enumerate() {
                let mut line = h_flex().id(block_cell_id(id, index, Some(r), usize::MAX)).w_full().paint_states(StatePaint::new().pressable(false), palette);
                for (n, cell) in row.iter().enumerate() {
                    line = line.child(table_cell(
                        cell,
                        align.get(n).copied().unwrap_or(TableAlign::None),
                        false,
                        style,
                        block_cell_id(id, index, Some(r), n),
                        SelectionKey::table_cell(&sel.prefix, index, Some(r), n),
                        sel,
                        width_of(n),
                    ));
                }
                if r > 0 {
                    line = line.border_t_1().border_color(palette.line);
                }
                grid = grid.child(line);
            }
            // The table scrolls inside its own frame instead of squeezing
            // columns or spilling past the turn.
            crate::util::flat_block(div().w_full().rounded(px(crate::transcript::card::CARD_RADIUS)), palette, palette.surface_2)
                .overflow_hidden()
                .child(WideTable { id: block_id(id, index, "scroll"), grid: grid.into_any_element() })
                .into_any_element()
        }
        Block::Quote(inner) => {
            // Quotes nest the same renderer one ink step dimmer, behind a
            // hairline rail; no accent, per the calm-colour rule. Selection
            // keys scope under the quote prefix so quoted cells never collide
            // with top-level ones.
            let mut dimmed = *style;
            dimmed.ink = palette.fg_muted;
            let nested: ElementId =
                (id.clone(), SharedString::from(format!("md-{index}-q"))).into();
            let quoted = SelCtx {
                prefix: SelectionKey::quote_prefix(&sel.prefix, index),
                ..sel.clone()
            };
            div()
                .w_full()
                .border_l(px(QUOTE_RULE))
                .border_color(palette.overlay_ink(QUOTE_RULE_ALPHA))
                .py(px(QUOTE_PAD_Y))
                .pl(px(QUOTE_INDENT))
                .children(render_blocks(&nested, inner, &dimmed, palette, &quoted, fence, cx))
                .into_any_element()
        }
        Block::Rule => div()
            .w_full()
            .h(px(1.0))
            .bg(palette.line)
            .into_any_element(),
        Block::Image { alt, url } => image_block(block_id(id, index, "img"), alt, url, sel.image_root.as_deref(), palette, cx),
    }
}

/// A table that scrolls sideways where its columns need more than the
/// column has, and fades at each side it goes on past: a clipped table with
/// no sign of it read as a whole one.
#[derive(IntoElement)]
struct WideTable {
    id: ElementId,
    grid: gpui::AnyElement,
}

impl RenderOnce for WideTable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The table's own ground, so what goes on fades into it.
        let fill = cx.aui().colors.surface_2;
        let kept = window.use_keyed_state((self.id.clone(), "place"), cx, |_, _| (gpui::ScrollHandle::new(), (false, false)));
        let (scroll, (before, after)) = kept.read(cx).clone();
        let measured = scroll.clone();
        let edge = move |angle: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(TABLE_FADE))
                .bg(gpui::linear_gradient(angle, gpui::linear_color_stop(fill.alpha(0.0), 0.0), gpui::linear_color_stop(fill, 1.0)))
        };
        div()
            .relative()
            .w_full()
            .child(div().id(self.id).w_full().overflow_x_scroll().track_scroll(&scroll).child(self.grid))
            // What there is past each side is known once the row is laid out, so this
            // comes after it.
            .on_prepaint(move |_, _, cx| {
                let past = -f32::from(measured.offset().x);
                let most = f32::from(measured.max_offset().x);
                let now = (past > 1.0, past < most - 1.0);
                if kept.read(cx).1 != now {
                    // Past this frame: a draw hears no notify.
                    let kept = kept.clone();
                    cx.defer(move |cx| {
                        kept.update(cx, |kept, cx| {
                            kept.1 = now;
                            cx.notify();
                        });
                    });
                }
            })
            .when(before, |d| d.child(edge(270.0).left_0()))
            .when(after, |d| d.child(edge(90.0).right_0().debug_selector(|| "table-more".to_owned())))
    }
}

/// Where an image's picture comes from: an `http(s)` URL as given, an
/// absolute path that exists, or a relative path under `root` that exists.
/// `None` is a picture that cannot be shown, which draws the missing block.
pub(crate) fn resolve_image(url: &str, root: Option<&str>) -> Option<gpui::ImageSource> {
    if url.starts_with("http://") || url.starts_with("https://") {
        return Some(gpui::ImageSource::from(SharedString::from(url.to_owned())));
    }
    local_image(url, root).map(gpui::ImageSource::from)
}

/// The file an image's local `url` names, when it is there.
fn local_image(url: &str, root: Option<&str>) -> Option<std::path::PathBuf> {
    let local = url.strip_prefix("file://").unwrap_or(url);
    // As written first, then with `%20` and the like read: a name with a
    // space has to be written that way in a Markdown link.
    [local.to_owned(), percent_decoded(local)]
        .into_iter()
        .filter_map(|name| {
            let path = std::path::Path::new(&name);
            if path.is_absolute() { Some(path.to_path_buf()) } else { root.map(|root| std::path::Path::new(root).join(path)) }
        })
        .find(|full| full.is_file())
}

/// `text` with its `%XX` read; one that does not parse stays as written.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut ix = 0;
    while ix < bytes.len() {
        let hex = (bytes[ix] == b'%').then(|| text.get(ix + 1..ix + 3)).flatten().and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                ix += 3;
            }
            None => {
                out.push(bytes[ix]);
                ix += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The image block: a Raised block, radius 8, the picture
/// whole in its own shape (at most 480 tall, never larger than it is; one
/// whose size is not known covers the width) with its caption inside in caption
/// muted. A picture that cannot be loaded keeps the place: the file glyph,
/// the alt text, the path in faint mono — never a broken image.
fn image_block(id: ElementId, alt: &str, url: &str, root: Option<&str>, palette: &aui_tokens::Palette, cx: &App) -> gpui::AnyElement {
    let frame = || {
        crate::util::flat_block(v_flex().w_full().rounded(px(crate::transcript::card::CARD_RADIUS)), palette, palette.surface_2).overflow_hidden()
    };
    // The fallback outlives this render, so it carries the resolved roles
    // rather than the `App`.
    let (body, micro) = (TextRole::Body.spec(cx), TextRole::Micro.spec(cx));
    let missing = {
        let (alt, url) = (alt.to_owned(), url.to_owned());
        let p = *palette;
        move || -> gpui::AnyElement {
            crate::util::flat_block(h_flex().w_full().items_start().gap(px(CELL_PAD_X)).rounded(px(crate::transcript::card::CARD_RADIUS)), &p, p.surface_2)
                .px(px(IMAGE_CAPTION_PAD_X + 2.0))
                .py(px(IMAGE_CAPTION_PAD_X))
                .child(div().pt(px(2.0)).child(icon(IconName::File).size(px(IMAGE_GLYPH)).color(p.fg_muted)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(div().w_full().truncate().font_family(scale::FONT_UI).text_size(px(body.size)).line_height(px(body.line_height)).text_color(p.ink).child(if alt.is_empty() { "Image".to_owned() } else { alt.clone() }))
                        .child(div().w_full().truncate().font_family(scale::FONT_MONO).text_size(px(micro.size)).line_height(px(micro.line_height)).text_color(p.ink_4).child(format!("{url} · not available"))),
                )
                .into_any_element()
        }
    };
    let Some(source) = resolve_image(url, root) else {
        return missing();
    };
    let fallback = missing.clone();
    let picture = gpui::img(source).with_fallback(fallback);
    let size = local_image(url, root).and_then(|path| super::tool_card::picture_size(&path));
    let mut block = frame().id(id).child(match size {
        // The width it would have at its tallest, less where the column is
        // narrower; its height follows, so nothing is cut off.
        Some((w, h)) => {
            let mut shape = div().w_full().max_w(px(w * (IMAGE_MAX_H / h).min(1.0)));
            shape.style().aspect_ratio = Some(w / h);
            shape.child(picture.size_full().object_fit(gpui::ObjectFit::Contain)).into_any_element()
        }
        None => picture.object_fit(gpui::ObjectFit::Cover).w_full().max_h(px(IMAGE_MAX_H)).into_any_element(),
    });
    if !alt.is_empty() {
        block = block.child(
            div()
                .w_full()
                .px(px(IMAGE_CAPTION_PAD_X))
                .py(px(IMAGE_CAPTION_PAD_Y))
                .ui(TextRole::Caption, cx)
                .text_color(palette.fg_muted)
                .child(alt.to_owned()),
        );
    }
    block.into_any_element()
}

/// A markdown block column. Build with [`markdown`].
#[derive(IntoElement)]
pub struct Markdown {
    id: ElementId,
    source: SharedString,
    style: ProseStyle,
    on_link: Option<LinkHandler>,
    selection: Option<TextSelection>,
    on_selection_change: Option<SelectionHandler>,
    span: Option<MessageSelection>,
    /// The selection tint's strength, 0–1 ([`Markdown::selection_strength`]).
    selection_strength: f32,
    on_span: Option<SpanHandler>,
    on_code_action: Option<FenceCodeHandler>,
    image_root: Option<SharedString>,
    settled: bool,
    /// Still growing ([`Markdown::streaming`]).
    streaming: bool,
    /// Soft breaks join with a space ([`Markdown::commonmark_breaks`]).
    document: bool,
    find: Option<Rc<Vec<super::find::FindMark>>>,
    /// Draws file-name code spans the host resolves as links (A-003).
    code_links: Option<CodeLinkProbe>,
}

/// Renders `source` as markdown blocks in `style`.
pub fn markdown(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    style: ProseStyle,
) -> Markdown {
    Markdown {
        id: id.into(),
        source: source.into(),
        style,
        on_link: None,
        selection: None,
        on_selection_change: None,
        span: None,
        selection_strength: 1.0,
        on_span: None,
        on_code_action: None,
        image_root: None,
        settled: false,
        streaming: false,
        document: false,
        find: None,
        code_links: None,
    }
}

impl Markdown {
    /// Marks the message complete. A settled message whose whole trimmed
    /// text is a JSON object or array renders as a single `json` code block
    /// (see [`parse_markdown_settled`]); unset — the default — always renders
    /// plain markdown, which is what a streaming turn wants so partial JSON
    /// never flips the layout mid-stream. The transcript entry sets this
    /// from the turn state; raw hosts set it when their message is done.
    pub(crate) fn settled(mut self, settled: bool) -> Self {
        self.settled = settled;
        self
    }

    /// Marks the message still growing: an emphasis opener its tail has not
    /// closed yet is held back or drawn closed
    /// ([`MarkdownStream::live_blocks`](super::MarkdownStream::live_blocks)),
    /// never as a raw `**`. Copy reads the source as it stands
    /// ([`message_selected_text`]), so a range inside such a run is exact again
    /// the moment its closer arrives.
    pub(crate) fn streaming(mut self, streaming: bool) -> Self {
        self.streaming = streaming;
        self
    }

    /// Draws `source` as a document: a single newline inside a paragraph
    /// joins its lines with a space (CommonMark), so a hard-wrapped file
    /// reads as paragraphs — the file preview's Markdown. Unset (the
    /// default, every chat surface) a single newline is a line break: a
    /// person's pasted lines and a model's poem keep their shape. A
    /// document view is settled (a whole-JSON file draws as code).
    pub(crate) fn commonmark_breaks(mut self, document: bool) -> Self {
        self.document = document;
        self
    }

    /// The blocks this view paints and copies from.
    fn view_blocks(&self) -> Arc<Vec<Block>> {
        if self.document {
            document_blocks(&self.source)
        } else if self.streaming {
            live_blocks(&self.source)
        } else {
            blocks_for(&self.source, self.settled)
        }
    }

    /// Click handler for links: the argument is the clicked range's target.
    pub(crate) fn on_link(mut self, f: impl Fn(LinkTarget, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(std::rc::Rc::new(f));
        self
    }

    /// The stored selection this render highlights: the app owns one
    /// [`Option<TextSelection>`] per markdown view and passes it back here.
    /// Ignored while span mode is on (see
    /// [`span_selection`](Self::span_selection)).
    pub fn selection(mut self, selection: Option<&TextSelection>) -> Self {
        self.selection = selection.cloned();
        self
    }

    /// Selection intents: drags and word / paragraph picks arrive as `Some`,
    /// plain clicks elsewhere in a cell arrive as `None` (clearing). Not
    /// wired while span mode is on — cells report
    /// [`SpanEvent`](super::SpanEvent)s instead, so wiring both would
    /// double-report drags.
    pub fn on_selection_change(
        mut self,
        f: impl Fn(Option<TextSelection>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_selection_change = Some(std::rc::Rc::new(f));
        self
    }

    /// The stored cross-cell span this render highlights: the app owns one
    /// [`Option<MessageSelection>`] per markdown view (plus its
    /// [`SpanSession`](super::SpanSession)) and passes it back here. While
    /// span mode is on — a span or a span-event handler is set — cells
    /// highlight from the span and [`selection`](Self::selection) is ignored.
    pub fn span_selection(mut self, selection: Option<&MessageSelection>) -> Self {
        self.span = selection.cloned();
        self
    }

    /// The selection tint at `strength` (0–1) of its colour: a host fades a
    /// span it paints as a flash rather than a held selection — a sent
    /// quote's source, flashed once when the transcript scrolls back to it
    ///
    pub(crate) fn selection_strength(mut self, strength: f32) -> Self {
        self.selection_strength = strength;
        self
    }

    /// Cross-cell selection events for the view's
    /// [`SpanSession`](super::SpanSession): presses, hovers while any button
    /// is held, releases, and word / paragraph picks. A view in span mode
    /// wires this instead of [`on_selection_change`](Self::on_selection_change).
    pub fn on_span_event(mut self, f: impl Fn(SpanEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_span = Some(std::rc::Rc::new(f));
        self
    }

    /// Find marks: the host's matches in this view, from
    /// [`markdown_find`](super::markdown_find) over the same source and
    /// settledness. Each paints behind its glyphs in the find tint, the
    /// current one stronger; `None` (the default) paints nothing and costs
    /// nothing.
    pub fn find_marks(mut self, marks: Option<Rc<Vec<super::find::FindMark>>>) -> Self {
        self.find = marks.filter(|marks| !marks.is_empty());
        self
    }

    /// Where relative image paths resolve: the session's workspace. Without
    /// one only absolute paths and URLs can show a picture.
    /// A host's probe for file-name code spans (`report.md`, a path with
    /// spaces): the ones it resolves draw as links, the rest stay code.
    pub fn code_links(mut self, probe: Option<CodeLinkProbe>) -> Self {
        self.code_links = probe;
        self
    }

    pub(crate) fn image_root(mut self, root: Option<SharedString>) -> Self {
        self.image_root = root;
        self
    }

    /// Code-block intents from the fences: a copy reports
    /// [`CodeBlockAction::Copy`] after the clipboard write.
    pub(crate) fn on_code_action(
        mut self,
        f: impl Fn(CodeBlockAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_code_action = Some(Rc::new(f));
        self
    }

    /// Copies the selected text out of `selection`: the slice of the holding
    /// cell's shaped text (code spans and link labels read as plain words),
    /// or `None` when the key addresses no cell or the range is empty. The
    /// app puts this on the clipboard on ⌘C; the keybinding stays with the
    /// app. Reads the same settled-aware blocks the view paints, so a
    /// settled whole-JSON message copies from the drawn code.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn selected_text(&self, selection: &TextSelection) -> Option<String> {
        selected_text_in_blocks(&self.view_blocks(), selection)
    }

    /// Copies the selected text across `selection`'s cells in document order;
    /// see [`message_selected_text`]. The app puts this on the clipboard on
    /// ⌘C when it holds a span; the keybinding stays with the app. Settled-
    /// aware like [`selected_text`](Self::selected_text).
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn span_selected_text(&self, selection: &MessageSelection) -> Option<String> {
        selected_span_text(&self.view_blocks(), selection)
    }
}

/// Concatenates the shaped text of `spans`: what [`span_runs`] draws, minus
/// styling. Keep the arms in sync with `span_runs` — a string added there
/// must read here, or copies silently drop it.
fn spans_text(spans: &[Span]) -> String {
    spans.iter().map(span_text).collect()
}

/// One span's drawn text.
fn span_text(span: &Span) -> &str {
    match span {
        Span::Text(s) | Span::Code(s) | Span::Bold(s) | Span::Italic(s) | Span::Strikethrough(s) => s.as_str(),
        Span::Link { label, .. } | Span::CodeLink { code: label, .. } => label.as_str(),
    }
}

/// Copies the selected text out of `source` without building a view: the
/// slice of the holding cell's shaped text, or `None` when the key addresses
/// no cell or the range is empty. Blocks do not depend on the render style,
/// so this reads exactly what [`Markdown::selected_text`] would return for a
/// view of the same source. Turn views ([`UserTurn`](super::UserTurn),
/// [`AssistantTurn`](super::AssistantTurn)) have no `selected_text` method of
/// their own — the app copies through this, or through
/// [`turn_selected_text`](super::turn_selected_text).
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn markdown_selected_text(source: &str, selection: &TextSelection) -> Option<String> {
    selected_text_in_blocks(&parsed_blocks(source), selection)
}

/// [`markdown_selected_text`] for a message known to be `settled`: reads the
/// same settled-aware blocks [`Markdown::settled`] paints, so copy matches
/// the drawn `json` code block. Pass `!streaming` for assistant turns, `true`
/// for user turns (mirroring the transcript entry).
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn markdown_selected_text_settled(
    source: &str,
    selection: &TextSelection,
    settled: bool,
) -> Option<String> {
    selected_text_in_blocks(&blocks_for(source, settled), selection)
}

/// The blocks [`super::find::markdown_find`] walks: exactly what
/// [`blocks_for`] memoises, parsed fresh so the search can run off the UI
/// thread.
pub(super) fn blocks_for_find(source: &str, settled: bool) -> Vec<Block> {
    parse_markdown_settled(source, settled)
}

/// Every selectable cell of `blocks` in render order: its key, its shaped
/// text, and whether it is a code block (for find).
pub(super) fn slice_cells(blocks: &[Block]) -> Vec<(SelectionKey, String, bool)> {
    let mut cells = Vec::new();
    walk_slices(blocks, "", 0, &mut cells);
    cells.into_iter().map(|cell| (cell.key, cell.text, cell.code)).collect()
}

/// Slices `selection` out of already-parsed `blocks`: the shared lookup
/// behind [`Markdown::selected_text`] and [`markdown_selected_text`].
#[cfg_attr(not(test), expect(dead_code))]
fn selected_text_in_blocks(blocks: &[Block], selection: &TextSelection) -> Option<String> {
    let mut found = None;
    walk_units(blocks, "", &mut |key, content| {
        if found.is_none() && key == selection.cell {
            found = Some(match content {
                CellContent::Spans(spans) => spans_text(spans),
                CellContent::Code(code) => code.to_string(),
            });
        }
    });
    let cell = found?;
    clamp_range(selection.range.clone(), &cell).map(|range| cell[range].to_string())
}

/// One selectable cell's content for key lookup.
enum CellContent<'a> {
    #[cfg_attr(not(test), allow(dead_code))]
    Spans(&'a [Span]),
    #[cfg_attr(not(test), allow(dead_code))]
    Code(&'a str),
}

/// Walks `blocks` in render order, calling `f` per selectable cell with its
/// key. The traversal mirrors [`render_block`] (including quote prefixes), so
/// the keys found here are the keys cells paint with.
fn walk_units<'a>(
    blocks: &'a [Block],
    prefix: &str,
    f: &mut impl FnMut(SelectionKey, CellContent<'a>),
) {
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Paragraph(spans) => {
                f(
                    SelectionKey::paragraph(prefix, index),
                    CellContent::Spans(spans),
                );
            }
            Block::Heading { spans, .. } => {
                f(
                    SelectionKey::heading(prefix, index),
                    CellContent::Spans(spans),
                );
            }
            Block::BulletList(items) | Block::OrderedList { items, .. } => {
                let ordered = matches!(block, Block::OrderedList { .. });
                for (n, item) in items.iter().enumerate() {
                    f(
                        SelectionKey::list_item(prefix, index, ordered, n),
                        CellContent::Spans(&item.spans),
                    );
                }
            }
            Block::CodeBlock { text, .. } => {
                f(SelectionKey::code(prefix, index), CellContent::Code(text));
            }
            Block::Table { header, rows, .. } => {
                for (n, cell) in header.iter().enumerate() {
                    f(
                        SelectionKey::table_cell(prefix, index, None, n),
                        CellContent::Spans(cell),
                    );
                }
                for (r, row) in rows.iter().enumerate() {
                    for (n, cell) in row.iter().enumerate() {
                        f(
                            SelectionKey::table_cell(prefix, index, Some(r), n),
                            CellContent::Spans(cell),
                        );
                    }
                }
            }
            Block::Quote(inner) => {
                walk_units(inner, &SelectionKey::quote_prefix(prefix, index), f);
            }
            Block::Rule | Block::Image { .. } => {}
        }
    }
}

/// The selectable cells of `blocks` in render order: the shared lookup
/// behind span highlighting and span copying. Keys only — no shaping — so a
/// render builds this once per frame without layout work.
fn span_order(blocks: &[Block]) -> Vec<SelectionKey> {
    let mut order = Vec::new();
    walk_units(blocks, "", &mut |key, _| order.push(key));
    order
}

/// One selectable cell's copy text with its structure: list items carry their
/// marker (`- ` or `N. `) and quote cells their `>` rail, so a copied span
/// pastes back as the same structure; code cells keep their exact text with
/// no marker at all.
struct SliceCell {
    /// The key the cell paints with.
    key: SelectionKey,
    /// The shaped text: what [`span_runs`] draws, minus styling.
    text: String,
    /// The structural marker prepended on copy, if any.
    marker: Option<String>,
    /// Code keeps its exact bytes; every other cell reads as words.
    code: bool,
    /// The list block this item belongs to, for tight joining; `None` for
    /// every other cell.
    list: Option<usize>,
}

/// Pushes one prose cell with its quote rail, if any.
fn prose_cell(
    out: &mut Vec<SliceCell>,
    key: SelectionKey,
    spans: &[Span],
    quote: usize,
    list: Option<usize>,
    marker: Option<String>,
) {
    let rail = "> ".repeat(quote);
    let marker = match (rail.is_empty(), marker) {
        (true, marker) => marker,
        (false, None) => Some(rail),
        (false, Some(marker)) => Some(rail + &marker),
    };
    out.push(SliceCell {
        key,
        text: spans_text(spans),
        marker,
        code: false,
        list,
    });
}

/// Walks `blocks` in render order, pushing one [`SliceCell`] per selectable
/// cell. The traversal mirrors [`render_block`] (including quote prefixes and
/// list numbering), so the keys found here are the keys cells paint with.
/// `quote` counts enclosing quotes for the `>` rail.
fn walk_slices(blocks: &[Block], prefix: &str, quote: usize, out: &mut Vec<SliceCell>) {
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Paragraph(spans) => {
                prose_cell(out, SelectionKey::paragraph(prefix, index), spans, quote, None, None);
            }
            Block::Heading { spans, .. } => {
                prose_cell(out, SelectionKey::heading(prefix, index), spans, quote, None, None);
            }
            Block::BulletList(items) | Block::OrderedList { items, .. } => {
                let ordered = matches!(block, Block::OrderedList { .. });
                for (n, item) in items.iter().enumerate() {
                    prose_cell(
                        out,
                        SelectionKey::list_item(prefix, index, ordered, n),
                        &item.spans,
                        quote,
                        Some(index),
                        Some(item.copy_marker()),
                    );
                }
            }
            Block::CodeBlock { text, .. } => out.push(SliceCell {
                key: SelectionKey::code(prefix, index),
                text: text.clone(),
                marker: None,
                code: true,
                list: None,
            }),
            Block::Table { header, rows, .. } => {
                for (n, cell) in header.iter().enumerate() {
                    prose_cell(
                        out,
                        SelectionKey::table_cell(prefix, index, None, n),
                        cell,
                        quote,
                        None,
                        None,
                    );
                }
                for (r, row) in rows.iter().enumerate() {
                    for (n, cell) in row.iter().enumerate() {
                        prose_cell(
                            out,
                            SelectionKey::table_cell(prefix, index, Some(r), n),
                            cell,
                            quote,
                            None,
                            None,
                        );
                    }
                }
            }
            Block::Quote(inner) => {
                walk_slices(inner, &SelectionKey::quote_prefix(prefix, index), quote + 1, out);
            }
            Block::Rule | Block::Image { .. } => {}
        }
    }
}

/// Slices `selection` out of already-parsed `blocks`: the shared lookup
/// behind [`Markdown::span_selected_text`] and [`message_selected_text`].
///
/// Cells between the ends copy whole; the ends copy their overlapped slice.
/// Fragments join with a blank line between blocks — the copy reads the way
/// the turn renders — except consecutive items of one list, which join
/// tight so the list pastes back as a list. Wholly selected list items keep
/// their markers (`- `, `N. `) and wholly selected quote cells their `>` rail
/// for the same reason, while partial slices read as plain words exactly like
/// the legacy single-cell copy; code blocks keep their exact bytes, sliced
/// exactly when the span only overlaps part of the block. Empty cells
/// contribute nothing, so they never pile up blank lines. `None` when an
/// endpoint key addresses no cell or nothing remains.
fn selected_span_text(blocks: &[Block], selection: &MessageSelection) -> Option<String> {
    let mut cells = Vec::new();
    walk_slices(blocks, "", 0, &mut cells);
    let position = |key: &SelectionKey| cells.iter().position(|cell| cell.key == *key);
    let anchor_ix = position(&selection.anchor.cell)?;
    let focus_ix = position(&selection.focus.cell)?;
    let (lo_ix, lo_off, hi_ix, hi_off) = if anchor_ix <= focus_ix {
        (
            anchor_ix,
            selection.anchor.offset,
            focus_ix,
            selection.focus.offset,
        )
    } else {
        (
            focus_ix,
            selection.focus.offset,
            anchor_ix,
            selection.anchor.offset,
        )
    };
    let mut out = String::new();
    let mut prev_list: Option<usize> = None;
    for (ix, cell) in cells.iter().enumerate().skip(lo_ix).take(hi_ix - lo_ix + 1) {
        let full = cell.text.as_str();
        let bounds = if ix == lo_ix && ix == hi_ix {
            let (start, end) = if lo_off <= hi_off {
                (lo_off, hi_off)
            } else {
                (hi_off, lo_off)
            };
            start..end
        } else if ix == lo_ix {
            lo_off..full.len()
        } else if ix == hi_ix {
            0..hi_off
        } else {
            0..full.len()
        };
        let Some(slice) = clamp_range(bounds, full) else {
            continue;
        };
        // Markers ride only on wholly selected cells: a partial slice reads
        // exactly like the legacy single-cell copy, while fully covered
        // items keep their structure so the span pastes back as a list.
        let whole = slice.start == 0 && slice.end == full.len();
        let fragment = if cell.code {
            full[slice].to_string()
        } else if whole {
            if let Some(marker) = &cell.marker {
                marker.clone() + &full[slice]
            } else {
                full[slice].to_string()
            }
        } else {
            full[slice].to_string()
        };
        if !out.is_empty() {
            // Consecutive items of one list stay one list; every other
            // boundary is a block boundary, hence a blank line.
            let tight = cell.list.is_some() && prev_list == cell.list;
            out.push_str(if tight { "\n" } else { "\n\n" });
        }
        out.push_str(&fragment);
        prev_list = cell.list;
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Copies the selected text across `selection`'s cells in document order
/// without building a view; see [`Markdown::span_selected_text`] for the
/// joining rules.
/// Blocks do not depend on the render style, so this reads exactly what
/// [`Markdown::span_selected_text`] would return for a view of the same
/// source. Turn views have no span-text method of their own — the app copies
/// through this, or through
/// [`turn_span_selected_text`](super::turn_span_selected_text).
pub(crate) fn message_selected_text(source: &str, selection: &MessageSelection) -> Option<String> {
    selected_span_text(&parsed_blocks(source), selection)
}

/// [`message_selected_text`] for a message known to be `settled`: reads the
/// same settled-aware blocks [`Markdown::settled`] paints. Streaming callers
/// keep [`message_selected_text`].
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn message_selected_text_settled(
    source: &str,
    selection: &MessageSelection,
    settled: bool,
) -> Option<String> {
    selected_span_text(&blocks_for(source, settled), selection)
}

/// Copies the selected text across `selection`'s cells without building a
/// view: the same lookup [`Markdown::span_selected_text`] uses, for callers
/// that hold the source but never built the view.
#[expect(dead_code)]
pub(crate) fn markdown_span_selected_text(source: &str, selection: &MessageSelection) -> Option<String> {
    message_selected_text(source, selection)
}

/// The span covering a whole message: the first non-empty cell's start to the
/// last non-empty cell's end. `None` for sources with no selectable text.
/// The app drives select-all through this; the keybinding stays with the app.
pub fn message_select_all(source: &str) -> Option<MessageSelection> {
    message_select_all_settled(source, false)
}

/// [`message_select_all`] for a message known to be `settled`: covers the
/// drawn `json` code cell when the whole message is JSON.
pub(crate) fn message_select_all_settled(source: &str, settled: bool) -> Option<MessageSelection> {
    let mut cells = Vec::new();
    walk_slices(&blocks_for(source, settled), "", 0, &mut cells);
    let first = cells.iter().find(|cell| !cell.text.is_empty())?;
    let last = cells.iter().rfind(|cell| !cell.text.is_empty())?;
    MessageSelection::new(
        SelectionEndpoint {
            cell: first.key.clone(),
            offset: 0,
        },
        SelectionEndpoint {
            cell: last.key.clone(),
            offset: last.text.len(),
        },
    )
}

/// `message_selected_text` for a document view
/// (`Markdown::commonmark_breaks`, the file preview's
/// [`markdown_view`](crate::workbench::markdown_view)): reads the blocks it
/// paints, where a soft break is a space.
pub fn document_selected_text(source: &str, selection: &MessageSelection) -> Option<String> {
    selected_span_text(&document_blocks(source), selection)
}

/// The selection over the first place `words` are drawn inside one cell of
/// a document view of `source`, as a drag across them would hold; `None`
/// when no cell draws them (harness probe steps select by words).
pub fn document_find_selection(source: &str, words: &str) -> Option<MessageSelection> {
    if words.is_empty() {
        return None;
    }
    let mut cells = Vec::new();
    walk_slices(&document_blocks(source), "", 0, &mut cells);
    cells.into_iter().find_map(|cell| {
        let start = cell.text.find(words)?;
        MessageSelection::new(
            SelectionEndpoint { cell: cell.key.clone(), offset: start },
            SelectionEndpoint { cell: cell.key, offset: start + words.len() },
        )
    })
}

/// The top-level block a cell key belongs to: `p3`, `h2`, `o4-1`, `code6`,
/// `t7-h0` and `q8-p0` all name their block's index in the view.
fn key_block(key: &SelectionKey) -> Option<usize> {
    let s = key.as_str();
    let digits = s.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    digits[..end].parse().ok()
}

/// The row of its block a cell key names: a list's item (`b2-1`, `o4-0`), or
/// a table's row with the header first (`t7-h0` is 0, `t7-2-1` is 3). `None`
/// for every other key.
fn key_row(key: &SelectionKey) -> Option<usize> {
    let (block, rest) = key.as_str().split_once('-')?;
    let row = rest.split('-').next()?;
    match block.as_bytes().first()? {
        b'b' | b'o' => row.parse().ok(),
        b't' if row.starts_with('h') => Some(0),
        b't' => row.parse::<usize>().ok().map(|row| row + 1),
        _ => None,
    }
}

/// Where a block a document view paints is in its source: its byte range,
/// and each list item's or table row's own (header first; none for another
/// block). An item's range stops where its sub-list starts, whose items have
/// theirs.
#[derive(Clone)]
struct BlockSource {
    range: Range<usize>,
    rows: Vec<Range<usize>>,
}

/// The source of each block a document view paints, in block order: every
/// top-level element of the parse gives its range to each block it produces
/// (a paragraph split by an image gives two blocks one range). A settled
/// whole-JSON source is one block over the whole text.
fn document_block_sources(source: &str) -> Vec<BlockSource> {
    if aui_protocol::json::pretty_json_document(source).is_some() {
        return vec![BlockSource { range: 0..source.len(), rows: Vec::new() }];
    }
    // A list's range, and its last item's, run over the blank lines after.
    let trimmed = |range: Range<usize>| {
        let mut end = range.end;
        while end > range.start && source.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        range.start..end
    };
    let body = front_matter_end(source);
    let (events, ranges): (Vec<Event>, Vec<Range<usize>>) = Parser::new_ext(&source[body..], parser_options())
        .into_offset_iter()
        .map(|(event, range)| (event, range.start + body..range.end + body))
        .map(|(event, range)| match event {
            Event::SoftBreak => (Event::Text(" ".into()), range),
            other => (other, range),
        })
        .unzip();
    let mut out = Vec::new();
    let mut at = 0;
    while at < events.len() {
        // One top-level element: a start through its matching end, or a
        // single event (a rule, stray inline text).
        let start = at;
        let mut depth = 0usize;
        loop {
            match &events[at] {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth = depth.saturating_sub(1),
                _ => {}
            }
            at += 1;
            if depth == 0 || at >= events.len() {
                break;
            }
        }
        let mut pos = 0;
        let blocks = blocks_until(&events[start..at], &mut pos, None, 0);
        let range = trimmed(ranges[start].start..ranges[at - 1].end.max(ranges[start].end));
        let mut rows: Vec<Range<usize>> = Vec::new();
        for (event, row) in events[start..at].iter().zip(&ranges[start..at]) {
            match event {
                Event::Start(Tag::Item) => {
                    if let Some(outer) = rows.last_mut() {
                        outer.end = outer.end.min(row.start);
                    }
                    rows.push(row.clone());
                }
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(row.clone()),
                _ => {}
            }
        }
        for block in &blocks {
            let drawn = match block {
                Block::BulletList(items) | Block::OrderedList { items, .. } => items.len(),
                Block::Table { rows, .. } => rows.len() + 1,
                _ => 0,
            };
            // An item that draws nothing is left out of the view: without
            // a row for each range, the block answers as a whole.
            let rows = if drawn == rows.len() { rows.iter().cloned().map(trimmed).collect() } else { Vec::new() };
            out.push(BlockSource { range: range.clone(), rows });
        }
    }
    out
}

/// The source lines (1-based, inclusive) of the blocks `selection` touches
/// in a document view of `source`. This uses block granularity, where
/// a list item and a table row are blocks of their own: a word
/// picked in a paragraph names the paragraph's lines, one picked in an item
/// the item's. `None` when a key no longer names a block of this source.
pub fn document_source_lines(source: &str, selection: &MessageSelection) -> Option<(usize, usize)> {
    let blocks = document_block_sources(source);
    let of = |key: &SelectionKey| {
        let block = blocks.get(key_block(key)?)?;
        Some(key_row(key).and_then(|row| block.rows.get(row)).unwrap_or(&block.range).clone())
    };
    let (a, b) = (of(&selection.anchor.cell)?, of(&selection.focus.cell)?);
    let (start, end) = (a.start.min(b.start), a.end.max(b.end));
    let line_of = |byte: usize| source[..byte.min(source.len())].matches('\n').count() + 1;
    let last = line_of(end.saturating_sub(1).max(start));
    Some((line_of(start), last))
}

impl RenderOnce for Markdown {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.aui().colors;
        // Settled whole-JSON messages paint one `json` code block; streaming
        // messages always paint plain markdown (see `Markdown::settled`).
        let mut blocks = self.view_blocks();
        if let Some(probe) = &self.code_links {
            if let Some(linked) = probe_code_links(&blocks, probe) {
                blocks = Arc::new(linked);
            }
        }
        // Span mode is on when the app holds a span or listens for span
        // events; the order walk is keys only (no shaping), so this adds no
        // layout work beyond what the legacy path already does per frame.
        let span = (self.span.is_some() || self.on_span.is_some()).then(|| SpanCtx {
            order: Rc::new(span_order(&blocks)),
            current: self.span.clone(),
            on_event: self.on_span.clone(),
        });
        let sel = SelCtx {
            link_ink: palette.accent,
            image_root: self.image_root.clone(),
            selection: self.selection.clone(),
            on_change: self.on_selection_change.clone(),
            on_link: self.on_link.clone(),
            color: palette.selection.alpha(palette.selection.a * self.selection_strength.clamp(0.0, 1.0)),
            prefix: String::new(),
            span,
            find: self.find.clone().map(|marks| (marks, super::find::find_mark_colors(&palette))),
        };
        let mut fence = FenceCtx {
            on_action: self.on_code_action.clone(),
            next: 0,
        };
        v_flex()
            .id(self.id.clone())
            .w_full()
            .ui(self.style.role, cx)
            .text_color(self.style.ink)
            .children(render_blocks(
                &self.id,
                &blocks,
                &self.style,
                &palette,
                &sel,
                &mut fence,
                cx,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> ProseStyle {
        ProseStyle {
            ink: gpui::black(),
            code_ink: gpui::red(),
            code_bg: gpui::white(),
            role: TextRole::Body,
            paragraph_gap: 10.0,
        }
    }

    /// A-003: a bare file name or a path with spaces is a candidate; a
    /// word, a slash command, a version or a URL is not.
    #[test]
    fn file_names_in_code_are_link_candidates() {
        for yes in ["tally-explainer.html", "report.md", "main.rs:42", "docs/My Notes.md", "Cargo.toml"] {
            assert!(code_file_candidate(yes), "{yes}");
        }
        for no in ["cargo test", "v1.2", "1.5", "/status", "https://a.b/c.html", "a/b.rs", ".env", "file.", "my notes.md", "-o.txt", "x.unknownext"] {
            assert!(!code_file_candidate(no), "{no}");
        }
    }

    /// Only spans the probe resolves become links; the text is unchanged.
    #[test]
    fn the_probe_decides_which_candidates_link() {
        let blocks = parse_markdown("File: `tally-explainer.html` and `missing.html`, run `cargo test`.");
        let probe: CodeLinkProbe = Rc::new(|code: &str| (code == "tally-explainer.html").then(|| "out/tally-explainer.html".to_owned()));
        let linked = probe_code_links(&blocks, &probe).expect("one span links");
        let Block::Paragraph(spans) = &linked[0] else { panic!("a paragraph") };
        assert!(spans.contains(&Span::CodeLink { code: "tally-explainer.html".into(), target: LinkTarget::Path("out/tally-explainer.html".into()) }));
        assert!(spans.contains(&Span::Code("missing.html".into())), "an unresolved name stays code");
        assert!(spans.contains(&Span::Code("cargo test".into())));
        let none: CodeLinkProbe = Rc::new(|_: &str| None);
        assert!(probe_code_links(&blocks, &none).is_none(), "nothing resolved: the shared blocks stay");
    }

    #[test]
    fn headings_become_leveled_blocks() {
        let blocks = parse_markdown("# Title\n\n## Section\n\nText");
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(&blocks[1], Block::Heading { level: 2, .. }));
        assert!(matches!(&blocks[2], Block::Paragraph(_)));
        let Block::Heading { level, spans } = &blocks[1] else {
            panic!("expected a heading")
        };
        assert_eq!(*level, 2);
        assert_eq!(spans, &vec![Span::Text("Section".into())]);
    }

    #[test]
    fn a_column_asks_for_its_longest_cell() {
        let blocks = parse_markdown("| Row | What is wrong |\n|--:|---|\n| 44 | Phone 98765 has only five digits. Confirm the full number with the dealer before the next order. |\n");
        let Block::Table { header, rows, .. } = &blocks[0] else { panic!("a table") };
        let widths = column_widths(header, rows, 15.0);
        assert!(widths[0] < TABLE_MIN_COL, "a row number keeps to itself: {widths:?}");
        assert_eq!(widths[1], TABLE_MAX_COL);
    }

    #[test]
    fn a_column_is_never_narrower_than_its_longest_word() {
        let blocks = parse_markdown("| Product | Cheapest paid plan | Adds |\n|---|---|---|\n| Todoist | Pro | 300 personal projects, **unlimited** reminders |\n| b | 0123456789012345678901234567890123456789 | c |\n");
        let Block::Table { header, rows, .. } = &blocks[0] else { panic!("a table") };
        let floors = column_floors(header, &rows[..1], 15.0);
        assert!(floors[0] > 90.0 && floors[0] < TABLE_MIN_COL, "{floors:?}");
        assert!(floors[1] > 100.0 && floors[1] < TABLE_MIN_COL, "its heading may wrap, not break: {floors:?}");
        assert_eq!(floors[2], TABLE_MIN_COL);
        assert_eq!(column_floors(header, rows, 15.0)[1], TABLE_MAX_WORD);
        let widths = column_widths(header, rows, 15.0);
        assert!(widths.iter().zip(column_floors(header, rows, 15.0)).all(|(width, floor)| *width >= floor));
    }

    #[test]
    fn tables_carry_header_rows_and_alignment() {
        let blocks =
            parse_markdown("| a | b | c |\n| :-- | :-: | --: |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |");
        assert_eq!(blocks.len(), 1);
        let Block::Table {
            header,
            rows,
            align,
        } = &blocks[0]
        else {
            panic!("expected a table")
        };
        assert_eq!(header.len(), 3);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 3);
        assert_eq!(
            align,
            &vec![TableAlign::Left, TableAlign::Center, TableAlign::Right]
        );
        assert_eq!(header[0], vec![Span::Text("a".into())]);
    }

    /// a single newline inside an answer paragraph is
    /// a line break — the limerick keeps its five lines.
    #[test]
    fn a_single_newline_is_a_line_break() {
        let text = |blocks: &[Block]| match blocks {
            [Block::Paragraph(spans)] => spans_text(spans),
            other => panic!("expected one paragraph, got {other:?}"),
        };
        let blocks = parse_markdown("There once was a cat\nwho wrote code\nall day");
        assert_eq!(text(&blocks), "There once was a cat\nwho wrote code\nall day");
        // A document (the file preview) keeps CommonMark's joining space.
        assert_eq!(text(&parse_markdown_document("A hard-wrapped\nparagraph.")), "A hard-wrapped paragraph.");
        // Copy reads the same line break the view draws.
        let src = "line one\nline two";
        let all = message_select_all(src).expect("a cell");
        assert_eq!(message_selected_text(src, &all).as_deref(), Some("line one\nline two"));
    }

    fn list_shape(blocks: &[Block]) -> Vec<(u8, String, String)> {
        let items = match &blocks[0] {
            Block::BulletList(items) | Block::OrderedList { items, .. } => items,
            other => panic!("expected a list, got {other:?}"),
        };
        items.iter().map(|item| (item.depth, item.marker_text(), spans_text(&item.spans))).collect()
    }

    /// Codex's bullet answer with a 2-space sub-list
    /// draws the sub-items nested under their parent, never run into its
    /// line ("**Introduction**Streets are …").
    #[test]
    fn a_two_space_sub_list_draws_nested() {
        let blocks = parse_markdown("- **Introduction**\n  - Streets are busy\n  - Cars honk\n- **Body**\n  - More");
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(
            list_shape(&blocks),
            vec![
                (0, "•".into(), "Introduction".into()),
                (1, "◦".into(), "Streets are busy".into()),
                (1, "◦".into(), "Cars honk".into()),
                (0, "•".into(), "Body".into()),
                (1, "◦".into(), "More".into()),
            ]
        );
    }

    /// A 4-space sub-list under a numbered item nests too, and keeps its own
    /// kind of marker; the parent's numbering carries on after it.
    #[test]
    fn a_four_space_sub_list_draws_nested_with_its_own_markers() {
        let blocks = parse_markdown("1. First\n    - a\n        1. deep\n2. Second\n\n    tail words");
        assert_eq!(
            list_shape(&blocks),
            vec![
                (0, "1.".into(), "First".into()),
                (1, "◦".into(), "a".into()),
                (2, "1.".into(), "deep".into()),
                (0, "2.".into(), "Second tail words".into()),
            ]
        );
        // Copy writes the nesting back as indentation.
        let all = message_select_all("- a\n  - b").expect("cells");
        assert_eq!(message_selected_text("- a\n  - b", &all).as_deref(), Some("- a\n  - b"));
    }

    #[test]
    fn an_unclosed_fence_is_an_in_progress_code_block() {
        let blocks = parse_markdown("```rs\nlet x = 1;\n");
        assert_eq!(blocks.len(), 1);
        let Block::CodeBlock { lang, text } = &blocks[0] else {
            panic!("expected a code block, got {blocks:?}")
        };
        assert_eq!(lang, &Some("rs".to_string()));
        assert!(text.contains("let x = 1;"), "unexpected code: {text:?}");
        // No stray paragraph keeps the fence text.
        assert!(!blocks
            .iter()
            .any(|block| matches!(block, Block::Paragraph(_))));
    }

    #[test]
    fn links_cover_explicit_bare_and_path_shapes() {
        let blocks = parse_markdown(
            "[Docs](https://example.com) and https://example.org/x plus crates/aui/src/lib.rs:12",
        );
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("expected a paragraph")
        };
        let targets: Vec<&LinkTarget> = spans
            .iter()
            .filter_map(|span| match span {
                Span::Link { target, .. } => Some(target),
                _ => None,
            })
            .collect();
        assert_eq!(
            targets,
            vec![
                &LinkTarget::Url("https://example.com".into()),
                &LinkTarget::Url("https://example.org/x".into()),
                &LinkTarget::Path("crates/aui/src/lib.rs:12".into()),
            ]
        );
    }

    /// Live 2026-12-03: Muse's links to files in a worktree stood as raw
    /// text, because the worktree's path has a space in it.
    #[test]
    fn a_link_to_a_path_with_spaces_is_a_link() {
        let path = "/Users/me/Library/Application Support/baaz/worktrees/s-1/src/main.ts";
        let link = |label: &str, dest: &str| Span::Link { label: label.into(), target: LinkTarget::Path(dest.into()) };
        for label in ["src/main.ts", "`src/main.ts`"] {
            let blocks = parse_markdown(&format!("- See [{label}]({path}:12): the new button."));
            let Block::BulletList(items) = &blocks[0] else { panic!("{blocks:?}") };
            assert!(items[0].spans.contains(&link("src/main.ts", &format!("{path}:12"))), "{:?}", items[0].spans);
            assert_eq!(spans_text(&items[0].spans), "See src/main.ts: the new button.");
        }
        let blocks = parse_markdown("[a](/x y/(1) b.ts) and [b](/x y/c.ts)");
        assert!(matches!(&blocks[0], Block::Paragraph(spans) if spans.contains(&link("a", "/x y/(1) b.ts")) && spans.contains(&link("b", "/x y/c.ts"))), "{blocks:?}");
        for plain in ["an array [a](b c) call", "[x] (/a b/c.ts)", "[a](/a b", "a [list] of things"] {
            let blocks = parse_markdown(plain);
            assert!(matches!(&blocks[0], Block::Paragraph(spans) if spans_text(spans) == plain), "{blocks:?}");
        }
    }

    #[test]
    fn relative_explicit_links_are_paths() {
        let blocks = parse_markdown("[turns](crates/aui/src/transcript/turns.rs)");
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("expected a paragraph")
        };
        assert_eq!(
            spans,
            &vec![Span::Link {
                label: "turns".into(),
                target: LinkTarget::Path("crates/aui/src/transcript/turns.rs".into()),
            }]
        );
    }

    #[test]
    /// Owner 2026-10-21: "Created `/Users/…/kitchen-sink.html`" was dead
    /// text. A code span that is wholly a path or URL links; code that only
    /// contains one, or a slash command, stays code.
    fn code_spans_link_when_they_are_a_path_or_url() {
        let target = |md: &str| {
            let blocks = parse_markdown(md);
            let Block::Paragraph(spans) = &blocks[0] else {
                panic!("expected a paragraph")
            };
            spans.iter().find_map(|span| match span {
                Span::CodeLink { target, .. } => Some(target.clone()),
                _ => None,
            })
        };
        let path = |p: &str| Some(LinkTarget::Path(p.into()));
        assert_eq!(target("Created `/Users/me/Sandbox/office-samples/kitchen-sink.html` — a page"), path("/Users/me/Sandbox/office-samples/kitchen-sink.html"));
        assert_eq!(target("run `crates/aui/src/lib.rs:12` now"), path("crates/aui/src/lib.rs:12"));
        assert_eq!(target("in `/Users/me/project/src/`"), path("/Users/me/project/src/"));
        assert_eq!(target("see `~/notes/today.md`"), path("~/notes/today.md"));
        assert_eq!(target("at `./docs`"), path("./docs"));
        assert_eq!(target("served on `http://localhost:3000`"), Some(LinkTarget::Url("http://localhost:3000".into())));
        assert_eq!(target("the report `docs/report.pdf`"), path("docs/report.pdf"));
        for code in ["`open kitchen-sink.html`", "`/compact`", "`/`", "`kitchen-sink.html`", "`a / b`", "`https://`", "`fn main()`"] {
            assert_eq!(target(code), None, "{code} stays code");
        }
        let blocks = parse_markdown("run `crates/aui/src/lib.rs:12` now");
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("expected a paragraph")
        };
        assert!(spans.contains(&Span::CodeLink { code: "crates/aui/src/lib.rs:12".into(), target: LinkTarget::Path("crates/aui/src/lib.rs:12".into()) }));
    }

    /// Harness a note's fields at the top of the file are not
    /// its text, and the lines after them keep their numbers.
    #[test]
    fn a_documents_front_matter_is_not_drawn() {
        let note = "---\nname: plan\nmetadata:\n  type: project\n---\n\n# Plan\n\nText.\n";
        assert!(matches!(&parse_markdown_document(note)[..], [Block::Heading { level: 1, .. }, Block::Paragraph(_)]));
        let sources = document_block_sources(note);
        assert_eq!(&note[sources[0].range.clone()], "# Plan");
        assert_eq!(front_matter_end("---\nOne: a sentence\nand another line\n---\n"), 0, "prose between rules stays");
        assert_eq!(front_matter_end("---\n\n---\n"), 0);
        assert_eq!(front_matter_end("---\nname: never closed\n"), 0);
    }

    #[test]
    fn emphasis_and_strikethrough_parse() {
        let blocks = parse_markdown("*italic* **bold** ~struck~");
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("expected a paragraph")
        };
        assert!(spans.contains(&Span::Italic("italic".into())));
        assert!(spans.contains(&Span::Bold("bold".into())));
        assert!(spans.contains(&Span::Strikethrough("struck".into())));
    }

    #[test]
    fn link_ranges_cover_exactly_their_labels() {
        let spans = vec![
            Span::Text("see ".into()),
            Span::Link {
                label: "docs".into(),
                target: LinkTarget::Url("https://example.com".into()),
            },
            Span::Text(" now".into()),
        ];
        let (text, runs, links) = span_runs(&spans, &style(), gpui::red());
        assert_eq!(text, "see docs now");
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), text.len());
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].range, 4..8);
        assert_eq!(&text[links[0].range.clone()], "docs");
    }

    #[test]
    fn memoised_parses_share_one_allocation() {
        let style = style();
        let first = parsed_markdown("# Hi\n\nSome text.", &style);
        let second = parsed_markdown("# Hi\n\nSome text.", &style);
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn the_style_is_not_part_of_the_memo_key() {
        // Blocks carry no colours, so a theme switch must not re-parse.
        let mut other = style();
        other.ink = gpui::white();
        other.role = TextRole::Read;
        let first = parsed_markdown("# Theme\n\nSwitch.", &style());
        let second = parsed_markdown("# Theme\n\nSwitch.", &other);
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn the_copy_path_reads_the_same_blocks_as_a_view() {
        let source = "One `two` three.\n\n- bullet";
        let selection = TextSelection {
            cell: SelectionKey::paragraph("", 0),
            range: 0..7,
        };
        assert_eq!(
            markdown_selected_text(source, &selection),
            markdown("copy-path", source, style()).selected_text(&selection),
        );
    }

    #[test]
    fn selected_text_reads_code_and_link_labels_as_plain_words() {
        let doc = markdown(
            "sel-test",
            "Tightened `validateAddress` — see the [turns card](transcript/turns) for context.",
            style(),
        );
        let cell = SelectionKey::paragraph("", 0);
        let whole = doc
            .selected_text(&TextSelection {
                cell: cell.clone(),
                range: 0..1000,
            })
            .expect("a paragraph range selects");
        assert_eq!(
            whole,
            "Tightened validateAddress — see the turns card for context."
        );
        // Sub-ranges address the shaped text: the code span…
        // ("Tightened " is 10 bytes, "validateAddress" 15).
        let code = doc
            .selected_text(&TextSelection {
                cell: cell.clone(),
                range: 10..25,
            })
            .expect("code span selects");
        assert_eq!(code, "validateAddress");
        // …and the link label, without its destination.
        let label = whole.find("turns card").expect("label is drawn");
        let link = doc
            .selected_text(&TextSelection {
                cell: cell.clone(),
                range: label..label + "turns card".len(),
            })
            .expect("link label selects");
        assert_eq!(link, "turns card");
        // Unknown keys and empty ranges select nothing.
        assert!(
            doc.selected_text(&TextSelection {
                cell: SelectionKey::paragraph("", 9),
                range: 0..4,
            })
            .is_none()
        );
        assert!(
            doc.selected_text(&TextSelection {
                cell,
                range: 4..4,
            })
            .is_none()
        );
    }

    #[test]
    fn selected_text_covers_quotes_tables_and_code() {
        let doc = markdown(
            "sel-cells",
            "> Quoted words\n\n| a | b |\n| -- | -- |\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```\n",
            style(),
        );
        let quote = doc
            .selected_text(&TextSelection {
                cell: SelectionKey::paragraph(&SelectionKey::quote_prefix("", 0), 0),
                range: 0..6,
            })
            .expect("quoted cells scope under the quote prefix");
        assert_eq!(quote, "Quoted");
        let cell = doc
            .selected_text(&TextSelection {
                cell: SelectionKey::table_cell("", 1, Some(0), 1),
                range: 0..8,
            })
            .expect("table body cells select");
        assert_eq!(cell, "2");
        let code = doc
            .selected_text(&TextSelection {
                cell: SelectionKey::code("", 2),
                range: 0..10,
            })
            .expect("fenced blocks select over the whole block text");
        assert_eq!(code, "let x = 1;");
    }

    fn span_of(
        anchor: (SelectionKey, usize),
        focus: (SelectionKey, usize),
    ) -> MessageSelection {
        MessageSelection {
            anchor: SelectionEndpoint {
                cell: anchor.0,
                offset: anchor.1,
            },
            focus: SelectionEndpoint {
                cell: focus.0,
                offset: focus.1,
            },
        }
    }

    const SPAN_SOURCE: &str =
        "First paragraph here.\n\n- alpha\n- beta\n\n```rust\nlet x = 1;\nlet y = 2;\n```\n";

    #[test]
    fn spans_copy_paragraphs_lists_and_code_in_order() {
        // "First paragraph here.": offset 6 skips "First ".
        let selection = span_of(
            (SelectionKey::paragraph("", 0), 6),
            (SelectionKey::code("", 2), 9),
        );
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &selection).as_deref(),
            Some("paragraph here.\n\n- alpha\n- beta\n\nlet x = 1")
        );
        // The view entry point reads the same blocks.
        assert_eq!(
            markdown("span-copy", SPAN_SOURCE, style()).span_selected_text(&selection),
            message_selected_text(SPAN_SOURCE, &selection),
        );
    }

    #[test]
    fn spans_copy_reversed_drags_in_document_order() {
        let selection = span_of(
            (SelectionKey::code("", 2), 9),
            (SelectionKey::paragraph("", 0), 6),
        );
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &selection).as_deref(),
            Some("paragraph here.\n\n- alpha\n- beta\n\nlet x = 1")
        );
    }

    #[test]
    fn spans_cover_a_whole_middle_and_numbered_lists() {
        let source = "Intro words.\n\n1. Patch the path\n2. Run tests\n\nOutro words.\n";
        let selection = span_of(
            (SelectionKey::paragraph("", 0), 6),
            (SelectionKey::paragraph("", 2), 5),
        );
        assert_eq!(
            message_selected_text(source, &selection).as_deref(),
            Some("words.\n\n1. Patch the path\n2. Run tests\n\nOutro")
        );
    }

    #[test]
    fn spans_keep_code_exact_and_skip_empty_cells() {
        // A partial code slice copies bytes, never markers.
        let code_only = span_of(
            (SelectionKey::code("", 2), 4),
            (SelectionKey::code("", 2), 9),
        );
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &code_only).as_deref(),
            Some("x = 1")
        );
        // An empty table cell contributes nothing: no stray blank line.
        let table = "| a | |\n| -- | -- |\n| 1 | 2 |\n";
        let selection = span_of(
            (SelectionKey::table_cell("", 0, None, 0), 0),
            (SelectionKey::table_cell("", 0, None, 1), 4),
        );
        assert_eq!(
            message_selected_text(table, &selection).as_deref(),
            Some("a")
        );
        // Unknown keys and fully out-of-range ends select nothing.
        let unknown = span_of(
            (SelectionKey::paragraph("", 9), 0),
            (SelectionKey::paragraph("", 9), 4),
        );
        assert_eq!(message_selected_text(SPAN_SOURCE, &unknown), None);
        let past_end = span_of(
            (SelectionKey::paragraph("", 0), 60),
            (SelectionKey::code("", 2), 9),
        );
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &past_end).as_deref(),
            Some("- alpha\n- beta\n\nlet x = 1")
        );
    }

    #[test]
    fn single_cell_spans_match_the_legacy_copy() {
        let legacy = TextSelection {
            cell: SelectionKey::list_item("", 1, false, 1),
            range: 1..4,
        };
        let span = MessageSelection::from_single(legacy.clone());
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &span).as_deref(),
            markdown_selected_text(SPAN_SOURCE, &legacy).as_deref(),
        );
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &span).as_deref(),
            Some("eta")
        );
    }

    #[test]
    fn spans_rail_quotes_and_select_all_covers_the_message() {
        let partial = span_of(
            (
                SelectionKey::paragraph(&SelectionKey::quote_prefix("", 0), 0),
                0,
            ),
            (
                SelectionKey::paragraph(&SelectionKey::quote_prefix("", 0), 0),
                4,
            ),
        );
        assert_eq!(
            message_selected_text("> Keep copy.\n", &partial).as_deref(),
            Some("Keep")
        );
        let whole = span_of(
            (
                SelectionKey::paragraph(&SelectionKey::quote_prefix("", 0), 0),
                0,
            ),
            (
                SelectionKey::paragraph(&SelectionKey::quote_prefix("", 0), 0),
                10,
            ),
        );
        assert_eq!(
            message_selected_text("> Keep copy.\n", &whole).as_deref(),
            Some("> Keep copy.")
        );
        let all = message_select_all(SPAN_SOURCE).expect("a message selects all");
        assert_eq!(
            message_selected_text(SPAN_SOURCE, &all).as_deref(),
            Some("First paragraph here.\n\n- alpha\n- beta\n\nlet x = 1;\nlet y = 2;")
        );
        assert_eq!(message_select_all(""), None);
        assert_eq!(message_select_all("---\n"), None);
    }

    #[test]
    fn last_block_runs_follows_text_not_structure() {
        let style = style();
        let (text, _) = last_block_runs("- one\n\nDone `now`", &style, gpui::red())
            .expect("a paragraph is followed");
        assert_eq!(text, "Done now");
        assert!(last_block_runs("intro\n\n- one", &style, gpui::red()).is_none());
        assert!(last_block_runs("- one\n- two", &style, gpui::red()).is_none());
        assert!(last_block_runs("```rs\nlet x = 1;\n", &style, gpui::red()).is_none());
    }

    #[test]
    fn the_second_fence_reports_its_own_language_and_code() {
        let source = "First:\n\n```sh\necho one\n```\n\nSecond:\n\n```python\nprint('two')\n```\n\nThird:\n\n```\nplain three\n```\n";
        let fences = markdown_fences(source);
        assert_eq!(fences.len(), 3);
        assert_eq!(
            fences[1],
            MarkdownFence {
                index: 1,
                language: Some("python".to_string()),
                code: "print('two')".to_string(),
            }
        );
    }

    #[test]
    fn tables_lists_and_inline_code_do_not_shift_fence_indices() {
        let source = "| a |\n| - |\n| 1 |\n\n- item one\n- item two\n\nUse `inline` here.\n\n```rs\nlet first = 1;\n```\n\n1. ordered\n2. items\n\n```sh\necho second\n```\n";
        let fences = markdown_fences(source);
        assert_eq!(fences.len(), 2);
        assert_eq!(fences[0].index, 0);
        assert_eq!(fences[0].language.as_deref(), Some("rs"));
        assert!(fences[0].code.contains("let first = 1;"));
        assert_eq!(fences[1].index, 1);
        assert_eq!(fences[1].language.as_deref(), Some("sh"));
        assert!(fences[1].code.contains("echo second"));
    }

    #[test]
    fn settled_whole_json_object_becomes_one_json_code_block() {
        let blocks = parse_markdown_settled(r#"{"b":1,"a":[1,2]}"#, true);
        assert_eq!(blocks.len(), 1, "one block, not a paragraph: {blocks:?}");
        let Block::CodeBlock { lang, text } = &blocks[0] else {
            panic!("expected a code block, got {blocks:?}")
        };
        assert_eq!(lang, &Some("json".to_string()));
        assert_eq!(text, "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2\n  ]\n}");
    }

    #[test]
    fn unsettled_or_partial_json_stays_prose() {
        // Streaming: the same bytes as a paragraph, never a flip-flopping
        // code block.
        let streaming = parse_markdown_settled(r#"{"b":1,"a":[1,2]}"#, false);
        assert!(streaming.iter().all(|b| !matches!(b, Block::CodeBlock { .. })));
        assert_eq!(parse_markdown(r#"{"b":1,"a":[1,2]}"#), streaming);
        // Partial JSON is not valid JSON: settled but still prose.
        let partial = parse_markdown_settled(r#"{"a":1"#, true);
        assert!(partial.iter().all(|b| !matches!(b, Block::CodeBlock { .. })));
        // Bare values are never documents.
        for bare in ["42", "\"hi\"", "null", "true"] {
            let blocks = parse_markdown_settled(bare, true);
            assert!(
                blocks.iter().all(|b| !matches!(b, Block::CodeBlock { .. })),
                "bare {bare:?} became code: {blocks:?}"
            );
        }
        // Arrays count; surrounding whitespace is trimmed, not kept.
        let blocks = parse_markdown_settled("  [1, 2]\n", true);
        let Block::CodeBlock { lang, text } = &blocks[0] else {
            panic!("expected a code block, got {blocks:?}")
        };
        assert_eq!(lang, &Some("json".to_string()));
        assert_eq!(text, "[\n  1,\n  2\n]");
    }

    #[test]
    fn settled_json_copy_and_select_all_address_the_drawn_code() {
        let source = r#"{"b":1}"#;
        let pretty = "{\n  \"b\": 1\n}";
        // Select-all covers the code cell with the pretty text's length.
        let all = message_select_all_settled(source, true).expect("a span");
        assert_eq!(all.anchor.cell, SelectionKey::code("", 0));
        assert_eq!(all.focus.cell, SelectionKey::code("", 0));
        assert_eq!(all.focus.offset, pretty.len());
        // The whole span copies the pretty document, not the raw source.
        assert_eq!(message_selected_text_settled(source, &all, true).as_deref(), Some(pretty));
        // Single-cell copy agrees too.
        let cell = TextSelection {
            cell: SelectionKey::code("", 0),
            range: 0..pretty.len(),
        };
        assert_eq!(
            markdown_selected_text_settled(source, &cell, true).as_deref(),
            Some(pretty)
        );
        // Fences list the drawn block as fence 0.
        let fences = markdown_fences_settled(source, true);
        assert_eq!(fences.len(), 1);
        assert_eq!(fences[0].language.as_deref(), Some("json"));
        assert_eq!(fences[0].code, pretty);
        // Unsettled views see no code cell at all.
        assert!(markdown_fences_settled(source, false).is_empty());
    }


    /// A selection in a rendered document names the
    /// source lines of the blocks it touches, and its text is what the
    /// document view drew (a soft break reads as a space).
    #[test]
    fn a_document_selection_names_its_blocks_source_lines() {
        use super::{document_selected_text, document_source_lines};
        let source = "# Title\n\nFirst line of a\nwrapped paragraph.\n\n- one\n- two\n\n```rust\nfn a() {}\n```\n\n> quoted\n> words\n";
        let at = |cell: &str, offset: usize| SelectionEndpoint { cell: SelectionKey::new(cell), offset };
        // A word in the paragraph: the paragraph's two lines.
        let word = MessageSelection::new(at("p1", 0), at("p1", 5)).unwrap();
        assert_eq!(document_source_lines(source, &word), Some((3, 4)));
        assert_eq!(document_selected_text(source, &word).as_deref(), Some("First"));
        let whole = MessageSelection::new(at("p1", 0), at("p1", 34)).unwrap();
        assert_eq!(document_selected_text(source, &whole).as_deref(), Some("First line of a wrapped paragraph."));
        // From the heading into the list, dragged backwards.
        let span = MessageSelection::new(at("b2-1", 2), at("h0", 0)).unwrap();
        assert_eq!(document_source_lines(source, &span), Some((1, 7)));
        // One item is its own line; two are theirs.
        let item = MessageSelection::new(at("b2-1", 0), at("b2-1", 3)).unwrap();
        assert_eq!(document_source_lines(source, &item), Some((7, 7)));
        // The code block and the quote.
        let code = MessageSelection::new(at("code3", 0), at("code3", 4)).unwrap();
        assert_eq!(document_source_lines(source, &code), Some((9, 11)));
        let quote = MessageSelection::new(at("q4-p0", 0), at("q4-p0", 3)).unwrap();
        assert_eq!(document_source_lines(source, &quote), Some((13, 14)));
        // A key past the document names nothing.
        let gone = MessageSelection::new(at("p9", 0), at("p9", 1)).unwrap();
        assert_eq!(document_source_lines(source, &gone), None);
    }

    /// harness each list item and each table row is
    /// its own block for the anchor, nested and wrapped ones too.
    #[test]
    fn a_list_item_and_a_table_row_name_their_own_lines() {
        use super::{document_find_selection, document_source_lines};
        let source = "Plan\n\n1. first\n2. second, which\n   wraps\n   - inner one\n   - inner two\n3. third\n\n4. loose\n\n| a | b |\n|---|---|\n| r1 | x |\n| r2 | y |\n";
        let lines = |words: &str| document_source_lines(source, &document_find_selection(source, words).expect(words));
        assert_eq!(lines("first"), Some((3, 3)));
        assert_eq!(lines("which wraps"), Some((4, 5)), "without its sub-list");
        assert_eq!(lines("inner one"), Some((6, 6)));
        assert_eq!(lines("inner two"), Some((7, 7)));
        assert_eq!(lines("third"), Some((8, 8)), "not the blank line after it");
        assert_eq!(lines("loose"), Some((10, 10)));
        assert_eq!(lines("b"), Some((12, 12)), "the header row");
        assert_eq!(lines("r1"), Some((14, 14)));
        assert_eq!(lines("y"), Some((15, 15)));
    }

    /// A-037 in a window: dragging across cells over text with emoji and
    /// curly quotes, while a sibling view shares the held span (a turn whose
    /// text blocks share one turn id — keys repeat, so the span's offsets,
    /// taken from the dragged view, land wherever they land in the
    /// sibling's cells). The sibling is all ’ (three bytes each), so any
    /// offset off a multiple of three falls inside a char. Before the fix
    /// gpui panicked "invalid text run" in `SelectableText::request_layout`.
    mod cross_block_drag {
        use super::super::markdown;
        use super::style;
        use crate::transcript::{message_selected_text, MessageSelection, SpanEvent, SpanSession};
        use gpui::{div, point, prelude::*, px, Context, Modifiers, MouseButton, Window};

        const DRAGGED: &str = "Hi \u{1f44b} there, \u{201c}quoted\u{201d} words.\n\nIt\u{2019}s a reply line \u{1f389} with \u{2019}curly\u{2019} quotes.";
        const SIBLING: &str = "\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\n\n\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}\u{2019}";

        struct Host {
            session: SpanSession,
            held: Option<MessageSelection>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let this = cx.entity().downgrade();
                let dragged = markdown("dragged", DRAGGED, style())
                    .span_selection(self.held.as_ref())
                    .on_span_event(move |event: SpanEvent, _, cx| {
                        let _ = this.update(cx, |host, cx| {
                            host.held = host.session.apply(host.held.take(), &event);
                            cx.notify();
                        });
                    });
                let sibling = markdown("sibling", SIBLING, style()).span_selection(self.held.as_ref());
                div().w(px(420.0)).child(dragged).child(sibling)
            }
        }

        #[gpui::test]
        fn a_cross_block_drag_over_emoji_and_curly_quotes_paints_without_a_panic(cx: &mut gpui::TestAppContext) {
            cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
            let (view, vc) = cx.add_window_view(|_, _| Host { session: SpanSession::default(), held: None });
            vc.run_until_parked();
            // Press near the top-left of the dragged view's first paragraph.
            let mut pressed = None;
            for y in (2..40).step_by(2) {
                let at = point(px(30.0), px(y as f32));
                vc.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
                vc.run_until_parked();
                if view.read_with(vc, |host, _| host.session.is_active()) {
                    pressed = Some(at);
                    break;
                }
                vc.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
                vc.run_until_parked();
            }
            let pressed = pressed.expect("a press lands in the dragged view's first paragraph");
            // Drag down into the second paragraph and across it: every
            // hover re-renders both views with the new span.
            let top = f32::from(pressed.y) as i32;
            let mut crossed = false;
            for y in (top..top + 80).step_by(6) {
                for x in (4..400).step_by(7) {
                    vc.simulate_mouse_move(point(px(x as f32), px(y as f32)), Some(MouseButton::Left), Modifiers::default());
                    vc.run_until_parked();
                    crossed |= view.read_with(vc, |host, _| host.held.as_ref().is_some_and(|s| s.anchor.cell != s.focus.cell));
                }
            }
            assert!(crossed, "the drag crossed into the second paragraph");
            let held = view.read_with(vc, |host, _| host.held.clone()).expect("the drag holds a span");
            let copied = message_selected_text(DRAGGED, &held).expect("the span copies");
            assert!(!copied.is_empty());
        }
    }

    /// A-037, deterministic: a span whose ends were taken from one view,
    /// handed to a sibling whose cells under the same keys hold ’ where the
    /// offsets fall, paints instead of panicking.
    #[gpui::test]
    fn a_span_offset_inside_a_curly_apostrophe_paints(cx: &mut gpui::TestAppContext) {
        use crate::transcript::{MessageSelection, SelectionEndpoint, SelectionKey};
        use gpui::{div, prelude::*, px, Context, Window};
        struct Host(MessageSelection);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .w(px(420.0))
                    .child(markdown("a", "First paragraph.\n\nIt\u{2019}s a reply line.", style()).span_selection(Some(&self.0)))
                    .child(markdown("b", "Other words here.\n\nAnother plain line.", style()).span_selection(Some(&self.0)))
            }
        }
        cx.update(|cx| crate::init(crate::tokens::ThemeKind::Dark, cx));
        // Offsets valid in "b"; in "a", p1 byte 3 is inside ’ (bytes 2..5).
        let span = MessageSelection::new(
            SelectionEndpoint { cell: SelectionKey::paragraph("", 0), offset: 6 },
            SelectionEndpoint { cell: SelectionKey::paragraph("", 1), offset: 3 },
        )
        .expect("two cells");
        let (_view, vc) = cx.add_window_view(move |_, _| Host(span));
        vc.run_until_parked();
    }

    struct Wide(f32);

    impl gpui::Render for Wide {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let ink = cx.aui().colors;
            let table = "| One | Two | Three | Four |\n|---|---|---|---|\n| a long first cell of words | a long second cell of words | a long third cell of words | a long fourth cell of words |";
            div().w(px(self.0)).child(markdown("wide", table, ProseStyle { ink: ink.fg, code_ink: ink.fg, code_bg: ink.surface_3, role: TextRole::Body, paragraph_gap: 10.0 }))
        }
    }

    /// Harness 102 item 24: a table wider than its column says so at the
    /// side it goes on past; one that fits does not.
    #[gpui::test]
    fn a_table_that_goes_on_says_so(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let (host, cx) = cx.add_window_view(|_, _| Wide(1000.0));
        cx.run_until_parked();
        assert!(cx.debug_bounds("table-more").is_none(), "it fits");
        host.update(cx, |host, cx| {
            host.0 = 160.0;
            cx.notify();
        });
        cx.run_until_parked();
        cx.run_until_parked();
        let more = cx.debug_bounds("table-more").expect("the fade");
        assert!((more.right() - px(160.0)).abs() < px(2.0), "{more:?}");
    }
}
