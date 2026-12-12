//! Locks that survive a panic elsewhere, and panics that reach the log.

use std::any::Any;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Panics after this many are logged without their backtrace: one that comes back on every detection pass must not
/// push everything else out of the log file.
const PANICS_WITH_BACKTRACE: u32 = 5;

/// Sends every panic to the log (perihub.log, which test reports include) with its thread, place and, for the first
/// few, a backtrace. Without it the message only went to stderr, which a Windows release build does not have.
pub fn log_panics() {
    static SEEN: AtomicU32 = AtomicU32::new(0);
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let message = panic_message(info.payload());
        if SEEN.fetch_add(1, Ordering::Relaxed) < PANICS_WITH_BACKTRACE {
            let backtrace = std::backtrace::Backtrace::force_capture();
            log::error!("panic in thread {name}{place}: {message}\n{backtrace}");
        } else {
            log::error!("panic in thread {name}{place}: {message}");
        }
    }));
}

/// The text a panic was raised with.
fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// A lock that is taken even when another thread panicked while holding it.
///
/// `Mutex::lock().unwrap()` turns one panic into a panic at every later use of the same mutex, so
/// one bad answer from one device would end the detection of every device until PeriHub restarts.
/// For state that is only shown (which devices were found, their errors) the data left by the
/// panic is still good to use: the next pass looks at the devices again and rewrites it. Do not use
/// it for a state in which a half-done change would be dangerous.
pub trait LockExt<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| {
            log::warn!("a lock was poisoned by a panic in another thread: using its state as it is");
            poisoned.into_inner()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn the_message_of_a_panic_is_read_from_its_payload() {
        let text = std::panic::catch_unwind(|| panic!("index {} out of range", 7)).unwrap_err();
        assert_eq!(panic_message(text.as_ref()), "index 7 out of range");
        let fixed = std::panic::catch_unwind(|| panic!("fixed")).unwrap_err();
        assert_eq!(panic_message(fixed.as_ref()), "fixed");
        let other = std::panic::catch_unwind(|| std::panic::panic_any(3u8)).unwrap_err();
        assert_eq!(panic_message(other.as_ref()), "(no message)");
    }

    #[test]
    fn a_poisoned_lock_is_still_taken_with_its_data() {
        let lock = Arc::new(Mutex::new(vec![1, 2]));
        let other = lock.clone();
        let panicked = std::thread::spawn(move || {
            let mut guard = other.lock().unwrap();
            guard.push(3);
            panic!("a probe went wrong");
        })
        .join();
        assert!(panicked.is_err());
        assert!(lock.lock().is_err(), "the lock is poisoned");
        assert_eq!(*lock.lock_recover(), vec![1, 2, 3]);
        // And it keeps working afterwards.
        lock.lock_recover().push(4);
        assert_eq!(lock.lock_recover().len(), 4);
    }
}
