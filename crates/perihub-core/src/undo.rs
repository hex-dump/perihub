//! The undo of an experimental write, the same for every device that has one (Logitech mice with onboard memory,
//! the G300, the devices of other brands).
//!
//! Before the first byte is sent the device's state is backed up, and a mark, `pending-undo` in the device's backup
//! folder, names that backup. The interface counts down 15 seconds and asks whether to keep the change; the core puts
//! the backup back by itself 20 seconds after the write unless the change is kept. If PeriHub is closed, or the
//! device unplugged, before either, the mark is still there the next time the device is opened, and the backup goes
//! back then, on a connection that may send it, unless the mark is older than a day.
//!
//! What putting a backup back means is the device's own business: this module only keeps the backup's id, the
//! countdown and the mark.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

/// The interface counts down 15 seconds: the core undoes a change that was not kept a bit later.
pub const UNDO_AFTER: Duration = Duration::from_secs(20);
/// A change that was not kept is undone when the device is opened again, but not a day later: by then the backup is
/// too old to put back blindly.
pub const PENDING_UNDO_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// The mark of a change that was neither kept nor undone yet, in the device's backup folder.
pub const PENDING_FILE: &str = "pending-undo";

/// What a device found when it was opened.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    /// Nothing to undo, or a mark too old to act on (dropped).
    Nothing,
    /// A change to undo, but this connection may not send it: the mark stays for one that may.
    Waits,
    /// A change to undo now: its backup is the one to put back, and these are the lines the device wrote after the
    /// backup's id when it armed the undo.
    Undo(Vec<String>),
}

/// The undo of the last experimental write to one device.
#[derive(Debug)]
pub struct Undo {
    /// The device's backup folder.
    folder: PathBuf,
    /// The backup taken before the last write, to put back.
    backup: Option<String>,
    /// When the change is undone unless it is kept.
    at: Option<Instant>,
}

impl Undo {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, backup: None, at: None }
    }

    pub fn mark_path(&self) -> PathBuf {
        self.folder.join(PENDING_FILE)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Arms the undo of a write that is about to start, from the backup `id` just taken: the mark goes to the disk
    /// first, so that a write that stops halfway is undone too, also after PeriHub was closed; then the countdown.
    /// `extra`: what else the device needs to undo it after a restart (one line each).
    pub fn arm(&mut self, id: String, extra: &[&str]) -> Result<()> {
        let mut mark = id.clone();
        for line in extra {
            mark.push('\n');
            mark.push_str(line);
        }
        std::fs::write(self.mark_path(), mark)?;
        self.backup = Some(id);
        self.at = Some(Instant::now() + UNDO_AFTER);
        Ok(())
    }

    /// The user keeps the change. Returns whether it was still counting down.
    pub fn keep(&mut self) -> bool {
        let counting = self.at.take().is_some();
        let _ = std::fs::remove_file(self.mark_path());
        counting
    }

    /// The countdown is running: the change is neither kept nor undone yet.
    pub fn counting_down(&self) -> bool {
        self.at.is_some()
    }

    /// The countdown has run out: time to undo. Not while read-only mode is on: nothing can be sent then, and an undo
    /// that was tried anyway would be given up (see [`Self::begin`]) with the change still in the device. It stays
    /// due, and goes through at the first look after the mode is off.
    pub fn due(&self) -> bool {
        self.at.is_some_and(|at| Instant::now() >= at) && !crate::writes::read_only()
    }

    /// How long a device thread may wait before it looks again: `longest`, or less if the countdown ends sooner. A
    /// countdown that ran out in read-only mode does not make it spin: it looks again after `longest`.
    pub fn wait(&self, longest: Duration) -> Duration {
        match self.at {
            Some(at) => {
                let left = at.saturating_duration_since(Instant::now());
                if left.is_zero() && crate::writes::read_only() { longest } else { longest.min(left) }
            }
            None => longest,
        }
    }

    /// The backup an undo puts back. The countdown stops: an undo that fails is not tried again by itself, but the
    /// mark stays for the next opening. In read-only mode nothing is begun, and the countdown goes on.
    pub fn begin(&mut self) -> Result<String> {
        crate::writes::refuse_if_read_only()?;
        self.at = None;
        self.backup.clone().ok_or_else(|| Error::Invalid("nothing to undo".into()))
    }

    /// The backup was put back: nothing is left to undo.
    pub fn done(&mut self) {
        self.backup = None;
        self.at = None;
        let _ = std::fs::remove_file(self.mark_path());
    }

    /// When the device is opened: a change that was neither kept nor undone is undone now (`Opened::Undo`, with the
    /// backup ready for [`Self::begin`]) if `can_send`, and waits with its mark otherwise. A mark older than
    /// [`PENDING_UNDO_MAX_AGE`] is dropped. `who`: the device, for the log.
    pub fn on_open(&mut self, can_send: bool, who: &str) -> Opened {
        let path = self.mark_path();
        let Ok(text) = std::fs::read_to_string(&path) else { return Opened::Nothing };
        let mut lines = text.lines();
        let id = lines.next().unwrap_or_default().trim().to_string();
        let extra = lines.map(|l| l.trim().to_string()).collect();
        if is_too_old(&id, SystemTime::now()) {
            log::warn!("a change to the {who} that was not kept is too old to undo now: backup {id} left alone");
            let _ = std::fs::remove_file(&path);
            return Opened::Nothing;
        }
        // In read-only mode the undo waits, with its backup, for a connection that may send it.
        if !can_send || crate::writes::read_only() {
            return Opened::Waits;
        }
        log::warn!("a change to the {who} was not kept before PeriHub closed or it was unplugged: undoing it");
        self.backup = Some(id);
        Opened::Undo(extra)
    }

    /// The countdown runs out now (tests).
    #[cfg(test)]
    pub fn expire(&mut self) {
        self.at = Some(Instant::now());
    }

    #[cfg(test)]
    pub fn backup(&self) -> Option<&str> {
        self.backup.as_deref()
    }
}

