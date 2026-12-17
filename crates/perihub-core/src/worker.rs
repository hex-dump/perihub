//! One thread per device: every request goes through here, so the lighting animation
//! and the interface never overlap on the same HID connection.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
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
    load: Arc<Load>,
    id: u64,
}

impl<T> Clone for Worker<T> {
    fn clone(&self) -> Self {
        Self { tx: self.tx.clone(), alive: self.alive.clone(), load: self.load.clone(), id: self.id }
    }
}

/// What waits on a device's thread, shared by every handle to it.
#[derive(Default)]
struct Load {
    /// Requests sent to the thread that it has not reached yet (those dropped when it reaches them included).
    queued: AtomicUsize,
    /// Requests that had started on the device when their caller stopped waiting and have not ended yet: whether the
    /// device got them is not known, and a request sent meanwhile would come on top of one still changing it.
    in_doubt: AtomicUsize,
}

/// The ids of the device threads started since PeriHub started: never 0, never given twice.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Where a request stands: waiting in the queue, started on the device's thread, given up by its caller while it
/// waited (it never runs), left by its caller while it ran (it is in doubt until it ends), or ended.
const WAITING: u8 = 0;
const STARTED: u8 = 1;
const GIVEN_UP: u8 = 2;
const LEFT: u8 = 3;
const ENDED: u8 = 4;

