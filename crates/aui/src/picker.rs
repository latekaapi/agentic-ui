//! One picker: a query, a filtered and ranked list, keyboard selection,
//! confirm and dismiss — the same gesture wherever a list is picked from
//! (an app's command palette and its lists, a composer's chip menus, its
//! `/` and `@` menus, a hand-off list).
//!
//! [`Picker`] is the view and owns what every one of those would otherwise
//! keep its own copy of: where the selection is, the query field (its own,
//! one it borrows, or none when the query is typed elsewhere — the `@`
//! token in a draft), the arrows, ↩, Escape, the pointer's hover. A
//! [`PickerDelegate`] owns what differs: the rows, how a query narrows
//! them, what confirming one yields, what the list is called, and how it
//! looks. The look stays with the stateless components this library
//! already has (`command_palette`, the composer's `PickerMenu`,
//! `command_menu`, `mention_picker`): a delegate's
//! [`PickerDelegate::render_match`] answers the component's own row type
//! and [`PickerDelegate::render_picker`] wraps them in that component, so
//! nothing is drawn twice and every picker keeps its pixels.
//!
//! Zed's `picker` crate was read for the shape only (it is GPL).
//!
//! A pick leaves as [`Picked`] — or, for an owner that needs the window to
//! act on it, through the hook it gave ([`Picker::on_pick`]) — and a
//! dismissal as [`gpui::DismissEvent`]. An owner that drives a picker it
//! does not name by type (a composer whose arrows reach whichever of its
//! menus is open) holds it as a [`PickerHandle`]. Moving the selection,
//! typing in the field and hovering a row redraw the picker alone — never
//! its owner.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, Render, SharedString, Subscription, Window,
};
use gpui_kit::base::input::{InputEvent, TextareaState};

/// What confirming a row hands the picker's owner.
pub struct Picked<P>(pub P);

/// What one picker lists and how: the rows, the narrowing, the pick, its
/// name and its look (see the module docs).
pub trait PickerDelegate: Sized + 'static {
    /// One row as the delegate's component draws it.
    type Row;
    /// What confirming a row yields to the owner.
    type Pick: 'static;

    /// How many rows the current query leaves.
    fn match_count(&self) -> usize;

    /// Narrow (and rank) the rows to `query`. A delegate whose rows arrive
    /// from its owner (a background search) leaves this alone.
    fn update_matches(&mut self, _query: &str) {}

    /// Row `ix`'s stable id: what a click on it names.
    fn match_id(&self, ix: usize) -> Option<SharedString>;

    /// What confirming row `ix` yields — `ix` may be past the last row (↩
    /// on an empty list), which most delegates answer with nothing.
    fn confirm(&self, ix: usize) -> Option<Self::Pick>;

    /// What a click on the row `id` yields: the row with that id, confirmed.
    fn confirm_id(&self, id: &SharedString) -> Option<Self::Pick> {
        let ix = (0..self.match_count()).find(|ix| self.match_id(*ix).as_ref() == Some(id))?;
        self.confirm(ix)
    }

    /// The list's accessible name ([`PickerFrame::label`]): what a screen
    /// reader announces for it ("Model", "Commands", "Files").
    fn label(&self) -> SharedString;

    /// What the picker says when the query leaves no row
    /// ([`PickerFrame::empty`]). `None` (the default) draws nothing there:
    /// a list that is empty until something is typed, or whose component
    /// has its own words.
    fn empty_text(&self) -> Option<SharedString> {
        None
    }

    /// Row `ix`, drawn the way this picker's component draws its rows.
    fn render_match(&self, ix: usize, selected: bool) -> Self::Row;

    /// The whole picker around its `rows`: the component, wired to the
    /// picker through `frame`.
    fn render_picker(
        &self,
        rows: Vec<Self::Row>,
        frame: PickerFrame,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> gpui::AnyElement;
}