/// A backup id starts with the Unix time it was taken at, in seconds. One that does not is too old: nothing is put
/// back from a backup whose age is unknown.
fn is_too_old(id: &str, now: SystemTime) -> bool {
    let stamp = id.split('-').next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let now = now.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    now.saturating_sub(stamp) > PENDING_UNDO_MAX_AGE.as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("perihub-test-undo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn now_id(label: &str) -> String {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        format!("{secs}-{label}")
    }

    #[test]
    fn an_armed_undo_counts_down_and_keeping_it_removes_the_mark() {
        let dir = folder("keep");
        let mut undo = Undo::new(dir.clone());
        assert!(!undo.counting_down() && !undo.due());
        assert!(undo.begin().is_err(), "nothing to undo yet");
        undo.arm(now_id("profile1"), &[]).unwrap();
        assert!(undo.counting_down() && !undo.due());
        assert!(undo.mark_path().exists());
        assert!(undo.wait(Duration::from_secs(60)) <= UNDO_AFTER);
        assert_eq!(undo.wait(Duration::from_secs(1)), Duration::from_secs(1));
        assert!(undo.keep());
        assert!(!undo.counting_down() && !undo.mark_path().exists());
        assert!(!undo.keep(), "kept already");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Read-only mode goes on during the countdown: the undo cannot be sent, so it is not tried (and not given up) until
    /// the mode is off, and a device thread does not spin on a countdown that has run out.
    #[test]
    fn an_undo_that_runs_out_in_read_only_mode_waits_for_it_to_go_off() {
        let dir = folder("read-only");
        let mut undo = Undo::new(dir.clone());
        let id = now_id("profile1");
        undo.arm(id.clone(), &[]).unwrap();
        undo.expire();
        {
            let _read_only = crate::writes::test::read_only_mode();
            assert!(!undo.due(), "an undo is not tried while nothing can be sent");
            assert_eq!(undo.wait(Duration::from_secs(2)), Duration::from_secs(2), "the thread would spin");
            assert!(matches!(undo.begin(), Err(Error::ReadOnly)));
            assert!(undo.counting_down() && undo.mark_path().exists(), "the undo was given up");
        }
        assert!(undo.due());
        assert_eq!(undo.begin().unwrap(), id);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_undo_that_fails_keeps_its_mark_for_the_next_opening() {
        let dir = folder("fails");
        let mut undo = Undo::new(dir.clone());
        let id = now_id("settings");
        undo.arm(id.clone(), &["save", "2"]).unwrap();
        undo.expire();
        assert!(undo.due());
        assert_eq!(undo.begin().unwrap(), id);
        assert!(!undo.counting_down(), "not tried again by itself");
        assert!(undo.mark_path().exists(), "the next opening tries again");

        // Opened again: read-only first, then on a connection that may send it.
        let mut reopened = Undo::new(dir.clone());
        assert_eq!(reopened.on_open(false, "test device"), Opened::Waits);
        assert!(reopened.mark_path().exists() && reopened.backup().is_none());
        assert_eq!(reopened.on_open(true, "test device"), Opened::Undo(vec!["save".into(), "2".into()]));
        assert_eq!(reopened.begin().unwrap(), id);
        reopened.done();
        assert!(!reopened.mark_path().exists());
        assert_eq!(reopened.on_open(true, "test device"), Opened::Nothing);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_mark_older_than_a_day_or_without_a_time_is_dropped() {
        let dir = folder("old");
        let mut undo = Undo::new(dir.clone());
        for id in ["1000-profile1", "garbage", ""] {
            std::fs::write(undo.mark_path(), id).unwrap();
            assert_eq!(undo.on_open(true, "test device"), Opened::Nothing, "{id:?}");
            assert!(!undo.mark_path().exists(), "{id:?}");
            assert!(undo.backup().is_none());
        }
        let now = SystemTime::now();
        let secs = now.duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert!(!is_too_old(&format!("{}-profile1-2", secs - 60), now), "a backup's second number is no time");
        assert!(is_too_old(&format!("{}-profile1", secs - PENDING_UNDO_MAX_AGE.as_secs() - 1), now));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
