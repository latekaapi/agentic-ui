//! `LockOrRecover`: take a mutex even after a panic poisoned it.
//!
//! The grid's shared state (title, size, mark scanner, blocks, the backend)
//! sits behind `std::sync::Mutex`es that the reader thread and the UI both
//! take. A panic while one is held poisons it, and every later
//! `.lock().unwrap()` panicked too, so one panic took the terminal pane
//! (and the window) down. The guarded values stay valid after a panic, so
//! the lock is taken anyway and the event logged with the caller's location.
//! The harness has the same helper in `provider-runtime`.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// `.lock_or_recover()` on a [`Mutex`]: the guard, poisoned or not.
pub(crate) trait LockOrRecover<T> {
    /// Lock, recovering the guard from a poisoned mutex (and logging it).
    fn lock_or_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockOrRecover<T> for Mutex<T> {
    #[track_caller]
    fn lock_or_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned: PoisonError<MutexGuard<'_, T>>| {
            let at = std::panic::Location::caller();
            eprintln!(
                "aui-terminal: a panic poisoned the {} lock; recovered at {}:{}",
                std::any::type_name::<T>(),
                at.file(),
                at.line()
            );
            poisoned.into_inner()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poisoned_lock_still_gives_its_value() {
        let shared = std::sync::Arc::new(Mutex::new((80u16, 24u16)));
        let inside = std::sync::Arc::clone(&shared);
        let _ = std::thread::spawn(move || {
            let mut held = inside.lock().unwrap();
            *held = (100, 30);
            panic!("a panic while holding the lock");
        })
        .join();
        assert!(shared.is_poisoned());
        assert_eq!(*shared.lock_or_recover(), (100, 30));
    }
}
