//! The host's pointer router (A-039): a native page is its own child window,
//! so when the pointer moves from the host's content onto a page the host
//! never sees a move leave its element, and a tooltip or hover state under
//! the pointer stays up. The shim's monitor (`aui_cef_set_pointer_router`,
//! shim.m) reports each arrival on a visible page once, in the host window's
//! content coordinates (top-left origin, points); the host should only queue
//! it and replay it as a mouse move. The event itself still reaches the page.

use std::cell::RefCell;
use std::rc::Rc;

unsafe extern "C" {
    fn aui_cef_set_pointer_router(f: Option<extern "C" fn(f64, f64)>);
}

thread_local! {
    /// Main-thread only, like the key and wheel routers: cloned out of the
    /// cell before the host's closure runs.
    static ROUTER: RefCell<Option<Rc<dyn Fn(f64, f64)>>> = const { RefCell::new(None) };
}

/// Installs the host pointer router (main thread only). `deliver` runs
/// inside AppKit's event monitor: queue the point, touch no UI there.
pub fn set_pointer_router(deliver: impl Fn(f64, f64) + 'static) {
    ROUTER.with(|slot| *slot.borrow_mut() = Some(Rc::new(deliver)));
    // Safety: a plain function pointer the shim calls on the main thread.
    unsafe { aui_cef_set_pointer_router(Some(route_pointer)) };
}

/// Hands one arrival to the installed router; nothing without one.
pub(crate) fn deliver_pointer(x: f64, y: f64) {
    if let Some(deliver) = ROUTER.with(|slot| slot.borrow().clone()) {
        deliver(x, y);
    }
}

extern "C" fn route_pointer(x: f64, y: f64) {
    deliver_pointer(x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrival_reaches_the_router_with_its_point() {
        use std::cell::Cell;
        deliver_pointer(1.0, 2.0); // no router yet: nothing happens
        let got = Rc::new(Cell::new((0.0, 0.0)));
        let seen = got.clone();
        ROUTER.with(|slot| *slot.borrow_mut() = Some(Rc::new(move |x, y| seen.set((x, y)))));
        route_pointer(640.0, 212.5);
        assert_eq!(got.get(), (640.0, 212.5));
    }
}
