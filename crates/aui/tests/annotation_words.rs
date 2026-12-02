//! A Browse annotation turn draws the words the person added under the
//! batch (harness docs/90 10.2, F-049): the agent got them, the card did
//! not show them. A batch sent with no words of its own draws the batch
//! alone, as before.

use aui::transcript::{user_turn, AnnotationBatch, AnnotationNote};
use gpui::{div, prelude::*, px, size, IntoElement, SharedString, TestAppContext, Window};

struct Host {
    words: SharedString,
}

impl gpui::Render for Host {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let batch = AnnotationBatch {
            screenshot: None,
            size: (800.0, 600.0),
            address: "localhost/index.html".into(),
            notes: vec![AnnotationNote { index: 1, at: (10.0, 10.0), selector: "h1".into(), note: "bigger".into() }],
        };
        div().w(px(760.0)).child(user_turn("t", self.words.clone()).annotations(Some(batch)))
    }
}

fn draw(cx: &mut TestAppContext, words: &str) -> gpui::VisualTestContext {
    cx.update(|cx| aui::init(aui_tokens::ThemeKind::Dark, cx));
    let words = SharedString::from(words.to_owned());
    let (_host, vc) = cx.add_window_view(move |_, _| Host { words });
    vc.simulate_resize(size(px(1200.0), px(800.0)));
    vc.run_until_parked();
    vc.update(|window, cx| window.draw(cx).clear(cx));
    vc.clone()
}

#[gpui::test]
fn words_sent_with_a_note_draw_under_the_batch(cx: &mut TestAppContext) {
    let mut vc = draw(cx, "also make the footer darker");
    let batch = vc.debug_bounds("user-annotation-batch").expect("the batch draws");
    let words = vc.debug_bounds("user-annotation-words").expect("the person's words draw on the card");
    assert!(words.top() >= batch.bottom(), "the words sit under the notes: batch {batch:?}, words {words:?}");
    assert!(f32::from(words.size.height) > 0.0);
}

#[gpui::test]
fn a_batch_with_no_words_draws_the_batch_alone(cx: &mut TestAppContext) {
    let mut vc = draw(cx, "  \n");
    assert!(vc.debug_bounds("user-annotation-batch").is_some());
    assert!(vc.debug_bounds("user-annotation-words").is_none(), "no empty words row under the batch");
}
