//! What one frame of each fixed-height list costs at a small and a large
//! size (harness docs/95 4.2): the measurement that decides which list moves
//! to `uniform_list`. Ignored in the ordinary run; print with
//!
//! ```text
//! cargo test -p aui --release --test list_bench -- --ignored --nocapture
//! ```
//!
//! Each case lays out, prepaints and paints the whole list once per sample
//! in a 420 × 900 slot — what a frame pays for it — and reports the median
//! of 15 samples after 3 warm-ups.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use aui::composer::{model_menu, PickerRow};
use aui::overlay::{command_palette, PaletteIcon, PaletteItem, PaletteSection};
use aui::icons::FileType;
use aui::workbench::{file_tree, FileNode};
use gpui::{div, prelude::*, px, AnyElement, App, TestAppContext, Window};

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Builds the list under test.
type Build = dyn Fn(&mut Window, &mut App) -> AnyElement;

/// The host view: the list is rendered by a view, as an app renders it
/// (a list that reads the current view, as the scroll handles do, panics
/// when drawn outside one).
struct Host {
    build: Rc<RefCell<Rc<Build>>>,
}

impl gpui::Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let build = self.build.borrow().clone();
        div().w(px(420.0)).h(px(900.0)).overflow_hidden().child(build(window, cx))
    }
}

/// One frame of `build`: the view re-rendered, laid out, prepainted and
/// painted. Median of 15 after 3 warm-ups.
fn frame_ms(cx: &mut gpui::VisualTestContext, host: &gpui::Entity<Host>, slot: &Rc<RefCell<Rc<Build>>>, build: Rc<Build>) -> f64 {
    *slot.borrow_mut() = build;
    let mut samples = Vec::new();
    for i in 0..18 {
        let at = Instant::now();
        host.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        if i >= 3 {
            samples.push(at.elapsed().as_secs_f64() * 1000.0);
        }
    }
    median(samples)
}

fn tree(n: usize) -> Vec<FileNode> {
    (0..n)
        .map(|i| {
            if i % 10 == 0 {
                FileNode::dir(format!("d{i}"), format!("folder-{i}"), true).depth(i % 4)
            } else {
                FileNode::file(format!("f{i}"), format!("file_{i}.rs"), FileType::File).depth(1 + i % 4)
            }
        })
        .collect()
}

fn palette_items(n: usize) -> Vec<PaletteSection> {
    let items = (0..n)
        .map(|i| PaletteItem::new(format!("p{i}"), PaletteIcon::Glyph(aui::icons::IconName::Search), format!("Session about thing {i}")).context("acme-web"))
        .collect();
    vec![PaletteSection::new("Sessions", items)]
}

fn picker_rows(n: usize) -> Vec<PickerRow> {
    (0..n).map(|i| PickerRow::new(format!("m{i}"), format!("Model {i}"), "A model")).collect()
}

#[gpui::test]
#[ignore]
fn list_frame_costs(cx: &mut TestAppContext) {
    cx.update(|cx| aui::init(aui::tokens::ThemeKind::Dark, cx));
    let blank: Rc<Build> = Rc::new(|_, _| div().into_any_element());
    let slot = Rc::new(RefCell::new(blank));
    let (host, cx) = cx.add_window_view({
        let slot = slot.clone();
        |_, _| Host { build: slot }
    });
    let mut lines = Vec::new();
    for n in [200usize, 2_000, 10_000] {
        let nodes = tree(n);
        let ms = frame_ms(cx, &host, &slot, Rc::new(move |_, _| file_tree("bench-tree", nodes.clone()).into_any_element()));
        lines.push(format!("file_tree rows={n:>6}  {ms:8.2} ms"));
    }
    for n in [50usize, 500] {
        let ms = frame_ms(cx, &host, &slot, Rc::new(move |_, _| command_palette("bench-palette", "", palette_items(n), 0).into_any_element()));
        lines.push(format!("palette   rows={n:>6}  {ms:8.2} ms"));
    }
    for n in [20usize, 200] {
        let ms = frame_ms(cx, &host, &slot, Rc::new(move |_, _| model_menu("bench-picker", picker_rows(n), 0, true).into_any_element()));
        lines.push(format!("picker    rows={n:>6}  {ms:8.2} ms"));
    }
    println!("\n{}", lines.join("\n"));
}
