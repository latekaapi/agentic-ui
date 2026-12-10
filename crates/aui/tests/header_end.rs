//! A-013 (9 Dec audit): the header end (`AppShell::header_end`) stands at
//! the window's right edge whether the right pane is closed, open or
//! filling: the controls in it never move when the pane opens or closes
//! (they jumped by the pane's width). The room it reports is what a pane
//! row leaves free, and the centre's own actions stop short of it.

use std::cell::RefCell;
use std::rc::Rc;

use aui::shell::{app_shell, RIGHT_WIDTH};
use gpui::{div, prelude::*, px, size, Bounds, Pixels, TestAppContext};

const WIN_W: f32 = 1600.0;

#[derive(Default)]
struct Seen {
    end: Vec<Bounds<Pixels>>,
    actions: Vec<Bounds<Pixels>>,
    room: Vec<Pixels>,
}

struct Host {
    seen: Rc<RefCell<Seen>>,
    right_open: bool,
    fill: bool,
}

impl gpui::Render for Host {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let (end, actions, room) = (self.seen.clone(), self.seen.clone(), self.seen.clone());
        app_shell("header-end-test")
            .right_open(self.right_open)
            .right_fill(self.fill)
            .right_width(px(RIGHT_WIDTH))
            .animate(false)
            .sidebar(div().size_full())
            .centre(div().size_full())
            .right(div().size_full())
            .chrome_title(div().size_full())
            .chrome_right(div().w(px(60.0)).h(px(20.0)).on_children_prepainted(move |b, _, _| actions.borrow_mut().actions.extend(b)).child(div().size_full()))
            .header_end(div().w(px(150.0)).h(px(28.0)).on_children_prepainted(move |b, _, _| end.borrow_mut().end.extend(b)).child(div().size_full()))
            .on_header_end_room(move |r, _, _| room.borrow_mut().room.push(r))
    }
}

#[gpui::test]
fn the_header_end_stays_put_as_the_pane_opens_and_closes(cx: &mut TestAppContext) {
    cx.update(|cx| aui::init(aui::tokens::ThemeKind::Dark, cx));
    let seen: Rc<RefCell<Seen>> = Default::default();
    let handle = cx.open_window(size(px(WIN_W), px(900.0)), {
        let seen = seen.clone();
        move |_, _| Host { seen, right_open: false, fill: false }
    });
    let mut xs = Vec::new();
    for (open, fill) in [(false, false), (true, false), (false, false), (true, true), (true, false)] {
        handle.update(cx, |host, _, cx| {
            host.right_open = open;
            host.fill = fill;
            cx.notify();
        }).unwrap();
        cx.run_until_parked();
        let _ = handle.update(cx, |_, window, _| window.refresh());
        cx.run_until_parked();
        let s = seen.borrow();
        let end = *s.end.last().expect("the header end is drawn");
        xs.push(f32::from(end.origin.x));
        let room = *s.room.last().expect("its room is reported");
        assert!(f32::from(end.origin.x) >= WIN_W - f32::from(room), "the room covers it: {end:?} {room:?}");
        if !open {
            let actions = *s.actions.last().expect("the centre's actions");
            assert!(actions.right() <= end.origin.x, "open={open}: the centre's actions stop short of it: {actions:?} {end:?}");
        }
        drop(s);
        seen.borrow_mut().end.clear();
    }
    assert!(xs.iter().all(|x| (x - xs[0]).abs() < 0.5), "it never moves: {xs:?}");
    assert!((xs[0] + 150.0 - WIN_W).abs() <= 12.0, "it ends at the window's right edge: {xs:?}");
}
