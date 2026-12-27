//! Tool calls: what ran, how it went, and the payload the card renders.

use serde::{Deserialize, Serialize};

use crate::turn::Turn;

/// One line of terminal output.
///
/// Kept as a plain `String` for now, escape sequences included. When
/// `aui-terminal` lands its parser this becomes a struct of styled spans; the
/// alias exists so callers can name the concept today.
pub type AnsiLine = String;

/// Which tool produced a [`crate::Block::ToolCall`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolKind {
    /// A shell command in the session's PTY.
    Shell,
    /// A file read.
    Read,
    /// An edit to an existing file.
    Edit,
    /// A newly written file.
    Write,
    /// A code search across the worktree.
    Search,
    /// A web search or fetch.
    Web,
    /// A browser action driven through the webview.
    Browser,
    /// A nested agent with its own transcript.
    SubAgent,
    /// A tool exposed by an MCP server.
    Mcp {
        /// MCP server name as configured.
        server: String,
        /// Tool name within that server.
        tool: String,
    },
}

/// Server-authored summary of a patch's size, computed by the provider over
/// the whole stored patch document.
///
/// Unlike [`Diff`], which renders one file's hunks in the card body, these
/// are whole-patch counts available without fetching the patch body (the
/// body is a separate round trip on the patch reference). `files` is a file
/// *count* — the number of file entries in the stored patch — not a line
/// count, and nothing derives these numbers from a rendered [`Diff`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DiffStat {
    /// Total `+`-prefixed lines across all files' hunks.
    pub added: u64,
    /// Total `-`-prefixed lines across all files' hunks.
    pub removed: u64,
    /// File entries in the stored patch document.
    pub files: u64,
}

/// One tool invocation: what ran, how it went, and the payload the card renders.
///
/// The fields are the [`crate::Block::ToolCall`] variant's fields — a lone
/// call and a group entry share this shape — so a group
/// ([`crate::Block::ToolGroup`]) reuses this struct instead of restating them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Stable id, used to address the call in deltas and intents.
    pub id: String,
    /// Which tool ran, which picks the icon and the body shape.
    ///
    /// Serialized as `tool_kind`: the shape's own tag already owns `kind`
    /// wherever it is embedded.
    #[serde(rename = "tool_kind")]
    pub kind: ToolKind,
    /// Header verb, e.g. `"Ran"`, `"Edited"`, `"Searched"`.
    pub verb: String,
    /// Mono header target, e.g. a command or a path.
    pub target: String,
    /// Current status, which drives the glyph and the result pill.
    pub status: ToolStatus,
    /// Duration in milliseconds; `None` while still running.
    pub duration_ms: Option<u64>,
    /// Tool-specific payload.
    pub body: ToolBody,
    /// Server-authored diff summary for edit-family calls: the counts the
    /// provider computed over the whole patch, available without fetching
    /// the patch body. `None` for other tools and for payloads written
    /// before the summary existed; the card then draws no chips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<DiffStat>,
}

impl ToolCall {
    /// Whether this is a search, a comparison or a test that found nothing,
    /// which such a command says by exiting 1: an answer, not a failure. The
    /// last command of the line speaks for it, unless one before it that had
    /// to work (`make && grep x log`) may be what failed. It printed
    /// nothing: a `diff` that found one, and a step that said why it failed,
    /// say so themselves.
    pub fn found_nothing(&self) -> bool {
        let ToolBody::Shell { exit_code: Some(1), output_lines, .. } = &self.body else { return false };
        // An agent's own word on the exit is no output; `grep -c` counts.
        let mut said = output_lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case("exit code 1"));
        let silent = said.all(|line| line == "0");
        silent && self.status == ToolStatus::Error && ends_on_a_search(&self.target)
    }
}

/// Programs that exit 1 to say "no" or "none".
const SEARCHES: [&str; 11] = ["rg", "grep", "egrep", "fgrep", "zgrep", "test", "[", "diff", "cmp", "which", "pgrep"];
/// Programs whose failure would not read as the search's.
const QUIET: [&str; 8] = ["cd", "echo", "printf", "ls", "cat", "pwd", "true", "export"];