/// Where a picker's query comes from.
enum PickerQuery {
    /// Typed elsewhere and handed in ([`Picker::set_query`]): the `@` token
    /// in a draft, or no query at all (the chip menus).
    Typed(String),
    /// A field the picker draws inside its own card: its own, or one its
    /// owner keeps because the owner's work reads it (a search palette).
    Field(Entity<TextareaState>),
    /// The picker's own field, not made yet: a field needs the window, and
    /// a picker can open from a handler that has none. Its first frame
    /// makes it (with this placeholder) and hands it the keyboard.
    Unmade(&'static str),
}

type IdHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The picker, as its delegate's component needs it this frame.
pub struct PickerFrame {
    /// The highlighted row.
    pub selected: usize,
    /// The query field, chromeless, for the component's query slot (`None`
    /// when the query is typed elsewhere).
    pub query: Option<gpui::AnyElement>,
    /// The query field itself, for a component that draws its own.
    pub field: Option<Entity<TextareaState>>,
    /// A click on a row, by its id: confirms it.
    pub select: IdHandler,
    /// The pointer moved onto row `ix`: it becomes the selection.
    pub hover: IndexHandler,
    /// The component's own dismissal (a click outside, its ✕).
    pub dismiss: Handler,
    /// The list's accessible name ([`PickerDelegate::label`]), for the
    /// component's panel.
    pub label: SharedString,
    /// The delegate's empty state when no row is left
    /// ([`PickerDelegate::empty_text`]); `None` while there are rows. A
    /// group with no rows draws no heading, so without this an empty
    /// picker is its field and nothing else.
    pub empty: Option<SharedString>,
    /// The picker's own focus, which [`Self::keyed`] tracks.
    focus: FocusHandle,
    on_next: Handler,
    on_prev: Handler,
    on_confirm: Handler,
}

impl PickerFrame {
    /// `element` with the picker's keyboard: the menu key context, the
    /// picker's focus, and ↑ ↓ ↩ Escape bound to it. A picker that keeps
    /// another field's caret (a chip menu, the `@` list) never takes this:
    /// the owner's own menu keys drive it there, through a
    /// [`PickerHandle`].
    pub fn keyed<E: InteractiveElement>(&self, element: E) -> E {
        let (next, prev, confirm, dismiss) =
            (self.on_next.clone(), self.on_prev.clone(), self.on_confirm.clone(), self.dismiss.clone());
        element
            .key_context(crate::keys::MENU_CONTEXT)
            .track_focus(&self.focus)
            .on_action(move |_: &crate::keys::SelectNext, window, cx| next(window, cx))
            .on_action(move |_: &crate::keys::SelectPrev, window, cx| prev(window, cx))
            .on_action(move |_: &crate::keys::Confirm, window, cx| confirm(window, cx))
            .on_action(move |_: &crate::keys::Cancel, window, cx| dismiss(window, cx))
    }
}

/// The picker view (see the module docs).
pub struct Picker<D: PickerDelegate> {
    /// What it lists, and how.
    pub delegate: D,
    query: PickerQuery,
    selected: usize,
    focus: FocusHandle,
    _query_changed: Option<Subscription>,
    /// Where a pick goes when the owner takes it with the window; otherwise
    /// a pick is a [`Picked`] event.
    on_pick: Option<PickHook<D::Pick>>,
}

/// An owner's pick handler, with the window.
type PickHook<P> = Rc<dyn Fn(&P, &mut Window, &mut App)>;

impl<D: PickerDelegate> EventEmitter<DismissEvent> for Picker<D> {}
impl<D: PickerDelegate> EventEmitter<Picked<D::Pick>> for Picker<D> {}

impl<D: PickerDelegate> Picker<D> {
    fn with_query(delegate: D, query: PickerQuery, cx: &mut Context<Self>) -> Self {
        Picker { delegate, query, selected: 0, focus: cx.focus_handle(), _query_changed: None, on_pick: None }
    }

    /// A picker whose query is typed elsewhere (or that has none).
    pub fn new(delegate: D, cx: &mut Context<Self>) -> Self {
        Self::with_query(delegate, PickerQuery::Typed(String::new()), cx)
    }

    /// Hand picks to `hook` (with the window) instead of the [`Picked`]
    /// event.
    pub fn on_pick(mut self, hook: impl Fn(&D::Pick, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(hook));
        self
    }