/// Marks a request ended however `f` ends, also in a panic, so that a request left in doubt never outlives itself.
struct Ending {
    state: Arc<AtomicU8>,
    load: Arc<Load>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        if self.state.swap(ENDED, Ordering::SeqCst) == LEFT {
            self.load.in_doubt.fetch_sub(1, Ordering::SeqCst);
            log::info!("a request that did not respond in time has ended: the device takes requests again");
        }
    }
}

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
        Self { tx, alive, load: Arc::default(), id: NEXT_ID.fetch_add(1, Ordering::Relaxed) }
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

    /// A request whose caller stopped waiting still runs on the device: until it ends, new requests are refused with
    /// [`Error::Busy`]. Never on a thread that has ended.
    pub fn in_doubt(&self) -> bool {
        self.is_alive() && self.load.in_doubt.load(Ordering::SeqCst) > 0
    }

    /// Waits, at most `within`, for a request left in doubt to end; true when none is left. For what must not be
    /// skipped because of one, such as giving the lights back before quitting: those requests waited in the queue
    /// before requests were refused while one is in doubt.
    pub fn settle(&self, within: Duration) -> bool {
        let end = std::time::Instant::now() + within;
        while self.in_doubt() {
            if std::time::Instant::now() >= end {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// How many requests wait for the device's thread (a measure: nothing is decided on it). 0 once the thread has
    /// ended, whose queue is dropped unread.
    pub fn queued(&self) -> usize {
        if self.is_alive() { self.load.queued.load(Ordering::SeqCst) } else { 0 }
    }

    /// Runs `f` on the device's thread and waits for its result.
    pub fn call<R: Send + 'static>(&self, f: impl FnOnce(&mut T) -> Result<R> + Send + 'static) -> Result<R> {
        self.call_within(CALL_TIMEOUT, f)
    }

    /// [`Self::call`] with its own time limit (tests in this crate use a few milliseconds).
    pub(crate) fn call_within<R: Send + 'static>(
        &self,
        timeout: Duration,
        f: impl FnOnce(&mut T) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        if !self.is_alive() {
            return Err(Error::NotConnected);
        }
        // A request left running on the device after its caller gave up may still change it: nothing is queued
        // behind it, where it would run on a device in an unknown state (a save tried again would come on top of the
        // first one, with its backup taken from what the first one wrote). Requests queued before keep their turn.
        if self.load.in_doubt.load(Ordering::SeqCst) > 0 {
            return Err(Error::Busy);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let state = Arc::new(AtomicU8::new(WAITING));
        let ending = Ending { state: state.clone(), load: self.load.clone() };
        let load = self.load.clone();
        load.queued.fetch_add(1, Ordering::SeqCst);
        self.tx
            .send(Box::new(move |task| {
                ending.load.queued.fetch_sub(1, Ordering::SeqCst);
                // A request whose caller stopped waiting is not sent late: the user was told it failed, may have
                // tried again, and a save that ran after its timeout would come on top of the next one.
                if ending.state.compare_exchange(WAITING, STARTED, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                    log::warn!("a request that timed out in the queue was dropped without running");
                    return;
                }
                // The answer goes out before the request is marked ended, so a caller that sees it ended finds it.
                let _ = reply_tx.send(f(task));
                drop(ending);
            }))
            .map_err(|_| {
                load.queued.fetch_sub(1, Ordering::SeqCst);
                Error::NotConnected
            })?;
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                // Never sent: nothing reached the device, a plain timeout.
                if state.compare_exchange(WAITING, GIVEN_UP, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    return Err(Error::Timeout);
                }
                // Already on the device: it cannot be called back, only not waited for. Counted before it is marked
                // left, so that its end (which uncounts it) cannot come first.
                load.in_doubt.fetch_add(1, Ordering::SeqCst);
                if state.compare_exchange(STARTED, LEFT, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    // Its answer may have come between the timeout and now (sent just before the request ends): then
                    // it is no request in doubt, and its end uncounts it.
                    if let Ok(result) = reply_rx.try_recv() {
                        return result;
                    }
                    log::warn!(
                        "a request is still running on the device after {} s: nothing else is sent until it ends",
                        timeout.as_secs()
                    );
                    return Err(Error::Unconfirmed);
                }
                load.in_doubt.fetch_sub(1, Ordering::SeqCst);
                // It ended in the meantime: its answer is there, unless it panicked.
                reply_rx.try_recv().unwrap_or(Err(Error::NotConnected))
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
        /// The device went away: the next tick fails, as a tick does on a device that was unplugged.
        gone: bool,
        value: u32,
        /// What ran, in order.
        log: Vec<u32>,
    }

    impl DeviceTask for Fake {
        fn tick(&mut self) -> Result<Duration> {
            *self.ticks.lock().unwrap() += 1;
            if self.panic_in_tick.load(Ordering::SeqCst) {
                panic!("a tick went wrong");
            }
            if self.gone {
                return Err(Error::Unreachable);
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
    fn a_request_sent_while_one_is_in_doubt_never_runs() {
        let worker = Worker::spawn("test-timeout", Fake::default());
        // A slow request: its caller stops waiting, but it has started, so it finishes.
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let slow = worker.call_within(Duration::from_millis(300), held(started_tx, release_rx));
        started.recv_timeout(Duration::from_secs(3)).expect("the slow request started");
        assert!(matches!(slow, Err(Error::Unconfirmed)), "{slow:?}");
        assert!(worker.in_doubt());
        // Sent while it still runs, this one is refused at once: it is not run later either.
        let refused = worker.call_within(Duration::from_millis(50), |t| {
            t.value = 100;
            Ok(())
        });
        assert!(matches!(refused, Err(Error::Busy)), "{refused:?}");
        release.send(Ok(5)).unwrap();
        wait_until("the slow request to end", || !worker.in_doubt());
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 1, "only the request that had started ran");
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

    /// A request that blocks on the device's thread until the test lets it go, and says when it has started.
    fn held(
        started: mpsc::Sender<()>,
        release: mpsc::Receiver<Result<u32>>,
    ) -> impl FnOnce(&mut Fake) -> Result<u32> + Send {
        move |t| {
            let _ = started.send(());
            let answer = release.recv().unwrap_or(Err(Error::NotConnected));
            t.value += 1;
            answer
        }
    }

    #[test]
    fn a_request_that_times_out_in_the_queue_is_a_timeout_and_one_that_had_started_is_unconfirmed() {
        let worker = Worker::spawn("test-timeout-kinds", Fake::default());
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        // The first request starts and then waits: its caller gives up while it runs on the device.
        let running = worker.call_within(Duration::from_millis(300), held(started_tx, release_rx));
        started.recv_timeout(Duration::from_secs(3)).expect("the request started");
        assert_eq!(running.unwrap_err().to_string(), Error::Unconfirmed.to_string());
        release.send(Ok(1)).unwrap();
        wait_until("the first request to end", || !worker.in_doubt());
        // Behind a request that runs (not abandoned: its caller still waits), one that times out never left the queue.
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let other = worker.clone();
        let waiting = thread::spawn(move || other.call(held(started_tx, release_rx)));
        started.recv_timeout(Duration::from_secs(3)).expect("the second request started");
        let queued = worker.call_within(Duration::from_millis(20), |t| {
            t.value = 100;
            Ok(())
        });
        assert_eq!(queued.unwrap_err().to_string(), Error::Timeout.to_string(), "nothing was sent: a plain timeout");
        release.send(Ok(2)).unwrap();
        assert_eq!(waiting.join().unwrap().unwrap(), 2);
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 2, "the queued request was dropped, not run late");
    }

    #[test]
    fn a_second_save_is_refused_while_the_first_still_runs_on_the_device() {
        let worker = Worker::spawn("test-second-save", Fake::default());
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let first = worker.call_within(Duration::from_millis(300), held(started_tx, release_rx));
        started.recv_timeout(Duration::from_secs(3)).expect("the first save started");
        assert!(first.is_err(), "its caller stopped waiting");
        // The user is told it failed and saves again: the second save must not queue up behind the first one.
        let other = worker.clone();
        let asked = Instant::now();
        let second = thread::spawn(move || {
            other.call_within(Duration::from_secs(5), |t| {
                t.value += 10;
                Ok(())
            })
        });
        thread::sleep(Duration::from_millis(50));
        release.send(Ok(1)).unwrap();
        let second = second.join().unwrap();
        assert_eq!(
            second.as_ref().map_err(|e| e.to_string()),
            Err(Error::Busy.to_string()),
            "the second save was refused, not queued"
        );
        assert!(asked.elapsed() < Duration::from_secs(5));
        wait_until("the first save to end", || !worker.in_doubt());
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 1, "only the first save reached the device");
    }

    /// Leaves a held request in doubt: it has started, and its caller stopped waiting.
    fn leave_in_doubt(worker: &Worker<Fake>) -> mpsc::Sender<Result<u32>> {
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let left = worker.call_within(Duration::from_millis(300), held(started_tx, release_rx));
        started.recv_timeout(Duration::from_secs(3)).expect("the request started");
        assert!(matches!(left, Err(Error::Unconfirmed)), "{left:?}");
        assert!(worker.in_doubt());
        release
    }

    #[test]
    fn a_request_left_in_doubt_that_fails_gives_the_worker_back() {
        let worker = Worker::spawn("test-doubt-error", Fake::default());
        let release = leave_in_doubt(&worker);
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::Busy)), "reads wait too: they would queue behind it");
        release.send(Err(Error::Hidpp(crate::error::HidppErrorCode(0x04)))).unwrap();
        wait_until("the request to end", || !worker.in_doubt());
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 1);
        assert!(worker.is_alive());
    }

    #[test]
    fn a_panic_in_a_request_left_in_doubt_ends_the_worker_and_the_next_one_starts_clean() {
        let worker = Worker::spawn("test-doubt-panic", Fake::default());
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let left = worker.call_within(Duration::from_millis(300), move |_| -> Result<()> {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
            panic!("an answer was shorter than documented")
        });
        started.recv_timeout(Duration::from_secs(3)).expect("the request started");
        assert!(matches!(left, Err(Error::Unconfirmed)), "{left:?}");
        release.send(()).unwrap();
        wait_until("the worker to be marked dead", || !worker.is_alive());
        // Dead: not in doubt, and every request says not connected rather than busy.
        assert!(!worker.in_doubt());
        assert_eq!(worker.queued(), 0);
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::NotConnected)));
        // The device opened again gets a new thread, which owes nothing to the old one.
        let again = Worker::spawn("test-doubt-panic", Fake::default());
        assert!(!again.same(&worker) && again.id() != worker.id());
        assert!(!again.in_doubt());
        assert_eq!(again.call(|t| Ok(t.value)).unwrap(), 0);
    }

    #[test]
    fn a_device_that_goes_away_while_a_request_is_in_doubt_ends_the_worker() {
        let worker = Worker::spawn("test-doubt-gone", Fake::default());
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let left = worker.call_within(Duration::from_millis(300), move |t| -> Result<()> {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
            t.gone = true;
            Err(Error::Unreachable)
        });
        started.recv_timeout(Duration::from_secs(3)).expect("the request started");
        assert!(matches!(left, Err(Error::Unconfirmed)), "{left:?}");
        release.send(()).unwrap();
        wait_until("the worker to end", || !worker.is_alive());
        assert!(!worker.in_doubt());
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::NotConnected)));
        let again = Worker::spawn("test-doubt-gone", Fake::default());
        assert!(!again.in_doubt() && again.call(|t| Ok(t.value)).is_ok());
    }

    #[test]
    fn requests_queued_before_one_was_left_in_doubt_keep_their_turn() {
        let worker = Worker::spawn("test-doubt-queued", Fake::default());
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let first = worker.clone();
        // Long enough for the second request to be queued before its caller gives up.
        let left = thread::spawn(move || first.call_within(Duration::from_millis(1000), held(started_tx, release_rx)));
        started.recv_timeout(Duration::from_secs(3)).expect("the first request started");
        // Queued while the first one still had its caller: it keeps its place and the usual timeout.
        let second = worker.clone();
        let queued = thread::spawn(move || {
            second.call_within(Duration::from_secs(5), |t| {
                t.log.push(2);
                Ok(t.value)
            })
        });
        wait_until("the second request to be queued", || worker.queued() == 1);
        assert!(matches!(left.join().unwrap(), Err(Error::Unconfirmed)));
        assert!(matches!(worker.call(|t| Ok(t.value)), Err(Error::Busy)), "sent after: refused");
        release.send(Ok(1)).unwrap();
        assert_eq!(queued.join().unwrap().unwrap(), 1, "it ran after the first one ended");
        assert_eq!(worker.call(|t| Ok(t.log.clone())).unwrap(), [2]);
    }

    #[test]
    fn reads_and_writes_from_many_threads_run_one_at_a_time_in_the_order_they_were_sent() {
        let worker = Worker::spawn("test-many", Fake::default());
        // Held first, so that the order in the queue is the order of sending, which the test sets one by one.
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let first = worker.clone();
        let holder = thread::spawn(move || first.call(held(started_tx, release_rx)));
        started.recv_timeout(Duration::from_secs(3)).expect("the first request started");
        let callers: Vec<_> = (0..16u32)
            .map(|n| {
                let other = worker.clone();
                let caller = thread::spawn(move || {
                    if n % 2 == 0 {
                        other.call(move |t| {
                            t.log.push(n);
                            t.value += 1;
                            Ok(t.value)
                        })
                    } else {
                        other.call(move |t| {
                            t.log.push(n);
                            Ok(t.value)
                        })
                    }
                });
                wait_until("the request to be queued", || worker.queued() == n as usize + 1);
                caller
            })
            .collect();
        release.send(Ok(0)).unwrap();
        assert_eq!(holder.join().unwrap().unwrap(), 0);
        let answers: Vec<u32> = callers.into_iter().map(|c| c.join().unwrap().unwrap()).collect();
        assert_eq!(worker.call(|t| Ok(t.log.clone())).unwrap(), (0..16).collect::<Vec<_>>(), "first in, first out");
        // Each read saw the writes sent before it, and none after.
        assert_eq!(answers, [2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9]);
        assert_eq!(worker.queued(), 0);
        // Free-running too, without any order set: no request is lost and nothing deadlocks.
        let callers: Vec<_> = (0..8)
            .map(|_| {
                let other = worker.clone();
                thread::spawn(move || {
                    for _ in 0..25 {
                        other
                            .call(|t| {
                                t.value += 1;
                                Ok(())
                            })
                            .unwrap();
                        other.call(|t| Ok(t.value)).unwrap();
                    }
                })
            })
            .collect();
        callers.into_iter().for_each(|c| c.join().unwrap());
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 9 + 200);
    }

    #[test]
    fn a_request_that_ends_just_as_its_caller_gives_up_leaves_nothing_in_doubt() {
        // The answer and the timeout race each other: whichever wins, the request is either answered or left in
        // doubt until it ends, and the count of requests in doubt never sticks.
        let worker = Worker::spawn("test-doubt-race", Fake::default());
        let mut seen = [0; 3];
        for _ in 0..200 {
            let answer = worker.call_within(Duration::from_micros(500), |t| {
                thread::sleep(Duration::from_micros(500));
                t.value += 1;
                Ok(())
            });
            match answer {
                Ok(()) => seen[0] += 1,
                Err(Error::Unconfirmed) => seen[1] += 1,
                Err(Error::Timeout) => seen[2] += 1,
                Err(other) => panic!("{other:?}"),
            }
            // A request given up in the queue stays there until the thread reaches it and drops it.
            wait_until("the request to end", || !worker.in_doubt() && worker.queued() == 0);
        }
        assert!(worker.call(|t| Ok(t.value)).unwrap() as usize >= seen[0] + seen[1], "{seen:?}");
        assert!(!worker.in_doubt());
    }
    #[test]
    fn settle_waits_for_a_request_left_in_doubt_and_no_longer() {
        let worker = Worker::spawn("test-settle", Fake::default());
        assert!(worker.settle(Duration::ZERO), "nothing in doubt: free at once");
        let release = leave_in_doubt(&worker);
        assert!(!worker.settle(Duration::from_millis(30)), "still in doubt after the wait");
        let waiting = worker.clone();
        let settled = thread::spawn(move || waiting.settle(Duration::from_secs(3)));
        release.send(Ok(1)).unwrap();
        assert!(settled.join().unwrap());
        assert_eq!(worker.call(|t| Ok(t.value)).unwrap(), 1);
    }
}
