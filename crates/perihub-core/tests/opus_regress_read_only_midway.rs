//! Read-only mode goes on between two requests to a device, never in the middle of one: a save of several sectors, with
//! its read-back and its undo, goes out whole or not at all (see `writes::operation`). This file is a program of its
//! own, with one test, because it turns the mode on for the whole process.

use std::sync::mpsc;
use std::time::Duration;

use perihub_core::Result;
use perihub_core::worker::{DeviceTask, Worker};
use perihub_core::writes;

/// What the periodic task needs to run once: where to say it started, where to wait to go on, where to say what was sent.
type Steps = (mpsc::Sender<()>, mpsc::Receiver<()>, mpsc::Sender<Vec<bool>>);

/// A device whose periodic task is the compound operation: two writes with a wait in between.
struct Periodic {
    steps: Option<Steps>,
}

impl DeviceTask for Periodic {
    fn tick(&mut self) -> Result<Duration> {
        if let Some((started, go, done)) = self.steps.take() {
            let mut sent = vec![writes::send("opus test device", "tick step 1", &[1], || Ok(())).is_ok()];
            started.send(()).unwrap();
            go.recv().unwrap();
            sent.push(writes::send("opus test device", "tick step 2", &[2], || Ok(())).is_ok());
            done.send(sent).unwrap();
        }
        Ok(Duration::from_secs(3600))
    }
}

fn step(n: u8) -> bool {
    writes::send("opus test device", &format!("step {n}"), &[n], || Ok(())).is_ok()
}

#[test]
fn read_only_mode_goes_on_between_two_requests_never_in_the_middle_of_one() {
    assert!(!writes::read_only());

    // A request of three writes, the last two after read-only mode was asked for.
    let worker = Worker::spawn("opus-request", Periodic { steps: None });
    let (started_tx, started) = mpsc::channel();
    let (go_tx, go) = mpsc::channel::<()>();
    let in_the_worker = worker.clone();
    let request = std::thread::spawn(move || {
        in_the_worker.call(move |_| {
            let mut sent = vec![step(1)];
            started_tx.send(()).unwrap();
            go.recv().unwrap();
            sent.extend([step(2), step(3)]);
            Ok(sent)
        })
    });
    started.recv().unwrap();
    let asked = std::thread::spawn(|| writes::set_read_only(true));
    // Long enough for the change to be waiting for the request: it must not get ahead of it.
    std::thread::sleep(Duration::from_millis(100));
    assert!(!writes::read_only(), "read-only mode went on in the middle of a request");
    go_tx.send(()).unwrap();
    assert_eq!(request.join().unwrap().unwrap(), [true, true, true], "the request was cut in two");
    asked.join().unwrap();
    assert!(writes::read_only());

    // The next request is refused, whole.
    assert_eq!(worker.call(|_| Ok(vec![step(1), step(2)])).unwrap(), [false, false]);
    assert!(writes::entries().iter().any(|e| e.result == writes::REFUSED));

    // And when the mode is off, requests go out again.
    writes::set_read_only(false);
    assert_eq!(worker.call(|_| Ok(vec![step(1)])).unwrap(), [true]);

    // The same for the periodic task of a device, which holds the mode the same way.
    let (started_tx, started) = mpsc::channel();
    let (go_tx, go) = mpsc::channel::<()>();
    let (done_tx, done) = mpsc::channel();
    let _periodic = Worker::spawn("opus-tick", Periodic { steps: Some((started_tx, go, done_tx)) });
    started.recv().unwrap();
    let asked = std::thread::spawn(|| writes::set_read_only(true));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!writes::read_only(), "read-only mode went on in the middle of a tick");
    go_tx.send(()).unwrap();
    assert_eq!(done.recv_timeout(Duration::from_secs(5)).unwrap(), [true, true], "the tick was cut in two");
    asked.join().unwrap();
    assert!(writes::read_only());
    writes::set_read_only(false);
}
