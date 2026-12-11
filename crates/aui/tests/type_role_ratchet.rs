//! The small roles only shrink (harness docs/95 2.2, N-41).
//!
//! Baaz read small because components reached for `Caption` and `Micro` for
//! text people read: button labels, rows, titles, values. Body (14) is the
//! UI's text; Caption (13) is for secondary lines (timestamps, paths under a
//! title, counts beside a label, hints) and Micro (12) for keyboard hints,
//! badges and counters. This pins the count of the two small roles in
//! `aui/src`, tests excluded: lower [`MAX_SMALL_ROLES`] when a change lowers
//! it; never raise it to make room.

use std::path::{Path, PathBuf};

const MAX_SMALL_ROLES: usize = 305;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("src reads").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The text before the file's first `#[cfg(test)]`: in-file test modules sit
/// at the end in this crate.
fn production(text: &str) -> &str {
    text.find("#[cfg(test)]").map_or(text, |at| &text[..at])
}

#[test]
fn caption_and_micro_do_not_grow() {
    let mut files = Vec::new();
    rust_files(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let count: usize = files
        .iter()
        .filter(|path| !path.file_name().is_some_and(|name| name == "tests.rs"))
        .map(|path| {
            let text = std::fs::read_to_string(path).expect("reads");
            let code = production(&text);
            code.matches("TextRole::Caption").count() + code.matches("TextRole::Micro").count()
        })
        .sum();
    assert!(
        count <= MAX_SMALL_ROLES,
        "TextRole::Caption + Micro rose to {count} (ceiling {MAX_SMALL_ROLES}): text people read is Body"
    );
}