    /// A picker with a query field drawn inside it: `field` (its own, or
    /// one its owner keeps). Typing narrows the rows and redraws the
    /// picker; a selection past the new end wraps to the head.
    pub fn with_field(mut delegate: D, field: Entity<TextareaState>, cx: &mut Context<Self>) -> Self {
        delegate.update_matches(&field.read(cx).value());
        let mut picker = Self::with_query(delegate, PickerQuery::Field(field.clone()), cx);
        picker._query_changed = Some(Self::watch(&field, cx));
        picker
    }

    /// A picker with a query field of its own, drawn inside it, its
    /// placeholder `placeholder` (see [`Self::with_field`]).
    pub fn with_own_field(delegate: D, placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self::with_query(delegate, PickerQuery::Unmade(placeholder), cx)
    }

    /// Narrow the rows whenever `field` changes.
    fn watch(field: &Entity<TextareaState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(field, |picker: &mut Self, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                picker.requery(&field, cx);
            }
        })
    }

    /// Make the picker's own field on its first frame: it takes the
    /// keyboard when the picker holds it.
    fn make_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let PickerQuery::Unmade(placeholder) = self.query else { return };
        let field = cx.new(|cx| crate::composer::composer_state_rows(placeholder, 1, 1, window, cx));
        self._query_changed = Some(Self::watch(&field, cx));
        if self.focus.is_focused(window) {
            window.focus(&field.focus_handle(cx), cx);
        }
        self.query = PickerQuery::Field(field);
    }

    /// Change the delegate with what the owner pushed this frame — the
    /// picker draws right after, in the same frame, so nothing is notified.
    /// The selection stays where it is (a keystroke or the owner moves it).
    pub fn push_facts(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut D)) {
        change(&mut self.delegate);
        let query = self.query(cx);
        self.delegate.update_matches(&query);
    }

    /// Type `query` into the picker's own field, made now if its first
    /// frame has not come yet (a scripted step runs before the picker
    /// draws). The field raises `InputEvent::Change` as a keystroke does,
    /// so the rows narrow through the same subscription. A picker with no
    /// field of its own (the query is typed elsewhere) does nothing and
    /// says so.
    pub fn type_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.make_field(window, cx);
        let field = self.field().cloned().ok_or("the picker has no query field")?;
        field.update(cx, |state, cx| {
            state.set_value(query.to_owned(), window, cx);
            cx.emit(InputEvent::Change);
        });
        Ok(())
    }

    /// The query as it stands.
    pub fn query(&self, cx: &App) -> String {
        match &self.query {
            PickerQuery::Field(field) => field.read(cx).value().to_string(),
            PickerQuery::Typed(query) => query.clone(),
            PickerQuery::Unmade(_) => String::new(),
        }
    }

    /// The query field, when the picker draws one.
    pub fn field(&self) -> Option<&Entity<TextareaState>> {
        match &self.query {
            PickerQuery::Field(field) => Some(field),
            _ => None,
        }
    }

    /// The query field's text changed: narrow to it, the selection kept
    /// inside the rows there are.
    fn requery(&mut self, field: &Entity<TextareaState>, cx: &mut Context<Self>) {
        self.delegate.update_matches(&field.read(cx).value());
        if self.selected >= self.delegate.match_count() {
            self.selected = 0;
        }
        cx.notify();
    }

    /// A query typed elsewhere changed: narrow to it, selection on the head.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if let PickerQuery::Typed(typed) = &mut self.query {
            query.clone_into(typed);
        }
        self.delegate.update_matches(query);
        self.selected = 0;
        cx.notify();
    }

    /// The highlighted row.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Put the selection on row `ix` (one past the last row is "no row": a
    /// chip naming something its list lacks).
    pub fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.selected != ix {
            self.selected = ix;
            cx.notify();
        }
    }

    /// Move the selection by `delta`, wrapping over the rows there are.
    pub fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let ix = match self.delegate.match_count() {
            0 => 0,
            count => (self.selected as isize + delta).rem_euclid(count as isize) as usize,
        };
        self.select(ix, cx);
    }

    /// What ↩ would pick now, kept: for an owner that confirms from inside
    /// its own update, where its [`Self::on_pick`] hook would re-enter it.
    pub fn confirmed(&self) -> Option<D::Pick> {
        self.delegate.confirm(self.selected)
    }

    /// ↩: confirm the highlighted row.
    pub fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pick) = self.delegate.confirm(self.selected) {
            self.pick(pick, window, cx);
        }
    }

    /// A click on the row `id`.
    pub fn confirm_id(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pick) = self.delegate.confirm_id(id) {
            self.pick(pick, window, cx);
        }
    }

    /// Hand the owner `pick`: a row confirmed, or something the picker's
    /// card offers besides its rows (a folder card under a project list).
    pub fn pick(&mut self, pick: D::Pick, window: &mut Window, cx: &mut Context<Self>) {
        match self.on_pick.clone() {
            Some(hook) => hook(&pick, window, cx),
            None => cx.emit(Picked(pick)),
        }
    }

    /// Escape, a click outside: ask the owner to close it.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }

    /// The handlers a frame hands the component, each running on this picker.
    fn frame(&self, cx: &mut Context<Self>) -> PickerFrame {
        let me = cx.entity().downgrade();
        let on = |f: fn(&mut Self, &mut Window, &mut Context<Self>)| -> Handler {
            let me = me.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |picker, cx| f(picker, window, cx));
            })
        };
        let select: IdHandler = {
            let me = me.clone();
            Rc::new(move |id: &SharedString, window: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |picker, cx| picker.confirm_id(id, window, cx));
            })
        };
        let hover: IndexHandler = {
            let me = me.clone();
            Rc::new(move |ix: usize, _: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |picker, cx| picker.select(ix, cx));
            })
        };
        let query = self.field().map(|field| {
            gpui_kit::component::input::Textarea::new(field)
                .appearance(false)
                .bordered(false)
                .text_size(aui_tokens::TextRole::Subtitle.size(cx))
                .h_auto()
                .whitespace_nowrap()
                .into_any_element()
        });
        PickerFrame {
            selected: self.selected,
            query,
            field: self.field().cloned(),
            select,
            hover,
            dismiss: on(|picker, _, cx| picker.dismiss(cx)),
            label: self.delegate.label(),
            empty: if self.delegate.match_count() == 0 { self.delegate.empty_text() } else { None },
            focus: self.focus.clone(),
            on_next: on(|picker, _, cx| picker.move_selection(1, cx)),
            on_prev: on(|picker, _, cx| picker.move_selection(-1, cx)),
            on_confirm: on(Self::confirm),
        }
    }
}

