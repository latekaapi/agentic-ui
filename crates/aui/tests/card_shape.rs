//! One card shape (harness docs/95 3.1): every transcript card draws its
//! frame through `transcript::card` — `card_frame`, `card_shell` or
//! `transcript_card` — and none keeps a frame of its own (a `flat_block`
//! surface, a 26 px glyph tile).

use std::fs;
use std::path::Path;

/// The cards the plan names, by file: each must draw through the one shape.
const CARDS: &[&str] = &["approval.rs", "question.rs", "plan.rs", "status.rs", "handoff.rs", "item.rs", "tool_card.rs", "tool_group.rs", "workers.rs", "goal.rs", "todo.rs", "activity.rs"];

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/transcript").join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // Production code only: tests may build anything.
    match text.find("#[cfg(test)]") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

#[test]
fn every_card_draws_through_the_one_card_shape() {
    for file in CARDS {
        let text = source(file);
        assert!(
            ["card_frame(", "card_shell(", "transcript_card("].iter().any(|f| text.contains(f)),
            "{file} draws no card through transcript::card"
        );
    }
}

#[test]
fn no_card_keeps_a_frame_or_a_tile_of_its_own() {
    for file in CARDS {
        let text = source(file);
        assert!(!text.contains("flat_block("), "{file} draws its own card surface with flat_block");
        assert!(!text.contains("const TILE"), "{file} keeps a glyph tile");
    }
}
