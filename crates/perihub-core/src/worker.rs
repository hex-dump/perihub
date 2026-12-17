//! One thread per device: every request goes through here, so the lighting animation
//! and the interface never overlap on the same HID connection.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::error::{Error, Result};

pub trait DeviceTask: Send + 'static {
    /// Periodic work (e.g. one frame of the lighting effect). Returns how long until it runs again.
    fn tick(&mut self) -> Result<Duration>;
}

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

pub struct Worker<T> {
    tx: Sender<Job<T>>,
    alive: Arc<AtomicBool>,
    id: u64,
}

impl<T> Clone for Worker<T> {
    fn clone(&self) -> Self {
        Self { tx: self.tx.clone(), alive: self.alive.clone(), id: self.id }
    }
}

/// The ids of the device threads started since PeriHub started: never 0, never given twice.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Where a request stands: waiting in the queue, started on the device's thread, or given up by its caller.
const WAITING: u8 = 0;
const STARTED: u8 = 1;
const GIVEN_UP: u8 = 2;

/// Marks the worker dead when its thread ends, also when it ends in a panic: a worker that stayed "alive" after a
/// panic in a request or a tick kept the device on the page while every command to it failed, until it was unplugged.
/// Once it is dead the manager drops it and opens the device again.
struct Alive {
    flag: Arc<AtomicBool>,
    name: String,
}

impl Drop for Alive {
    fn drop(&mut self) {
        if thread::panicking() {
            log::error!("the thread of {} panicked: the device is opened again", self.name);
        }
        self.flag.store(false, Ordering::SeqCst);
    }
}