fn ends_on_a_search(line: &str) -> bool {
    // Quoted text is an argument: a pattern's `|` or `;` joins nothing.
    let mut bare = String::new();
    let mut quote = None;
    let mut chars = line.trim().chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(open) if c == open => quote = None,
            Some('"') if c == '\\' => drop(chars.next()),
            Some(_) => {}
            None if c == '\\' => {
                chars.next();
            }
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None => bare.push(c),
        }
    }
    if quote.is_some() || bare.contains("pipefail") || bare.contains("set -") {
        return false;
    }
    let bare = bare.replace("2>&1", " ").replace("&>", " ");
    let last = bare.trim_end_matches([';', '\n', ' ']).rsplit([';', '\n']).next().unwrap_or("").replace("||", "\u{0}");
    let last = last.rsplit('\u{0}').next().unwrap_or("");
    let mut steps: Vec<&str> = last.split("&&").collect();
    let search = steps.pop().unwrap_or("").rsplit('|').next().unwrap_or("");
    program(search).is_some_and(|(name, rest)| SEARCHES.contains(&name) || (name == "git" && matches!(rest, Some("grep" | "diff"))))
        && steps.iter().all(|step| step.split('|').next_back().and_then(program).is_some_and(|(name, _)| QUIET.contains(&name) || SEARCHES.contains(&name)))
}

/// The program a simple command runs, past what it sets (`A=1 rg x`), and
/// its first word that is no flag.
fn program(command: &str) -> Option<(&str, Option<&str>)> {
    let mut words = command.split_whitespace().skip_while(|word| word.contains('=') && !word.starts_with('-'));
    let name = words.next()?;
    Some((name.rsplit('/').next().unwrap_or(name), words.find(|word| !word.starts_with('-'))))
}

/// The lifecycle of a tool call, which picks the header glyph and result pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    /// Queued, not started.
    Pending,
    /// Running; the header shows the spinner and a "live" pill.
    Running,
    /// Finished successfully.
    Success,
    /// Finished with an error.
    Error,
    /// Interrupted before it finished.
    Cancelled,
}

/// The tool-specific payload rendered under a tool call's header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolBody {
    /// Terminal output on the terminal ground.
    Shell {
        /// Output lines, oldest first.
        output_lines: Vec<AnsiLine>,
        /// Process exit code; `None` while still running.
        exit_code: Option<i32>,
        /// `true` while output is still arriving, which shows the "live" pill.
        live: bool,
    },
    /// A file read: the header carries the count; opened, the card shows
    /// what was read on the Well.
    Read {
        /// Number of lines read.
        lines: usize,
        /// What the read returned, as the wire showed it (`visibleOutput`),
        /// oldest first. Empty when the provider sent no text: the card is
        /// then a header alone.
        #[serde(default)]
        output_lines: Vec<String>,
    },
    /// A unified diff of an edit or a new file.
    Edit {
        /// The change.
        diff: Diff,
    },
    /// Code-search results.
    Search {
        /// Matching lines, in file order.
        hits: Vec<SearchHit>,
    },
    /// Web results with favicons and domains.
    Web {
        /// The results, ranked.
        results: Vec<WebResult>,
        /// Results beyond the listed ones (`+3 more`).
        #[serde(default)]
        hidden: usize,
    },
    /// One browser action with an optional screenshot tile.
    Browser {
        /// What the agent did, e.g. `"Clicked 'Try free'"`.
        action: String,
        /// Path or data URI of the screenshot thumbnail.
        screenshot: Option<String>,
        /// The last action's caption on the screenshot, e.g. `click “Try free”`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
    /// A nested transcript from a sub-agent.
    SubAgent {
        /// The sub-agent's own turns.
        turns: Vec<Turn>,
    },
    /// A generic MCP call: a definition list of params plus a JSON result.
    Mcp {
        /// Call parameters as name/value pairs, in declaration order.
        params: Vec<(String, String)>,
        /// The raw JSON result, pretty-printed by the renderer.
        result_json: String,
    },
    /// No body; the header is the whole card.
    None,
}

/// One code-search hit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    /// Path relative to the worktree root.
    pub path: String,
    /// 1-based line number.
    pub line: u32,
    /// The matching line, trimmed for display.
    pub snippet: String,
}

/// One web result row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebResult {
    /// Page title.
    pub title: String,
    /// Full URL.
    pub url: String,
    /// Domain shown after the title, e.g. `"wikipedia.org"`.
    pub domain: String,
}

/// A unified diff for one file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    /// Path relative to the worktree root.
    pub path: String,
    /// Hunks, in file order.
    pub hunks: Vec<Hunk>,
    /// Total lines added.
    pub added: u32,
    /// Total lines removed.
    pub removed: u32,
}