impl<D: PickerDelegate> Focusable for Picker<D> {
    /// The query field when the picker draws one (typing goes there and the
    /// keys bubble to the picker), else the picker itself.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.field() {
            Some(field) => field.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl<D: PickerDelegate> Render for Picker<D> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.make_field(window, cx);
        let rows = (0..self.delegate.match_count()).map(|ix| self.delegate.render_match(ix, ix == self.selected)).collect();
        let frame = self.frame(cx);
        self.delegate.render_picker(rows, frame, window, cx)
    }
}

/// A picker its owner drives without naming its delegate: the arrows, the
/// query and the selection of whichever of the owner's pickers is open.
/// ↩ stays typed ([`Picker::confirmed`]): what a pick means is the owner's.
pub trait PickerHandle {
    /// The highlighted row.
    fn selected(&self, cx: &App) -> usize;
    /// How many rows the query leaves.
    fn match_count(&self, cx: &App) -> usize;
    /// Move the selection by `delta`, wrapping.
    fn move_selection(&self, delta: isize, cx: &mut App);
    /// A query typed elsewhere changed.
    fn set_query(&self, query: &str, cx: &mut App);
    /// The query as it stands.
    fn query(&self, cx: &App) -> String;
}

impl<D: PickerDelegate> PickerHandle for Entity<Picker<D>> {
    fn selected(&self, cx: &App) -> usize {
        self.read(cx).selected()
    }

    fn match_count(&self, cx: &App) -> usize {
        self.read(cx).delegate.match_count()
    }

    fn move_selection(&self, delta: isize, cx: &mut App) {
        self.update(cx, |picker, cx| picker.move_selection(delta, cx));
    }

    fn set_query(&self, query: &str, cx: &mut App) {
        self.update(cx, |picker, cx| picker.set_query(query, cx));
    }