impl<T: DeviceTask> Worker<T> {
    pub fn spawn(name: &str, mut task: T) -> Self {
        let (tx, rx) = mpsc::channel::<Job<T>>();
        let alive = Arc::new(AtomicBool::new(true));
        let guard = Alive { flag: alive.clone(), name: name.to_string() };
        thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                let _alive = guard;
                let mut wait = Duration::ZERO;
                loop {
                    let received = rx.recv_timeout(wait);
                    // Read-only mode does not change while a request runs (see writes::operation).
                    let _operation = crate::writes::operation();
                    match received {
                        Ok(job) => job(&mut task),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    match task.tick() {
                        Ok(next) => wait = next,
                        Err(error) => {
                            log::warn!("device unreachable: {error}");
                            break;
                        }
                    }
                }
            })
            .expect("failed to start the device thread");
        Self { tx, alive, id: NEXT_ID.fetch_add(1, Ordering::Relaxed) }
    }

    /// This device thread, among all those started since PeriHub started: the same id means the same connection to
    /// the same physical device (a device unplugged and plugged back gets a new thread). Never kept across a restart.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Both handles talk to the same thread.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.alive, &other.alive)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Runs `f` on the device's thread and waits for its result.
    pub fn call<R: Send + 'static>(&self, f: impl FnOnce(&mut T) -> Result<R> + Send + 'static) -> Result<R> {
        self.call_within(CALL_TIMEOUT, f)
    }

    fn call_within<R: Send + 'static>(
        &self,
        timeout: Duration,
        f: impl FnOnce(&mut T) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let state = Arc::new(AtomicU8::new(WAITING));
        let queued = state.clone();
        self.tx
            .send(Box::new(move |task| {
                // A request whose caller stopped waiting is not sent late: the user was told it failed, may have
                // tried again, and a save that ran after its timeout would come on top of the next one.
                if queued.compare_exchange(WAITING, STARTED, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    log::warn!("a request that timed out in the queue was dropped without running");
                    return;
                }
                let _ = reply_tx.send(f(task));
            }))
            .map_err(|_| Error::NotConnected)?;
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                if state.compare_exchange(WAITING, GIVEN_UP, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    // Already on the device: it cannot be called back, only not waited for.
                    log::warn!("a request is still running on the device after {} s", timeout.as_secs());
                }
                Err(Error::Timeout)
            }
            // The thread ended (the device went away, or the request panicked) before `f` answered: that is no slow
            // answer. App profiles logged "did not respond in time" for a mouse that was already gone (issue #124).
            Err(RecvTimeoutError::Disconnected) => Err(Error::NotConnected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;

    /// A device task that counts its ticks, and panics in its tick when told to.
    #[derive(Default)]
    struct Fake {
        ticks: Arc<Mutex<u32>>,
        panic_in_tick: Arc<AtomicBool>,
        value: u32,
    }

    impl DeviceTask for Fake {
        fn tick(&mut self) -> Result<Duration> {
            *self.ticks.lock().unwrap() += 1;
            if self.panic_in_tick.load(Ordering::SeqCst) {
                panic!("a tick went wrong");
            }
            Ok(Duration::from_millis(20))
        }
    }

    fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if ok() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    fn requests_run_on_the_device_thread_in_order() {
        let worker = Worker::spawn("test-order", Fake::default());
        worker
            .call(|t| {
                t.value += 1;
                Ok(())
            })
            .unwrap();
        worker
            .call(|t| {
                t.value *= 10;
                Ok(())
            })
            .unwrap();
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 10);
        assert_eq!(
            worker.call(|_| Err::<(), _>(Error::Invalid("refused".into()))).unwrap_err().to_string(),
            "invalid value: refused"
        );
        assert!(worker.is_alive() && worker.same(&worker.clone()));
        assert_eq!(worker.id(), worker.clone().id());
        assert_ne!(worker.id(), Worker::spawn("test-order-other", Fake::default()).id(), "one id per device thread");
    }

    #[test]
    fn a_panic_in_a_request_ends_the_worker_and_marks_it_dead() {
        let worker = Worker::spawn("test-request-panic", Fake::default());
        let answer = worker.call(|_| -> Result<()> { panic!("an answer was shorter than documented") });
        assert!(matches!(answer, Err(Error::NotConnected)), "{answer:?}");
        wait_until("the worker to be marked dead", || !worker.is_alive());
        // Every later request says so at once, instead of waiting for an answer that never comes.
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::NotConnected)));
    }

    #[test]
    fn a_panic_in_a_tick_marks_the_worker_dead() {
        let fake = Fake::default();
        let (ticks, panic_now) = (fake.ticks.clone(), fake.panic_in_tick.clone());
        let worker = Worker::spawn("test-tick-panic", fake);
        wait_until("a tick", || *ticks.lock().unwrap() > 0);
        assert!(worker.is_alive());
        panic_now.store(true, Ordering::SeqCst);
        wait_until("the worker to be marked dead", || !worker.is_alive());
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::NotConnected)));
    }

    #[test]
    fn a_request_that_timed_out_before_it_started_never_runs() {
        let worker = Worker::spawn("test-timeout", Fake::default());
        // A slow request: its caller stops waiting, but it has started, so it finishes.
        let slow = worker.call_within(Duration::from_millis(10), |t| {
            thread::sleep(Duration::from_millis(300));
            t.value = 5;
            Ok(())
        });
        assert!(matches!(slow, Err(Error::Timeout)));
        // Queued behind it, this one times out before it starts: it is dropped, not run later.
        let queued = worker.call_within(Duration::from_millis(50), |t| {
            t.value = 1;
            Ok(())
        });
        assert!(matches!(queued, Err(Error::Timeout)));
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 5, "only the request that had started ran");
        assert!(worker.is_alive());
    }

    #[test]
    fn a_device_that_stops_answering_ends_the_worker() {
        struct Gone;
        impl DeviceTask for Gone {
            fn tick(&mut self) -> Result<Duration> {
                Err(Error::Unreachable)
            }
        }
        let worker = Worker::spawn("test-gone", Gone);
        wait_until("the worker to end", || !worker.is_alive());
    }
}
