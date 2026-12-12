//! Dots for attention only (harness docs/95 3.2): a dot means *needs you*
//! (warning) and nothing else; running is the spinner. The files that drew
//! status dots for idle, done, failed, provider status, todos, toasts, PRs
//! and terminal tabs draw none.

use std::fs;
use std::path::Path;

const FILES: &[&str] = &[
    "data/dot.rs",
    "screens/sidebar/view.rs",
    "transcript/workers.rs",
    "transcript/goal.rs",
    "transcript/activity.rs",
    "transcript/todo.rs",
    "screens/providers.rs",
    "feedback/chip.rs",
    "feedback/banner.rs",
    "workbench/terminal_dock.rs",
    "workbench/changes.rs",
];

/// A round fill in a status colour: the shape every removed dot had.
const DOT_FILLS: &[&str] = &["success", "danger", "accent", "accent_ring", "ink_4", "fg_muted", "ink"];

fn production(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match text.find("#[cfg(test)]") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

#[test]
fn no_status_dot_but_needs_you() {
    for file in FILES {
        let text: String = production(file).split_whitespace().collect();
        for colour in DOT_FILLS {
            // A done todo is a ticked checkbox (the success fill carries a
            // tick), not a status dot.
            if *file == "transcript/todo.rs" && *colour == "success" {
                continue;
            }
            for owner in ["p", "palette", "colors"] {
                let fill = format!("rounded_full().bg({owner}.{colour})");
                assert!(!text.contains(&fill), "{file} draws a {colour} dot");
            }
        }
        for name in ["BUSY_DOT", "RUN_DOT", "BANNER_DOT", "fndot(self"] {
            assert!(!text.contains(name), "{file} keeps `{name}`");
        }
    }
}

#[test]
fn the_status_dot_draws_only_waiting_and_running() {
    let text = production("data/dot.rs");
    assert!(text.contains("AgentState::Idle | AgentState::Done | AgentState::Failed => holder,"), "idle, done and failed draw an empty holder");
    assert!(text.contains("AgentState::Running => holder.child(crate::data::spinner("), "running draws the spinner");
}