    fn query(&self, cx: &App) -> String {
        self.read(cx).query(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, TestAppContext, VisualTestContext};
    use std::cell::RefCell;

    /// What the last frame handed the component: the selection, the empty
    /// state and the accessible name.
    type Seen = Rc<RefCell<Option<(usize, Option<SharedString>, SharedString)>>>;

    /// Fruit, narrowed by a case-blind substring; its pick is the name.
    struct Fruit {
        all: Vec<&'static str>,
        shown: Vec<&'static str>,
        seen: Seen,
    }

    impl Fruit {
        fn new(seen: Seen) -> Self {
            let all = vec!["apple", "apricot", "banana", "cherry"];
            Fruit { shown: all.clone(), all, seen }
        }
    }

    impl PickerDelegate for Fruit {
        type Row = SharedString;
        type Pick = String;

        fn match_count(&self) -> usize {
            self.shown.len()
        }

        fn update_matches(&mut self, query: &str) {
            let query = query.to_lowercase();
            self.shown = self.all.iter().copied().filter(|name| name.contains(&query)).collect();
        }

        fn match_id(&self, ix: usize) -> Option<SharedString> {
            self.shown.get(ix).map(|name| SharedString::from(*name))
        }

        fn confirm(&self, ix: usize) -> Option<String> {
            self.shown.get(ix).map(|name| (*name).to_owned())
        }

        fn label(&self) -> SharedString {
            "Fruit".into()
        }

        fn empty_text(&self) -> Option<SharedString> {
            Some("No fruit".into())
        }

        fn render_match(&self, ix: usize, _selected: bool) -> SharedString {
            self.shown[ix].into()
        }

        fn render_picker(&self, rows: Vec<SharedString>, mut frame: PickerFrame, _: &mut Window, _: &mut Context<Picker<Self>>) -> gpui::AnyElement {
            *self.seen.borrow_mut() = Some((frame.selected, frame.empty.clone(), frame.label.clone()));
            let mut list = gpui::div().id("fruit");
            if let Some(query) = frame.query.take() {
                list = list.child(query);
            }
            frame.keyed(list.children(rows)).into_any_element()
        }
    }

    /// The window's root: the picker, and whatever it picked.
    struct Host {
        picker: Entity<Picker<Fruit>>,
        picked: Vec<String>,
        dismissed: bool,
        _subs: Vec<Subscription>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.picker.clone())
        }
    }

    /// A window whose root holds a fruit picker, with the keyboard: its
    /// own query field (`field`), or the picker itself.
    fn open(cx: &mut TestAppContext, field: bool) -> (Entity<Host>, &mut VisualTestContext, Seen) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let seen: Seen = Rc::default();
        let delegate = Fruit::new(seen.clone());
        let (host, vcx) = cx.add_window_view(move |_, cx| {
            let picker = cx.new(|cx| if field { Picker::with_own_field(delegate, "Find fruit", cx) } else { Picker::new(delegate, cx) });
            let picked = cx.subscribe(&picker, |host: &mut Host, _, event: &Picked<String>, _| host.picked.push(event.0.clone()));
            let dismissed = cx.subscribe(&picker, |host: &mut Host, _, _: &DismissEvent, _| host.dismissed = true);
            Host { picker, picked: Vec::new(), dismissed: false, _subs: vec![picked, dismissed] }
        });
        let picker = host.read_with(vcx, |host, _| host.picker.clone());
        vcx.update(|window, cx| window.focus(&picker.focus_handle(cx), cx));
        vcx.run_until_parked();
        // The first frame made the field, and handed it the keyboard.
        vcx.update(|window, cx| window.focus(&picker.focus_handle(cx), cx));
        vcx.run_until_parked();
        (host, vcx, seen)
    }

    fn picker(host: &Entity<Host>, vcx: &mut VisualTestContext) -> Entity<Picker<Fruit>> {
        host.read_with(vcx, |host, _| host.picker.clone())
    }

    #[gpui::test]
    fn the_arrows_wrap_and_return_confirms_the_highlighted_row(cx: &mut TestAppContext) {
        let (host, vcx, seen) = open(cx, false);
        let picker = picker(&host, vcx);
        vcx.simulate_keystrokes("up");
        assert_eq!(picker.read_with(vcx, |p, _| p.selected()), 3, "↑ from the head wraps to the tail");
        vcx.simulate_keystrokes("down down");
        assert_eq!(picker.read_with(vcx, |p, _| p.selected()), 1, "↓ wraps back over the head");
        vcx.run_until_parked();
        assert_eq!(seen.borrow().as_ref().map(|s| s.0), Some(1), "the component draws the selection");
        vcx.simulate_keystrokes("enter");
        assert_eq!(host.read_with(vcx, |h, _| h.picked.clone()), vec!["apricot".to_owned()]);
    }

    #[gpui::test]
    fn typing_narrows_the_rows_and_keeps_the_selection_inside_them(cx: &mut TestAppContext) {
        let (host, vcx, _) = open(cx, true);
        let picker = picker(&host, vcx);
        // The arrows reach the picker from inside its field (an app binds
        // the keys there, over the field's own caret moves).
        for _ in 0..3 {
            vcx.dispatch_action(crate::keys::SelectNext);
        }
        assert_eq!(picker.read_with(vcx, |p, _| p.selected()), 3);
        vcx.simulate_input("ap");
        assert_eq!(picker.read_with(vcx, |p, cx| p.query(cx)), "ap");
        assert_eq!(picker.read_with(vcx, |p, _| p.delegate.shown.clone()), vec!["apple", "apricot"]);
        assert_eq!(picker.read_with(vcx, |p, _| p.selected()), 0, "a selection past the new end goes to the head");
        vcx.dispatch_action(crate::keys::SelectNext);
        vcx.simulate_keystrokes("enter");
        assert_eq!(host.read_with(vcx, |h, _| h.picked.clone()), vec!["apricot".to_owned()]);
    }

    #[gpui::test]
    fn a_query_that_leaves_nothing_says_so_and_return_picks_nothing(cx: &mut TestAppContext) {
        let (host, vcx, seen) = open(cx, true);
        vcx.simulate_input("kiwi");
        vcx.run_until_parked();
        let frame = seen.borrow().clone().expect("drawn");
        assert_eq!(frame.1.as_deref(), Some("No fruit"), "the empty state");
        assert_eq!(frame.2.as_ref(), "Fruit", "the list carries its accessible name");
        vcx.dispatch_action(crate::keys::SelectNext);
        vcx.simulate_keystrokes("enter");
        assert!(host.read_with(vcx, |h, _| h.picked.is_empty()), "↩ on an empty list picks nothing");
        vcx.simulate_keystrokes("escape");
        assert!(host.read_with(vcx, |h, _| h.dismissed), "Escape asks the owner to close it");
    }

    #[gpui::test]
    fn a_handle_drives_a_picker_whose_query_is_typed_elsewhere(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(aui_tokens::ThemeKind::Dark, cx));
        let picks: Rc<RefCell<Vec<String>>> = Rc::default();
        let sink = picks.clone();
        let (_, vcx) = cx.add_window_view(|_, _| gpui::Empty);
        let picker = vcx.update(|_, cx| {
            cx.new(|cx| Picker::new(Fruit::new(Rc::default()), cx).on_pick(move |pick: &String, _, _| sink.borrow_mut().push(pick.clone())))
        });
        let handle: Box<dyn PickerHandle> = Box::new(picker.clone());
        vcx.update(|_, cx| handle.set_query("an", cx));
        assert_eq!(vcx.update(|_, cx| (handle.match_count(cx), handle.query(cx))), (1, "an".to_owned()));
        vcx.update(|_, cx| handle.set_query("", cx));
        vcx.update(|_, cx| handle.move_selection(-1, cx));
        assert_eq!(vcx.update(|_, cx| handle.selected(cx)), 3);
        assert_eq!(picker.read_with(vcx, |p, _| p.confirmed()), Some("cherry".to_owned()), "what ↩ would pick, kept");
        assert!(picks.borrow().is_empty(), "reading it hands nothing over");
        vcx.update(|window, cx| picker.update(cx, |p, cx| p.confirm(window, cx)));
        assert_eq!(picks.borrow().clone(), vec!["cherry".to_owned()], "↩ hands the pick to the owner's hook");
    }
}
