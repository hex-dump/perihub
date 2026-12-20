//! How deep a device's queue gets under the loads PeriHub puts on it, measured before anything about the queue is
//! changed (audit of the device threads). Run with `--nocapture` to see the numbers. The costs are scaled-down
//! stand-ins for HID++ requests over a receiver; only the depths are asserted, and only where they do not depend on
//! timing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use perihub_core::Result;
use perihub_core::worker::{DeviceTask, Worker};

/// A mouse whose lighting effect runs in its tick, 30 frames a second, as the keyboard's does.
struct Device {
    frame: Duration,
    frames: Arc<AtomicUsize>,
}

impl DeviceTask for Device {
    fn tick(&mut self) -> Result<Duration> {
        if !self.frame.is_zero() {
            self.frames.fetch_add(1, Ordering::Relaxed);
            thread::sleep(self.frame);
        }
        Ok(Duration::from_millis(33))
    }
}

/// The deepest queue seen when a request started, and requests run.
#[derive(Default)]
struct Depth {
    max: AtomicUsize,
    runs: AtomicUsize,
}

/// One request that costs `cost` on the device and notes how many wait behind it when it starts.
fn request(worker: &Worker<Device>, depth: &Arc<Depth>, cost: Duration) -> Result<()> {
    let (own, depth) = (worker.clone(), depth.clone());
    worker.call(move |_| {
        depth.max.fetch_max(own.queued(), Ordering::SeqCst);
        depth.runs.fetch_add(1, Ordering::SeqCst);
        thread::sleep(cost);
        Ok(())
    })
}

fn spawn(name: &str, frame: Duration) -> (Worker<Device>, Arc<AtomicUsize>) {
    let frames = Arc::new(AtomicUsize::new(0));
    (Worker::spawn(name, Device { frame, frames: frames.clone() }), frames)
}

fn wait_for(worker: &Worker<Device>, queued: usize) {
    let end = Instant::now() + Duration::from_secs(5);
    while worker.queued() != queued {
        assert!(Instant::now() < end, "{} queued, {queued} expected", worker.queued());
        thread::sleep(Duration::from_millis(1));
    }
}

/// The worst case, with no timing in it: every request is sent while the thread is held. Each caller that does not
/// wait for the one before (the interface's previews are not awaited) adds one request to the queue, and the focus
/// switch of app profiles waits behind all of them.
#[test]
fn opus_worker_every_caller_that_does_not_wait_adds_one_to_the_queue() {
    let (worker, _) = spawn("opus-depth-held", Duration::ZERO);
    let depth = Arc::new(Depth::default());
    let (release, hold) = mpsc::channel::<()>();
    let (started_tx, started) = mpsc::channel::<()>();
    let held = worker.clone();
    let holder = thread::spawn(move || {
        held.call(move |_| {
            started_tx.send(()).ok();
            hold.recv().ok();
            Ok(())
        })
    });
    started.recv_timeout(Duration::from_secs(5)).expect("the thread is held");
    let mut callers = Vec::new();
    for n in 0..100 {
        let (own, depth) = (worker.clone(), depth.clone());
        callers.push(thread::spawn(move || request(&own, &depth, Duration::ZERO)));
        // One at a time, so that the order in the queue is the order of sending.
        wait_for(&worker, n + 1);
    }
    let order = Arc::new(AtomicUsize::new(0));
    let (focus_worker, focus_depth, focus_order) = (worker.clone(), depth.clone(), order.clone());
    let focus = thread::spawn(move || {
        let runs = focus_depth.clone();
        focus_worker.call(move |_| {
            focus_order.store(runs.runs.load(Ordering::SeqCst), Ordering::SeqCst);
            Ok(())
        })
    });
    wait_for(&worker, 101);
    println!("held: 100 previews and 1 focus switch sent while the thread was busy: {} queued", worker.queued());
    release.send(()).unwrap();
    holder.join().unwrap().unwrap();
    callers.into_iter().for_each(|c| c.join().unwrap().unwrap());
    focus.join().unwrap().unwrap();
    println!(
        "held: deepest queue seen by a request as it started: {}; the focus switch ran after {} previews",
        depth.max.load(Ordering::SeqCst),
        order.load(Ordering::SeqCst)
    );
    assert_eq!(depth.max.load(Ordering::SeqCst), 100, "the first preview had 99 previews and the switch behind it");
    assert_eq!(order.load(Ordering::SeqCst), 100, "first in, first out: the switch waits for every preview");
    assert_eq!(worker.queued(), 0);
}

/// The loads as they come: 50 quick changes of focus from app profiles' own thread (it waits for each switch), 100
/// DPI previews sent every 5 ms without waiting (the slider sends one per pause of 150 ms; this is far faster), and
/// a lighting effect at 30 frames a second in the tick. Timing decides the depths here, so they are printed, and
/// only their bounds are checked.
#[test]
fn opus_worker_queue_depth_under_focus_changes_previews_and_a_lighting_effect() {
    let (worker, frames) = spawn("opus-depth-mixed", Duration::from_millis(2));
    let depth = Arc::new(Depth::default());
    let started = Instant::now();
    let (focus_worker, focus_depth) = (worker.clone(), depth.clone());
    let focus = thread::spawn(move || {
        let mut slowest = Duration::ZERO;
        for _ in 0..50 {
            let asked = Instant::now();
            request(&focus_worker, &focus_depth, Duration::from_millis(8)).unwrap();
            slowest = slowest.max(asked.elapsed());
            thread::sleep(Duration::from_millis(10));
        }
        slowest
    });
    let mut previews = Vec::new();
    for _ in 0..100 {
        let (worker, depth) = (worker.clone(), depth.clone());
        previews.push(thread::spawn(move || request(&worker, &depth, Duration::from_millis(4))));
        thread::sleep(Duration::from_millis(5));
    }
    let slowest_switch = focus.join().unwrap();
    previews.into_iter().for_each(|p| p.join().unwrap().unwrap());
    let max = depth.max.load(Ordering::SeqCst);
    println!(
        "mixed: {} requests in {} ms, {} lighting frames; deepest queue {max}; slowest focus switch {} ms",
        depth.runs.load(Ordering::SeqCst),
        started.elapsed().as_millis(),
        frames.load(Ordering::Relaxed),
        slowest_switch.as_millis()
    );
    assert_eq!(depth.runs.load(Ordering::SeqCst), 150);
    // At most one request from each caller that is waiting: app profiles' thread and every preview not answered yet.
    assert!(max <= 100, "{max}");
    assert_eq!(worker.queued(), 0);
}

/// Previews sent one after another, each waiting for the one before (as a caller that awaits them would): the
/// queue never holds more than the one request on its way.
#[test]
fn opus_worker_a_caller_that_waits_keeps_the_queue_empty() {
    let (worker, _) = spawn("opus-depth-sequential", Duration::from_millis(2));
    let depth = Arc::new(Depth::default());
    for _ in 0..100 {
        request(&worker, &depth, Duration::from_millis(1)).unwrap();
    }
    println!("sequential: deepest queue {}", depth.max.load(Ordering::SeqCst));
    assert_eq!(depth.max.load(Ordering::SeqCst), 0, "nothing waits behind a request when its caller waits for it");
}