/// One `@@` hunk of a [`Diff`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hunk {
    /// The hunk header, e.g. `"@@ -42,5 +42,7 @@ export function applyMigration"`.
    pub header: String,
    /// The rows of the hunk, in order.
    pub lines: Vec<DiffLine>,
}

/// One row of a [`Hunk`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiffLine {
    /// Whether the row is context, an addition or a deletion.
    pub kind: DiffKind,
    /// Line number in the old file; `None` for additions.
    pub old_no: Option<u32>,
    /// Line number in the new file; `None` for deletions.
    pub new_no: Option<u32>,
    /// The line's text, without the leading `+`/`-`.
    pub text: String,
}

/// The three diff row kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// Unchanged.
    Context,
    /// Added in the new file.
    Add,
    /// Removed from the old file.
    Del,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_call() -> ToolCall {
        ToolCall {
            id: "tc1".into(),
            kind: ToolKind::Read,
            verb: "Read".into(),
            target: "src/main.rs".into(),
            status: ToolStatus::Success,
            duration_ms: Some(4),
            body: ToolBody::Read { lines: 12, output_lines: Vec::new() },
            diff_stat: None,
        }
    }

    #[test]
    fn a_search_that_finds_nothing_says_so_by_failing() {
        for line in ["rg -n x src", "cd web && grep -r 'a;b' .", "npm test | grep FAIL", "ls; test -f a.md", "A=1 /usr/bin/grep x y", "git grep x", "git diff --quiet", "rg a || rg b", "rg \"a\\\"|b\" src 2>&1"] {
            assert!(ends_on_a_search(line), "{line}");
        }
        for line in ["npm test", "make && rg x log", "rg x; make", "set -o pipefail; npm test | grep x", "git push", "rg x | xargs rm", "rg 'open", ""] {
            assert!(!ends_on_a_search(line), "{line}");
        }
    }

    #[test]
    fn a_search_that_said_something_found_something() {
        let ran = |target: &str, lines: &[&str]| ToolCall {
            kind: ToolKind::Shell,
            target: target.into(),
            status: ToolStatus::Error,
            body: ToolBody::Shell { output_lines: lines.iter().map(|line| (*line).to_owned()).collect(), exit_code: Some(1), live: false },
            ..read_call()
        };
        assert!(ran("rg x src", &[]).found_nothing());
        assert!(ran("rg x src", &["Exit code 1", ""]).found_nothing());
        assert!(ran("grep -c x a.md", &["0"]).found_nothing());
        assert!(!ran("cd missing && rg x", &["cd: no such file or directory: missing"]).found_nothing(), "the search never ran");
        assert!(!ran("diff a b", &["1c1", "< x", "---", "> y"]).found_nothing(), "they differ");
    }

    #[test]
    fn old_payloads_without_diff_stat_decode_with_none() {
        // Payloads written before the summary existed carry no `diff_stat`
        // key; the rest of the call still decodes unchanged.
        let back: ToolCall = serde_json::from_value(serde_json::json!({
            "id": "tc1",
            "tool_kind": {"kind": "read"},
            "verb": "Read",
            "target": "src/main.rs",
            "status": "success",
            "duration_ms": 4,
            "body": {"kind": "read", "lines": 12},
        }))
        .expect("deserialize");
        assert_eq!(back, read_call());
        assert_eq!(back.diff_stat, None);
    }

    #[test]
    fn diff_stat_round_trips_and_omits_none() {
        let call = ToolCall {
            diff_stat: Some(DiffStat { added: 20, removed: 7, files: 4 }),
            ..read_call()
        };
        let json = serde_json::to_value(&call).expect("serialize");
        assert_eq!(json["diff_stat"]["added"], 20);
        assert_eq!(json["diff_stat"]["removed"], 7);
        assert_eq!(json["diff_stat"]["files"], 4);
        let back: ToolCall = serde_json::from_value(json).expect("deserialize");
        assert_eq!(back, call);

        // `None` stays off the wire, so old consumers see the old shape.
        let plain = read_call();
        let json = serde_json::to_value(&plain).expect("serialize");
        assert!(json.get("diff_stat").is_none());
        let back: ToolCall = serde_json::from_value(json).expect("deserialize");
        assert_eq!(back.diff_stat, None);
    }
}
