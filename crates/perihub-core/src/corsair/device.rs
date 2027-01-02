//! A Corsair mouse or keyboard on its own thread: what PeriHub reads from it, experimental
//! lighting, and (on Bragi mice) experimental DPI and polling rate settings.
//!
//! Experimental lighting lasts for the session only. It puts the device in software mode, which
//! PeriHub keeps with a keep-alive, and gives it back to its own settings (hardware mode) when it
//! is turned off, when the thread stops (unplugged, PeriHub quitting) and as soon as a command
//! fails, so that PeriHub never holds a device it can no longer talk to.
//!
//! Experimental DPI and polling rate changes on mice keep the mouse in its current mode (never
//! switching to software mode), back up the previous setting to disk, verify by read-back (undoing
//! at once on mismatch), and undo automatically after 20 seconds (15 seconds in the interface) or
//! on shutdown/reopen unless the user keeps them.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::models::{CorsairModel, DpiRange, Kind};
use super::{
    BragiDevice, DpiProperty, DpiWrite, LightingFormat, MODE_HARDWARE, MODE_SOFTWARE, MODE_TOURNAMENT, polling_code,
    polling_hz, property,
};
use crate::color::Rgb;
use crate::config;
use crate::error::{Error, Result};
use crate::undo::{Opened, Undo};
use crate::worker::DeviceTask;

/// How often the keep-alive is sent while PeriHub drives the lighting.
const KEEP_ALIVE: Duration = Duration::from_secs(20);
/// Nothing to do while experimental lighting is off: the thread only wakes up for requests.
const IDLE: Duration = Duration::from_secs(60);
/// After lighting is turned on, the device is given back unless the user confirms that it still
/// works (see [`CorsairTask::keep_lighting`]). The interface counts down 15 seconds and turns
/// it off itself; this is the fallback if the window was closed or stopped answering.
const CONFIRM_WITHIN: Duration = Duration::from_secs(20);
/// How often PeriHub checks that a device behind a receiver is still connected.
const PRESENCE_CHECK: Duration = Duration::from_secs(5);
/// How long after a polling rate write a USB reconnect carrying the requested rate is treated as
/// the continuation of that trial (rather than an abandoned unconfirmed change to undo at once).
const RECONNECT_WINDOW_SECS: u64 = 15;
const SETTINGS_FILE: &str = "settings.json";
/// Upper bound accepted when restoring a DPI value from a backup file on disk.
const MAX_BACKUP_DPI: u16 = 33_000;

/// Why a pending undo is waiting in this session (keeps `tick()` from retrying failed or cable-only
/// undos on every poll).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingUndoState {
    /// No pending undo waiting on this session.
    None,
    /// Waiting for read-only mode to turn off or conflicting Corsair programs to quit.
    WaitingForEnv,
    /// Polling-rate pending undo encountered while behind a wireless receiver: needs the USB cable.
    NeedsCable,
    /// An undo attempt failed in this session: never retried automatically (mark stays on disk for next open).
    Failed,
}

/// Which experimental setting is currently waiting for confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialSetting {
    Dpi,
    PollingRate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SettingBackup {
    kind: TrialSetting,
    dpi_x: Option<u16>,
    dpi_y: Option<u16>,
    polling_hz: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorsairInfo {
    pub product_id: u16,
    pub model: String,
    pub kind: Kind,
    /// A tester confirmed this model on real hardware (see `confirmed`).
    pub tested: bool,
    /// PeriHub only reads this model (see `models::READ_ONLY`): its lighting is not offered, and refused if asked for.
    pub read_only: bool,
    /// Connected through its wireless receiver: the receiver's USB product id.
    pub receiver: Option<u16>,
    pub leds: u8,
    pub firmware: Option<String>,
    /// 1 = hardware (its own settings), 2 = software (a program drives it), as read at connection.
    pub mode: Option<u8>,
    pub polling_hz: Option<u16>,
    pub dpi: Option<u16>,
    /// Behind a receiver: the battery level in percent, as read at connection.
    pub battery: Option<u8>,
    /// What could not be read, for test reports.
    pub read_errors: Vec<String>,
    /// A keyboard's physical layout, read from it (property 0x41).
    pub layout: Option<crate::kblayout::DeviceLayout>,
    /// The colour PeriHub shows on every LED, while experimental lighting is on.
    pub lighting: Option<Rgb>,
    /// Documented DPI range when experimental DPI changes are available on this mouse.
    pub dpi_limits: Option<DpiRange>,
    /// Documented USB-cable polling rates in Hz when experimental polling rate changes are available.
    pub polling_rates_hz: Vec<u16>,
    /// An experimental DPI or polling rate change is counting down to undo unless kept.
    pub on_trial: bool,
    /// Which experimental setting is currently on trial.
    pub trial_setting: Option<TrialSetting>,
    /// A previous unconfirmed DPI or polling rate change is still waiting to be undone.
    pub pending_undo: bool,
    /// The mouse disconnected on USB while applying a polling rate change and is expected to reconnect.
    pub reconnecting: bool,
    /// Every request and answer of the reading when PeriHub connected, in full, as a transcript
    /// (`crate::replay`) in JSON, for test reports.
    pub transcript: String,
}

pub struct CorsairTask {
    dev: BragiDevice,
    pub info: CorsairInfo,
    /// How this model takes its lighting.
    format: LightingFormat,
    /// Which DPI property answered on open (`0x21`/`0x22` vs `0x20`), or `None` if unreadable / keyboard.
    dpi_property: Option<DpiProperty>,
    /// Backup folder and undo state for experimental DPI / polling rate changes.
    backups: PathBuf,
    undo: Undo,
    last_keep_alive: Instant,
    /// When lighting is turned off unless the user confirms that the device still works.
    confirm_by: Option<Instant>,
    /// Behind a receiver: its channel, and when PeriHub last checked that it is still connected.
    channel: Option<u8>,
    last_presence_check: Instant,
    /// Finds conflicting Corsair programs (iCUE, OpenRGB, ckb-next, OpenLinkHub); tests may override.
    programs: fn() -> Vec<&'static str>,
    /// Set when the mouse dropped off USB during a polling rate change/undo: `Drop` must leave the
    /// `pending-undo` mark on disk for the reconnecting handle rather than writing to a dead handle.
    reconnecting: bool,
    /// Tracks why `info.pending_undo` is set so `tick()` only retries when waiting on env changes.
    pending_undo_state: PendingUndoState,
    closed: bool,
}

fn dpi_mismatch_message(prefix: &str, got_x: u16, got_y: Option<u16>, want_x: u16, want_y: Option<u16>) -> String {
    if let (Some(gy), Some(wy)) = (got_y, want_y)
        && (got_x != gy || want_x != wy)
    {
        format!("{prefix} {got_x} x {gy} DPI instead of {want_x} x {wy}")
    } else {
        format!("{prefix} {got_x} DPI instead of {want_x}")
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn default_backups_dir(product_id: u16) -> PathBuf {
    #[cfg(test)]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("perihub-corsair-test-{product_id:04x}-{}-{n}", std::process::id()))
    }
    #[cfg(not(test))]
    {
        config::config_dir().join("backups").join(format!("corsair-{product_id:04x}"))
    }
}

impl CorsairTask {
    /// Reads what it can without changing anything. A device that answers nothing at all is an error.
    pub fn open(dev: BragiDevice, model: &'static CorsairModel) -> Result<Self> {
        let backups = default_backups_dir(model.product_id);
        Self::open_core(dev, model, None, backups, None, crate::conflicts::corsair_programs_running, false)
    }

    /// Opens a USB-cable Corsair device for the manager, using the real backup folder and finishing
    /// any pending undo from a previous unconfirmed change or polling-rate USB reconnect.
    pub fn open_managed(dev: BragiDevice, model: &'static CorsairModel, unit: Option<String>) -> Result<Self> {
        let backups = config::config_dir().join("backups").join(format!("corsair-{:04x}", model.product_id));
        Self::open_core(dev, model, None, backups, unit, crate::conflicts::corsair_programs_running, true)
    }

    /// Opens the device on `channel` of a receiver (see [`CorsairTask::open`]).
    pub fn open_behind(dev: BragiDevice, model: &'static CorsairModel, receiver: u16, channel: u8) -> Result<Self> {
        let backups = default_backups_dir(model.product_id);
        Self::open_behind_core(
            dev,
            model,
            receiver,
            channel,
            backups,
            None,
            crate::conflicts::corsair_programs_running,
            false,
        )
    }

    /// Opens a receiver-backed Corsair device for the manager, finishing any pending undo.
    pub fn open_behind_managed(
        dev: BragiDevice,
        model: &'static CorsairModel,
        receiver: u16,
        channel: u8,
        unit: Option<String>,
    ) -> Result<Self> {
        let backups = config::config_dir().join("backups").join(format!("corsair-{:04x}", model.product_id));
        Self::open_behind_core(
            dev,
            model,
            receiver,
            channel,
            backups,
            unit,
            crate::conflicts::corsair_programs_running,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn open_behind_core(
        dev: BragiDevice,
        model: &'static CorsairModel,
        receiver: u16,
        channel: u8,
        backups: PathBuf,
        unit: Option<String>,
        programs: fn() -> Vec<&'static str>,
        finish_undo: bool,
    ) -> Result<Self> {
        Self::open_core(dev, model, Some((receiver, channel)), backups, unit, programs, finish_undo)
    }

    #[allow(clippy::too_many_arguments)]
    fn open_core(
        mut dev: BragiDevice,
        model: &'static CorsairModel,
        receiver: Option<(u16, u8)>,
        backups: PathBuf,
        unit: Option<String>,
        programs: fn() -> Vec<&'static str>,
        finish_undo: bool,
    ) -> Result<Self> {
        if let Some((_, channel)) = receiver {
            dev.set_channel(channel);
        }
        dev.set_label(format!("Corsair {}", model.name));
        let mut errors = Vec::new();
        let mut answered = false;
        let mut note = |what: &str, error: Error, answered: &mut bool| {
            if !matches!(error, Error::Timeout | Error::Hid(_)) {
                *answered = true;
            }
            errors.push(format!("{what}: {error}"));
        };
        let firmware = match dev.firmware() {
            Ok(v) => Some(v).inspect(|_| answered = true),
            Err(e) => {
                note("firmware", e, &mut answered);
                None
            }
        };
        let mut read = |what: &str, prop: u8, answered: &mut bool| match dev.property(prop) {
            Ok(v) => {
                *answered = true;
                Some(v)
            }
            Err(e) => {
                note(what, e, answered);
                None
            }
        };
        let mode = read("mode", property::MODE, &mut answered).map(|v| v as u8);
        let polling = read("polling rate", property::POLLING, &mut answered);
        // Mice have no layout.
        let layout = if model.kind == Kind::Keyboard {
            read("physical layout", property::PHYSICAL_LAYOUT, &mut answered).map(crate::kblayout::corsair)
        } else {
            None
        };
        drop(read);
        // Keyboards have no DPI. Some mice have one DPI property (0x20) for both axes instead of DPI_X (0x21):
        // only record an error if both fail, so a mouse that answers on 0x20 does not show a spurious read error.
        let (dpi, dpi_property) = if model.kind == Kind::Mouse {
            match dev.property(property::DPI_X) {
                Ok(v) => {
                    answered = true;
                    let valid = u16::try_from(v).ok().filter(|&d| d > 0);
                    (Some(v), valid.map(|_| DpiProperty::Xy))
                }
                Err(first_err) => {
                    if !matches!(first_err, Error::Timeout | Error::Hid(_)) {
                        answered = true;
                    }
                    match dev.property(property::DPI) {
                        Ok(v) => {
                            answered = true;
                            let valid = u16::try_from(v).ok().filter(|&d| d > 0);
                            (Some(v), valid.map(|_| DpiProperty::Combined))
                        }
                        Err(e) => {
                            note("DPI", first_err, &mut answered);
                            note("DPI (0x20)", e, &mut answered);
                            (None, None)
                        }
                    }
                }
            }
        } else {
            (None, None)
        };
        if !answered {
            return Err(Error::Protocol(format!("the device did not answer ({})", errors.join("; "))));
        }
        let battery = if receiver.is_some() {
            match dev.property(property::BATTERY) {
                Ok(v) => Some((v / 10).min(100) as u8),
                Err(e) => {
                    errors.push(format!("battery: {e}"));
                    None
                }
            }
        } else {
            None
        };
        let tournament_mode = mode == Some(MODE_TOURNAMENT);
        if tournament_mode {
            log::info!(
                "Corsair {}: operating mode 7 (physical Tournament Switch active); keeping this connection read-only",
                model.name
            );
        }
        let read_only = super::models::reads_only(model.product_id) || tournament_mode;
        let polling_hz = polling.and_then(polling_hz);
        let dpi_limits =
            if model.kind == Kind::Mouse && !read_only && dpi_property.is_some() { model.dpi } else { None };
        let polling_rates_hz = if model.kind == Kind::Mouse && !read_only && receiver.is_none() && polling_hz.is_some()
        {
            model.polling_rates_hz.to_vec()
        } else {
            Vec::new()
        };
        let mut info = CorsairInfo {
            product_id: model.product_id,
            model: model.name.into(),
            kind: model.kind,
            tested: crate::confirmed::usb_confirmed(super::CORSAIR, model.product_id),
            read_only,
            receiver: receiver.map(|(id, _)| id),
            leds: model.leds,
            firmware,
            mode,
            polling_hz,
            dpi: dpi.map(|v| v as u16),
            battery,
            read_errors: errors,
            lighting: None,
            layout,
            dpi_limits,
            polling_rates_hz,
            on_trial: false,
            trial_setting: None,
            pending_undo: false,
            reconnecting: false,
            transcript: String::new(),
        };
        log::info!(
            "Corsair {}: firmware {}, mode {:?}, {:?} Hz, {:?} DPI, unreadable: {:?}",
            info.model,
            info.firmware.as_deref().unwrap_or("?"),
            info.mode,
            info.polling_hz,
            info.dpi,
            info.read_errors
        );
        if receiver.is_some() {
            log::info!("Corsair {}: battery {:?}%", info.model, info.battery);
        }
        let device = crate::replay::Device {
            vendor_id: format!("{:04x}", super::CORSAIR),
            product_id: format!("{:04x}", model.product_id),
            name: format!("Corsair {}", model.name),
        };
        info.transcript = dev.transcript(device).to_json();
        dev.stop_recording();
        let undo = Undo::new(backups.clone(), unit);
        let mut task = Self {
            dev,
            info,
            format: model.lighting,
            dpi_property,
            backups,
            undo,
            last_keep_alive: Instant::now(),
            confirm_by: None,
            channel: receiver.map(|(_, ch)| ch),
            last_presence_check: Instant::now(),
            programs,
            reconnecting: false,
            pending_undo_state: PendingUndoState::None,
            closed: false,
        };
        if finish_undo {
            task.finish_pending_undo();
        }
        Ok(task)
    }

    fn set_pending_undo(&mut self, state: PendingUndoState) {
        self.pending_undo_state = state;
        self.info.pending_undo = state != PendingUndoState::None;
    }

    fn mark_rollback_failed(&mut self) {
        self.info.on_trial = false;
        self.info.trial_setting = None;
        if self.pending_undo_state == PendingUndoState::None {
            let state = if crate::writes::read_only() || !(self.programs)().is_empty() {
                PendingUndoState::WaitingForEnv
            } else {
                PendingUndoState::Failed
            };
            self.set_pending_undo(state);
        }
    }

    fn refuse_if_tournament_mode(&self) -> Result<()> {
        if self.info.mode == Some(MODE_TOURNAMENT) {
            let noun = if self.info.kind == Kind::Keyboard { "keyboard" } else { "mouse" };
            return Err(Error::Invalid(format!(
                "the {noun}'s physical Tournament Switch appears to be on (mode 7): turn it off and reconnect to change settings"
            )));
        }
        Ok(())
    }

    fn refuse_if_other_programs(&self) -> Result<()> {
        let others = (self.programs)();
        if !others.is_empty() {
            return Err(Error::Invalid(format!(
                "quit {} first: two programs driving the same Corsair device can leave it unable to click or type",
                others.join(" and ")
            )));
        }
        Ok(())
    }

    fn write_backup(&self, backup: &SettingBackup) -> Result<String> {
        let json = serde_json::to_vec_pretty(backup)?;
        let dir = config::write_backup_in(&self.backups, "settings", &[(SETTINGS_FILE, &json)])?;
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        log::info!("Corsair {} backup saved: {id}", self.info.model);
        Ok(id)
    }

    fn read_dpi_axes(&mut self, prop: DpiProperty) -> Result<(u16, Option<u16>)> {
        match prop {
            DpiProperty::Combined => {
                let raw = self.dev.property(property::DPI)?;
                let dpi = u16::try_from(raw)
                    .ok()
                    .filter(|&d| d > 0)
                    .ok_or_else(|| Error::Protocol(format!("unexpected DPI value {raw}")))?;
                Ok((dpi, None))
            }
            DpiProperty::Xy => {
                let raw_x = self.dev.property(property::DPI_X)?;
                let raw_y = self
                    .dev
                    .property(property::DPI_Y)
                    .map_err(|e| Error::Protocol(format!("could not read Y-axis DPI (0x22): {e}")))?;
                let x = u16::try_from(raw_x)
                    .ok()
                    .filter(|&d| d > 0)
                    .ok_or_else(|| Error::Protocol(format!("unexpected X-axis DPI value {raw_x}")))?;
                let y = u16::try_from(raw_y)
                    .ok()
                    .filter(|&d| d > 0)
                    .ok_or_else(|| Error::Protocol(format!("unexpected Y-axis DPI value {raw_y}")))?;
                Ok((x, Some(y)))
            }
        }
    }

    fn write_dpi_raw(&mut self, prop: DpiProperty, x: u16, y: u16) -> Result<()> {
        let min = x.min(y);
        let max = x.max(y);
        self.dev.set_dpi_allowed(Some(DpiWrite { property: prop, min, max }));
        let result = match prop {
            DpiProperty::Combined => self.dev.set_dpi_combined(x),
            DpiProperty::Xy => self.dev.set_dpi_xy(x, y),
        };
        self.dev.set_dpi_allowed(None);
        result
    }

    /// Writes DPI and reports whether the error happened on the very first `SET` command (`0x20`,
    /// or `0x21` before `0x22` was sent).
    fn write_dpi_first_checked(&mut self, prop: DpiProperty, x: u16, y: u16) -> std::result::Result<(), (Error, bool)> {
        let min = x.min(y);
        let max = x.max(y);
        self.dev.set_dpi_allowed(Some(DpiWrite { property: prop, min, max }));
        let result = match prop {
            DpiProperty::Combined => self.dev.set_dpi_combined(x).map_err(|e| (e, true)),
            DpiProperty::Xy => self
                .dev
                .set_dpi_x(x)
                .map_err(|e| (e, true))
                .and_then(|()| self.dev.set_dpi_y(y).map_err(|e| (e, false))),
        };
        self.dev.set_dpi_allowed(None);
        result
    }

    fn write_polling_raw(&mut self, code: u8, max_code: u8) -> Result<()> {
        self.dev.set_polling_allowed(Some(max_code));
        let result = self.dev.set_polling_code(code);
        self.dev.set_polling_allowed(None);
        result
    }

    /// Sets the mouse DPI (experimental), keeping the mouse in its current mode. Backs up the
    /// current DPI, writes only the property that answered on open (`0x20`, or `0x21`+`0x22` after
    /// verifying X == Y), verifies by read-back (undoing immediately on mismatch), and arms the
    /// 20-second undo countdown (15 seconds in the interface).
    pub fn set_dpi(&mut self, dpi: u16) -> Result<CorsairInfo> {
        crate::writes::refuse_if_read_only()?;
        self.finish_waiting_undo();
        if self.info.kind != Kind::Mouse {
            return Err(Error::Invalid("DPI can only be changed on a Corsair mouse".into()));
        }
        self.refuse_if_tournament_mode()?;
        if self.info.read_only {
            return Err(Error::Invalid(format!("PeriHub only reads the {} for now", self.info.model)));
        }
        let (Some(limits), Some(dpi_prop)) = (self.info.dpi_limits, self.dpi_property) else {
            return Err(Error::Invalid(format!("PeriHub cannot change DPI on the {}", self.info.model)));
        };
        if self.info.pending_undo {
            return Err(Error::Invalid(
                "a previous unconfirmed change is still waiting to be undone on this mouse".into(),
            ));
        }
        if self.undo.counting_down() {
            return Err(Error::Invalid("keep or undo the previous change before changing another setting".into()));
        }
        self.refuse_if_other_programs()?;
        if dpi < limits.min || dpi > limits.max || !(dpi - limits.min).is_multiple_of(limits.step) {
            return Err(Error::Invalid(format!(
                "DPI {dpi} is outside the documented range ({}–{}, step {})",
                limits.min, limits.max, limits.step
            )));
        }

        let (before_x, before_y) = self.read_dpi_axes(dpi_prop)?;
        if let Some(y) = before_y
            && before_x != y
        {
            return Err(Error::Invalid(format!(
                "separate X and Y DPI are set on this mouse ({before_x} x {y}): PeriHub does not change DPI so Y is not overwritten"
            )));
        }
        if before_x == dpi {
            self.info.dpi = Some(dpi);
            return Ok(self.info.clone());
        }

        let backup =
            SettingBackup { kind: TrialSetting::Dpi, dpi_x: Some(before_x), dpi_y: before_y, polling_hz: None };
        let id = self.write_backup(&backup)?;
        self.undo.arm(id, &["dpi"])?;
        log::info!("Corsair {}: changing DPI from {before_x} to {dpi}", self.info.model);

        let write_err = match self.write_dpi_first_checked(dpi_prop, dpi, dpi) {
            Ok(()) => {
                let expected_y = matches!(dpi_prop, DpiProperty::Xy).then_some(dpi);
                match self.read_dpi_axes(dpi_prop) {
                    Ok((got_x, got_y)) if got_x == dpi && got_y == expected_y => None,
                    Ok((got_x, got_y)) => Some(Error::Protocol(dpi_mismatch_message(
                        "the mouse reads back",
                        got_x,
                        got_y,
                        dpi,
                        expected_y,
                    ))),
                    Err(e) => Some(e),
                }
            }
            // The very first SET (0x20 or 0x21) was refused cleanly by the mouse (e.g. status 0x05 in
            // hardware mode): verify the DPI is still unchanged and clear the mark without sending a
            // second doomed SET.
            Err((Error::Protocol(msg), true)) => {
                if let Ok((cur_x, cur_y)) = self.read_dpi_axes(dpi_prop)
                    && cur_x == before_x
                    && cur_y == before_y
                {
                    self.undo.done();
                    self.set_pending_undo(PendingUndoState::None);
                    return Err(Error::Protocol(msg));
                }
                Some(Error::Protocol(msg))
            }
            Err((e, _)) => Some(e),
        };
        if let Some(error) = write_err {
            return Err(match self.undo_settings() {
                Ok(_) => Error::Protocol(format!("{error}. The DPI from before ({before_x}) was put back.")),
                Err(undo_err) => {
                    self.mark_rollback_failed();
                    Error::Protocol(format!(
                        "{error}. Putting the settings from before back failed too ({undo_err}): unplug the mouse and plug it back in."
                    ))
                }
            });
        }
        self.undo.written();
        self.info.dpi = Some(dpi);
        self.info.on_trial = true;
        self.info.trial_setting = Some(TrialSetting::Dpi);
        Ok(self.info.clone())
    }

    /// Sets the mouse polling rate over its USB cable (experimental). Refused on keyboards, on
    /// wireless receivers, on models without documented polling writes, and while iCUE/etc. runs.
    /// Backs up the current rate, writes `0x01`, verifies by read-back (undoing on mismatch), and
    /// handles USB re-enumeration by resuming the 15-second confirmation when the mouse reconnects.
    pub fn set_polling_rate(&mut self, hz: u16) -> Result<CorsairInfo> {
        crate::writes::refuse_if_read_only()?;
        self.finish_waiting_undo();
        if self.info.kind != Kind::Mouse {
            return Err(Error::Invalid("polling rate can only be changed on a Corsair mouse".into()));
        }
        self.refuse_if_tournament_mode()?;
        if self.info.read_only {
            return Err(Error::Invalid(format!("PeriHub only reads the {} for now", self.info.model)));
        }
        if self.info.receiver.is_some() {
            return Err(Error::Invalid(
                "changing the polling rate through a wireless receiver is not supported: connect the mouse with its USB cable"
                    .into(),
            ));
        }
        if self.info.polling_rates_hz.is_empty() {
            return Err(Error::Invalid(format!("PeriHub cannot change the polling rate on the {}", self.info.model)));
        }
        if self.info.pending_undo {
            return Err(Error::Invalid(
                "a previous unconfirmed change is still waiting to be undone on this mouse".into(),
            ));
        }
        if self.undo.counting_down() {
            return Err(Error::Invalid("keep or undo the previous change before changing another setting".into()));
        }
        self.refuse_if_other_programs()?;
        if !self.info.polling_rates_hz.contains(&hz) {
            return Err(Error::Invalid(format!(
                "{hz} Hz is not among the documented polling rates for the {}",
                self.info.model
            )));
        }
        let code = polling_code(hz).ok_or_else(|| Error::Invalid(format!("unsupported polling rate {hz} Hz")))?;
        let max_code = self
            .info
            .polling_rates_hz
            .iter()
            .filter_map(|&r| polling_code(r))
            .max()
            .ok_or_else(|| Error::Invalid("no polling rate codes configured".into()))?;

        let raw_before = self.dev.property(property::POLLING)?;
        let before_hz = polling_hz(raw_before)
            .ok_or_else(|| Error::Protocol(format!("the mouse reported an unknown polling rate code {raw_before}")))?;
        if before_hz == hz {
            self.info.polling_hz = Some(hz);
            return Ok(self.info.clone());
        }

        let backup =
            SettingBackup { kind: TrialSetting::PollingRate, dpi_x: None, dpi_y: None, polling_hz: Some(before_hz) };
        let id = self.write_backup(&backup)?;
        let hz_str = hz.to_string();
        let now_str = now_unix_secs().to_string();
        self.undo.arm(id.clone(), &["polling", &hz_str, &now_str])?;
        log::info!("Corsair {}: changing polling rate from {before_hz} Hz to {hz} Hz", self.info.model);

        match self.write_polling_raw(code, max_code) {
            Ok(()) => {}
            Err(Error::Hid(_) | Error::Timeout) => {
                // Bragi mice often disconnect and re-enumerate on USB when changing polling rate.
                log::info!(
                    "Corsair {}: disconnected while applying {hz} Hz; waiting for USB reconnect to confirm",
                    self.info.model
                );
                self.reconnecting = true;
                self.closed = true;
                self.info.reconnecting = true;
                self.info.on_trial = false;
                self.info.trial_setting = None;
                return Ok(self.info.clone());
            }
            Err(error) => {
                // Device is still alive and refused the command cleanly: nothing changed.
                self.undo.done();
                return Err(error);
            }
        }

        match self.dev.property(property::POLLING) {
            Ok(raw_after) if polling_hz(raw_after) == Some(hz) => {
                // Stayed connected in place: switch mark from reconnect to a normal pending undo.
                self.undo.arm(id, &["polling"])?;
                self.undo.written();
                self.info.polling_hz = Some(hz);
                self.info.on_trial = true;
                self.info.trial_setting = Some(TrialSetting::PollingRate);
                self.info.reconnecting = false;
                Ok(self.info.clone())
            }
            Err(Error::Hid(_) | Error::Timeout) => {
                log::info!(
                    "Corsair {}: disconnected right after {hz} Hz write; waiting for USB reconnect to confirm",
                    self.info.model
                );
                self.reconnecting = true;
                self.closed = true;
                self.info.reconnecting = true;
                self.info.on_trial = false;
                self.info.trial_setting = None;
                Ok(self.info.clone())
            }
            other => {
                let err_text = match other {
                    Ok(raw) => match polling_hz(raw) {
                        Some(got) => format!("the mouse reads back {got} Hz instead of {hz} Hz"),
                        None => format!("the mouse reads back unknown polling code {raw} instead of {hz} Hz"),
                    },
                    Err(e) => e.to_string(),
                };
                Err(match self.undo_settings() {
                    Ok(_) => Error::Protocol(format!(
                        "{err_text}. The polling rate from before ({before_hz} Hz) was put back."
                    )),
                    Err(undo_err) => {
                        self.mark_rollback_failed();
                        Error::Protocol(format!(
                            "{err_text}. Putting the settings from before back failed too ({undo_err}): unplug the mouse and plug it back in."
                        ))
                    }
                })
            }
        }
    }

    /// The user checked that the mouse still works after a DPI or polling rate change and keeps it.
    /// `false`: too late, PeriHub already started undoing it (or the timer already expired).
    pub fn keep_settings(&mut self) -> bool {
        if self.pending_undo_state != PendingUndoState::None {
            self.info.on_trial = false;
            self.info.trial_setting = None;
            return false;
        }
        if self.undo.expired() {
            self.info.on_trial = false;
            self.info.trial_setting = None;
            self.set_pending_undo(PendingUndoState::WaitingForEnv);
            return false;
        }
        let kept = self.undo.keep();
        self.info.on_trial = false;
        self.info.trial_setting = None;
        kept
    }

    /// Puts back the DPI or polling rate saved before the last unconfirmed change.
    pub fn undo_settings(&mut self) -> Result<CorsairInfo> {
        self.refuse_if_other_programs()?;
        let id = self.undo.begin()?;
        match self.run_undo(&id) {
            Ok(info) => Ok(info),
            Err(error) => {
                self.info.on_trial = false;
                self.info.trial_setting = None;
                if self.pending_undo_state == PendingUndoState::None {
                    self.set_pending_undo(PendingUndoState::Failed);
                }
                Err(error)
            }
        }
    }

    fn run_undo(&mut self, id: &str) -> Result<CorsairInfo> {
        let backup: SettingBackup =
            serde_json::from_slice(&config::read_backup_file_in(&self.backups, id, SETTINGS_FILE)?)?;
        match backup.kind {
            TrialSetting::Dpi => {
                let prop =
                    self.dpi_property.ok_or_else(|| Error::Invalid("cannot restore DPI on this mouse".into()))?;
                let before_x = backup.dpi_x.ok_or_else(|| Error::Invalid("backup has no DPI value".into()))?;
                let before_y = backup.dpi_y.unwrap_or(before_x);
                let max_dpi = self.info.dpi_limits.map_or(MAX_BACKUP_DPI, |l| l.max);
                if before_x == 0 || before_y == 0 || before_x > max_dpi || before_y > max_dpi {
                    return Err(Error::Invalid(format!(
                        "backup DPI ({before_x} x {before_y}) is outside the valid range (1..={max_dpi})"
                    )));
                }
                let expected_y = matches!(prop, DpiProperty::Xy).then_some(before_y);
                if let Ok((cur_x, cur_y)) = self.read_dpi_axes(prop)
                    && cur_x == before_x
                    && cur_y == expected_y
                {
                    self.info.dpi = Some(before_x);
                    self.info.on_trial = false;
                    self.info.trial_setting = None;
                    self.set_pending_undo(PendingUndoState::None);
                    self.undo.done();
                    log::info!("Corsair {}: DPI is already {before_x}, undo complete", self.info.model);
                    return Ok(self.info.clone());
                }
                self.write_dpi_raw(prop, before_x, before_y)?;
                let (got_x, got_y) = self.read_dpi_axes(prop)?;
                if got_x != before_x || got_y != expected_y {
                    return Err(Error::Protocol(dpi_mismatch_message(
                        "after the undo the mouse reads",
                        got_x,
                        got_y,
                        before_x,
                        expected_y,
                    )));
                }
                self.info.dpi = Some(before_x);
                self.info.on_trial = false;
                self.info.trial_setting = None;
                self.set_pending_undo(PendingUndoState::None);
                self.undo.done();
                log::info!("Corsair {}: DPI restored to {before_x} from backup {id}", self.info.model);
                Ok(self.info.clone())
            }
            TrialSetting::PollingRate => {
                if self.info.receiver.is_some() {
                    self.set_pending_undo(PendingUndoState::NeedsCable);
                    return Err(Error::Invalid(
                        "connect the mouse with its USB cable to put its polling rate back".into(),
                    ));
                }
                let before_hz =
                    backup.polling_hz.ok_or_else(|| Error::Invalid("backup has no polling rate value".into()))?;
                let before_code = polling_code(before_hz)
                    .ok_or_else(|| Error::Invalid(format!("unknown polling rate {before_hz} Hz")))?;
                if let Ok(raw) = self.dev.property(property::POLLING)
                    && polling_hz(raw) == Some(before_hz)
                {
                    self.info.polling_hz = Some(before_hz);
                    self.info.on_trial = false;
                    self.info.trial_setting = None;
                    self.set_pending_undo(PendingUndoState::None);
                    self.undo.done();
                    return Ok(self.info.clone());
                }
                // Rewrite the mark without reconnect metadata so a USB reconnect during undo finishes cleanly.
                let _ = std::fs::write(self.undo.mark_path(), format!("{id}\npolling"));
                match self.write_polling_raw(before_code, before_code) {
                    Ok(()) => {}
                    Err(Error::Hid(_) | Error::Timeout) => {
                        log::info!(
                            "Corsair {}: disconnected while restoring {before_hz} Hz; waiting for USB reconnect",
                            self.info.model
                        );
                        self.reconnecting = true;
                        self.closed = true;
                        self.info.reconnecting = true;
                        self.info.on_trial = false;
                        self.info.trial_setting = None;
                        self.set_pending_undo(PendingUndoState::None);
                        return Ok(self.info.clone());
                    }
                    Err(e) => return Err(e),
                }
                match self.dev.property(property::POLLING) {
                    Ok(raw) if polling_hz(raw) == Some(before_hz) => {
                        self.info.polling_hz = Some(before_hz);
                        self.info.on_trial = false;
                        self.info.trial_setting = None;
                        self.set_pending_undo(PendingUndoState::None);
                        self.undo.done();
                        log::info!(
                            "Corsair {}: polling rate restored to {before_hz} Hz from backup {id}",
                            self.info.model
                        );
                        Ok(self.info.clone())
                    }
                    Err(Error::Hid(_) | Error::Timeout) => {
                        self.reconnecting = true;
                        self.closed = true;
                        self.info.reconnecting = true;
                        self.info.on_trial = false;
                        self.info.trial_setting = None;
                        self.set_pending_undo(PendingUndoState::None);
                        Ok(self.info.clone())
                    }
                    Ok(raw) => Err(Error::Protocol(format!(
                        "after the undo the mouse reads polling code {raw} instead of {before_hz} Hz"
                    ))),
                    Err(e) => Err(e),
                }
            }
        }
    }

    fn finish_waiting_undo(&mut self) {
        if self.pending_undo_state == PendingUndoState::WaitingForEnv
            && !crate::writes::read_only()
            && (self.programs)().is_empty()
        {
            self.set_pending_undo(PendingUndoState::None);
            self.finish_pending_undo();
        }
    }

    fn finish_pending_undo(&mut self) {
        let can_send = self.info.kind == Kind::Mouse && !self.info.read_only && (self.programs)().is_empty();
        let who = format!("Corsair {}", self.info.model);
        match self.undo.on_open(can_send, &who) {
            Opened::Nothing => self.set_pending_undo(PendingUndoState::None),
            Opened::Waits => {
                if self.info.kind == Kind::Mouse && !self.info.read_only {
                    self.set_pending_undo(PendingUndoState::WaitingForEnv);
                } else {
                    self.set_pending_undo(PendingUndoState::Failed);
                }
            }
            Opened::Undo(extra) => {
                // Read the backup id from the mark file (already loaded into `self.undo`).
                let mark_text = std::fs::read_to_string(self.undo.mark_path()).unwrap_or_default();
                let backup_id = mark_text.lines().next().unwrap_or_default().trim().to_string();
                let backup: Option<SettingBackup> =
                    config::read_backup_file_in(&self.backups, &backup_id, SETTINGS_FILE)
                        .ok()
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
                if let Some(backup) = &backup {
                    if backup.kind == TrialSetting::PollingRate {
                        if self.info.receiver.is_some() {
                            // Cannot undo polling rate over a wireless receiver: wait for USB cable.
                            log::warn!(
                                "Corsair {}: polling rate undo waiting for USB cable (cannot undo over wireless receiver)",
                                self.info.model
                            );
                            self.set_pending_undo(PendingUndoState::NeedsCable);
                            return;
                        }
                        // Fresh USB reconnect carrying the requested polling rate: resume the 15-second trial!
                        if extra.first().map(String::as_str) == Some("polling")
                            && let (Some(wanted_hz), Some(written_at)) = (
                                extra.get(1).and_then(|s| s.parse::<u16>().ok()),
                                extra.get(2).and_then(|s| s.parse::<u64>().ok()),
                            )
                            && now_unix_secs().saturating_sub(written_at) <= RECONNECT_WINDOW_SECS
                            && self.info.polling_hz == Some(wanted_hz)
                            && self.undo.arm(backup_id, &["polling"]).is_ok()
                        {
                            self.info.on_trial = true;
                            self.info.trial_setting = Some(TrialSetting::PollingRate);
                            self.set_pending_undo(PendingUndoState::None);
                            log::info!(
                                "Corsair {}: reconnected at {wanted_hz} Hz, waiting for user confirmation",
                                self.info.model
                            );
                            return;
                        }
                        if self.info.polling_hz == backup.polling_hz {
                            self.undo.done();
                            self.set_pending_undo(PendingUndoState::None);
                            return;
                        }
                    } else if backup.kind == TrialSetting::Dpi
                        && let Some(prop) = self.dpi_property
                        && let Some(before_x) = backup.dpi_x
                    {
                        let before_y_val = backup.dpi_y.unwrap_or(before_x);
                        let max_dpi = self.info.dpi_limits.map_or(MAX_BACKUP_DPI, |l| l.max);
                        let before_y = matches!(prop, DpiProperty::Xy).then_some(before_y_val);
                        if before_x > 0
                            && before_y_val > 0
                            && before_x <= max_dpi
                            && before_y_val <= max_dpi
                            && let Ok((cur_x, cur_y)) = self.read_dpi_axes(prop)
                            && cur_x == before_x
                            && cur_y == before_y
                        {
                            self.undo.done();
                            self.set_pending_undo(PendingUndoState::None);
                            return;
                        }
                    }
                }
                if let Err(e) = self.undo_settings() {
                    log::warn!("Corsair {} pending undo failed: {e}", self.info.model);
                    if self.pending_undo_state == PendingUndoState::None {
                        self.set_pending_undo(PendingUndoState::Failed);
                    }
                }
            }
        }
    }

    /// Shows one colour on every LED (experimental). The first time it takes the device into
    /// software mode. If anything fails the device is given back at once.
    pub fn set_lighting(&mut self, color: Rgb) -> Result<CorsairInfo> {
        crate::writes::refuse_if_read_only()?;
        self.refuse_if_tournament_mode()?;
        if self.info.read_only {
            return Err(Error::Invalid(format!("PeriHub only reads the {} for now", self.info.model)));
        }
        if self.info.leds == 0 {
            return Err(Error::Invalid(format!("the {} has no lighting", self.info.model)));
        }
        if self.info.lighting.is_none() {
            self.refuse_if_other_programs()?;
        }
        let first = self.info.lighting.is_none();
        let result = (|| {
            if first {
                self.dev.set_lighting_allowed(Some(self.format));
                self.dev.set_mode(MODE_SOFTWARE)?;
                self.dev.open_lighting()?;
                self.last_keep_alive = Instant::now();
                log::info!("Corsair {}: experimental lighting on", self.info.model);
            }
            self.dev.write_lighting(&vec![color; self.info.leds as usize])
        })();
        match result {
            Ok(()) => {
                self.info.lighting = Some(color);
                if first {
                    self.confirm_by = Some(Instant::now() + CONFIRM_WITHIN);
                }
                Ok(self.info.clone())
            }
            Err(error) => {
                self.release();
                Err(lighting_stopped(error))
            }
        }
    }

    /// The user checked that the device still works with PeriHub driving it. `false`: too late, the lighting was turned
    /// off already.
    pub fn keep_lighting(&mut self) -> bool {
        self.confirm_by = None;
        self.info.lighting.is_some()
    }

    /// Gives the device's lighting back to its own settings.
    pub fn turn_off_lighting(&mut self) -> Result<CorsairInfo> {
        self.release();
        Ok(self.info.clone())
    }

    /// Gives lighting back AND undoes any still-unconfirmed experimental DPI/polling change (used
    /// on quit, read-only mode, update, and tray "Turn off experimental…"). Kept changes stay.
    pub fn release_for_shutdown(&mut self) -> Result<CorsairInfo> {
        self.release();
        if self.undo.counting_down()
            && !self.reconnecting
            && !crate::writes::read_only()
            && (self.programs)().is_empty()
            && let Err(e) = self.undo_settings()
        {
            log::warn!("Corsair {}: undoing unconfirmed setting on shutdown failed: {e}", self.info.model);
        }
        Ok(self.info.clone())
    }

    /// Back to hardware mode, best effort: the device may be gone already.
    fn release(&mut self) {
        self.confirm_by = None;
        if self.info.lighting.take().is_some() || self.dev_lighting_allowed() {
            if let Err(e) = self.dev.close_lighting() {
                log::debug!("Corsair: closing the lighting: {e}");
            }
            match self.dev.set_mode(MODE_HARDWARE) {
                Ok(()) => {
                    log::info!(
                        "Corsair {}: experimental lighting off, device back to its own settings",
                        self.info.model
                    )
                }
                Err(e) => log::warn!("Corsair {}: switching back to hardware mode failed: {e}", self.info.model),
            }
        }
        self.dev.set_lighting_allowed(None);
    }

    fn dev_lighting_allowed(&self) -> bool {
        self.dev.policy.lighting.is_some()
    }

    /// Before the manager drops the device: give it back, undo unconfirmed settings, then stop the thread.
    pub fn close(&mut self) -> Result<()> {
        let _ = self.release_for_shutdown();
        self.closed = true;
        Ok(())
    }

    pub fn info(&self) -> CorsairInfo {
        self.info.clone()
    }

    #[cfg(test)]
    pub(crate) fn expire_confirmation_for_test(&mut self) {
        self.confirm_by = Some(Instant::now());
    }

    #[cfg(test)]
    pub(crate) fn expire_undo_for_test(&mut self) {
        self.undo.expire();
    }
}

impl DeviceTask for CorsairTask {
    fn tick(&mut self) -> Result<Duration> {
        if self.closed {
            return Err(Error::NotConnected);
        }
        self.finish_waiting_undo();
        if self.undo.expired() {
            if !crate::writes::read_only() && (self.programs)().is_empty() {
                log::warn!("Corsair {}: setting change was not kept: undoing it", self.info.model);
                if let Err(e) = self.undo_settings() {
                    log::warn!("Corsair {}: undo failed: {e}", self.info.model);
                }
                if self.closed {
                    return Err(Error::NotConnected);
                }
            } else {
                // Read-only mode or another Corsair program started during the trial: do not collide
                // with it, and do not spin the worker thread; the mark stays on disk until cleared.
                if self.pending_undo_state != PendingUndoState::WaitingForEnv {
                    let reason = if crate::writes::read_only() {
                        "read-only mode is on"
                    } else {
                        "another Corsair program started"
                    };
                    log::warn!("Corsair {}: {reason} before undo; waiting until it is cleared", self.info.model);
                }
                self.info.on_trial = false;
                self.info.trial_setting = None;
                self.set_pending_undo(PendingUndoState::WaitingForEnv);
            }
        }
        // Behind a receiver the device can be turned off or fall asleep: the thread stops, and the
        // manager finds it again when it is back.
        if let Some(channel) = self.channel
            && self.last_presence_check.elapsed() >= PRESENCE_CHECK
        {
            self.last_presence_check = Instant::now();
            if !self.dev.connected_channels()?.contains(&channel) {
                log::info!("Corsair {}: turned off or asleep behind its receiver", self.info.model);
                self.release();
                return Err(Error::Unreachable);
            }
        }
        let idle = if self.channel.is_some() { PRESENCE_CHECK } else { IDLE };
        let wait = if self.info.pending_undo { idle } else { self.undo.wait(idle) };
        if self.info.lighting.is_none() {
            return Ok(wait);
        }
        if self.confirm_by.is_some_and(|at| Instant::now() >= at) {
            log::warn!("Corsair {}: lighting was not confirmed: giving the device back", self.info.model);
            self.release();
            return Ok(wait);
        }
        if self.last_keep_alive.elapsed() >= KEEP_ALIVE {
            let others = (self.programs)();
            if !others.is_empty() {
                log::warn!("Corsair {}: {} started: giving the device back", self.info.model, others.join(", "));
                self.release();
                return Ok(wait);
            }
            self.last_keep_alive = Instant::now();
            if let Err(e) = self.dev.keep_alive() {
                log::warn!("Corsair {}: keep-alive failed ({e}): giving the device back", self.info.model);
                self.release();
                return Err(e);
            }
        }
        let next = KEEP_ALIVE.saturating_sub(self.last_keep_alive.elapsed()).min(wait);
        Ok(match self.confirm_by {
            Some(at) => next.min(at.saturating_duration_since(Instant::now())),
            None => next,
        })
    }
}

impl Drop for CorsairTask {
    fn drop(&mut self) {
        let _ = self.release_for_shutdown();
    }
}

/// Why the lighting stopped, and that it is off now. A protocol error is unwrapped: its text would say "unexpected response
/// from the device" twice (issue #508).
fn lighting_stopped(error: Error) -> Error {
    let reason = match error {
        Error::Protocol(reason) => reason,
        other => other.to_string(),
    };
    Error::Protocol(format!("{reason}. Experimental lighting was turned off."))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::corsair::models;
    use crate::hidpp::Transport;

    /// A mouse that answers every command with success and records what it got.
    #[derive(Clone, Default)]
    struct FakeMouse {
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
        /// Commands answered with this status instead of success.
        fail: Arc<Mutex<Option<(u8, u8)>>>,
        /// Behind a receiver: the channels connected (property 0x36).
        channels: Arc<Mutex<u8>>,
    }

    impl Transport for FakeMouse {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.sent.lock().unwrap().push(data[1..].to_vec());
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], _millis: i32) -> Result<usize> {
            let sent = self.sent.lock().unwrap();
            let last = sent.last().unwrap();
            buf.fill(0);
            buf[1] = last[1];
            if let Some((command, status)) = *self.fail.lock().unwrap()
                && command == last[1]
            {
                buf[2] = status;
            }
            if last[1] == 0x02 {
                // mode 1 (hardware), 1000 Hz (4), 1600 DPI, firmware 1.2.3
                let channels = *self.channels.lock().unwrap();
                let value: [u8; 4] = match last[2] {
                    0x03 => [1, 0, 0, 0],
                    0x01 => [4, 0, 0, 0],
                    0x21 => [0x40, 0x06, 0, 0],
                    // 85.0 %
                    0x0F => [0x52, 0x03, 0, 0],
                    0x36 => [channels, 0, 0, 0],
                    // A keyboard's physical layout: ISO.
                    0x41 => [2, 0, 0, 0],
                    _ => [1, 2, 3, 0],
                };
                buf[3..7].copy_from_slice(&value);
            }
            Ok(64)
        }
    }

    impl FakeMouse {
        fn commands(&self) -> Vec<(u8, u8)> {
            self.sent.lock().unwrap().iter().map(|p| (p[1], p[2])).collect()
        }
    }

    fn open(fake: &FakeMouse) -> CorsairTask {
        CorsairTask::open(BragiDevice::new(fake.clone(), 64), models::find(0x1B70).unwrap()).unwrap()
    }

    #[test]
    fn read_only_mode_keeps_the_lighting_off_and_sends_nothing_but_reads() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        let device = format!("Corsair {}", task.info.model);
        let read_only = crate::writes::test::read_only_mode();
        assert!(matches!(task.set_lighting(Rgb { r: 255, g: 0, b: 0 }), Err(Error::ReadOnly)));
        assert!(task.info.lighting.is_none());
        // Below the task, the connection itself refuses every change.
        task.dev.set_lighting_allowed(Some(LightingFormat::Planar));
        assert!(matches!(task.dev.set_mode(MODE_SOFTWARE), Err(Error::ReadOnly)));
        assert!(matches!(task.dev.open_lighting(), Err(Error::ReadOnly)));
        assert!(matches!(task.dev.write_lighting(&[Rgb { r: 1, g: 2, b: 3 }]), Err(Error::ReadOnly)));
        assert!(matches!(task.dev.keep_alive(), Err(Error::ReadOnly)));
        assert!(fake.commands().iter().all(|&(c, _)| c == 0x02), "{:?}", fake.commands());
        let log = crate::writes::test::entries_of(&device);
        let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["set mode", "open lighting", "write lighting", "keep-alive"]);
        drop(read_only);
        task.dev.set_lighting_allowed(None);
    }

    #[test]
    fn opening_only_reads() {
        let fake = FakeMouse::default();
        let task = open(&fake);
        assert!(fake.commands().iter().all(|&(c, _)| c == 0x02), "{:?}", fake.commands());
        assert_eq!(task.info.firmware.as_deref(), Some("1.2.3"));
        assert_eq!(task.info.mode, Some(1));
        assert_eq!(task.info.polling_hz, Some(1000));
        assert_eq!(task.info.dpi, Some(1600));
    }

    #[test]
    fn a_keyboard_tells_its_layout_with_a_read() {
        let fake = FakeMouse::default();
        let keyboard = models::find(0x1B73).unwrap(); // K70 RGB TKL
        let task = CorsairTask::open(BragiDevice::new(fake.clone(), 64), keyboard).unwrap();
        assert!(fake.commands().iter().all(|&(c, _)| c == 0x02), "{:?}", fake.commands());
        assert!(fake.commands().contains(&(0x02, 0x41)));
        let layout = task.info.layout.clone().unwrap();
        assert_eq!(layout.physical, Some(crate::kblayout::Physical::Iso));
        assert_eq!(task.info.dpi, None);
        // A mouse is not asked.
        let mouse = FakeMouse::default();
        assert_eq!(open(&mouse).info.layout, None);
        assert!(!mouse.commands().contains(&(0x02, 0x41)));
    }

    #[test]
    fn a_model_that_is_only_read_refuses_the_lighting() {
        for &id in models::READ_ONLY {
            let fake = FakeMouse::default();
            let mut task = CorsairTask::open(BragiDevice::new(fake.clone(), 64), models::find(id).unwrap()).unwrap();
            assert!(task.info.read_only);
            assert!(task.set_lighting(Rgb::WHITE).is_err());
            task.close().unwrap();
            assert!(fake.commands().iter().all(|&(c, _)| c == 0x02), "reads only: {:?}", fake.commands());
        }
    }

    #[test]
    fn lighting_takes_the_mouse_and_gives_it_back() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        fake.sent.lock().unwrap().clear();
        task.set_lighting(Rgb { r: 255, g: 0, b: 0 }).unwrap();
        let commands = fake.commands();
        assert_eq!(commands[0], (0x01, 0x03), "software mode first");
        assert_eq!(commands[1], (0x0D, 0x00), "then the lighting handle");
        assert_eq!(commands[2], (0x06, 0x00));
        // Two LEDs: red, red, green, green, blue, blue.
        assert_eq!(&fake.sent.lock().unwrap()[2][2..13], &[0, 6, 0, 0, 0, 255, 255, 0, 0, 0, 0]);
        fake.sent.lock().unwrap().clear();
        task.turn_off_lighting().unwrap();
        let sent = fake.sent.lock().unwrap().clone();
        assert_eq!(&sent.last().unwrap()[..5], &[0x08, 0x01, 0x03, 0x00, 0x01], "hardware mode last");
        assert!(task.info.lighting.is_none());
    }

    #[test]
    fn a_failure_gives_the_mouse_back_at_once() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        *fake.fail.lock().unwrap() = Some((0x06, 0x09));
        assert!(task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).is_err());
        let sent = fake.sent.lock().unwrap().clone();
        assert_eq!(&sent.last().unwrap()[..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert!(task.info.lighting.is_none());
        // Nothing but reads can reach the mouse any more.
        assert!(task.dev.set_mode(MODE_SOFTWARE).is_err());
    }

    /// A keyboard that has only the interleaved lighting resource, as the K70 MAX of issues #449 and #450 and the K70 PRO
    /// TKL of issue #508 answered: status 0x06 to opening resource 0x01, and to closing a handle that is not open.
    #[derive(Clone)]
    struct FakeInterleaved {
        fake: FakeMouse,
        open: Arc<Mutex<bool>>,
        packet: usize,
    }

    impl Transport for FakeInterleaved {
        fn write(&self, data: &[u8]) -> Result<()> {
            assert_eq!(data.len(), self.packet + 1, "report number and packet");
            self.fake.write(data)
        }

        fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
            self.fake.read_timeout(buf, millis)?;
            let last = self.fake.sent.lock().unwrap().last().unwrap().clone();
            let mut open = self.open.lock().unwrap();
            let ok = match last[1] {
                0x0D => {
                    *open = last[3] == 0x22;
                    *open
                }
                0x05 => std::mem::take(&mut *open),
                0x06 | 0x07 => *open,
                _ => true,
            };
            if !ok {
                buf[2] = 0x06;
            }
            Ok(self.packet)
        }
    }

    impl FakeInterleaved {
        fn new(packet: usize) -> Self {
            Self { fake: FakeMouse::default(), open: Arc::default(), packet }
        }

        fn open_as(&self, model: &'static CorsairModel) -> CorsairTask {
            let task = CorsairTask::open(BragiDevice::new(self.clone(), model.packet), model).unwrap();
            self.fake.sent.lock().unwrap().clear();
            task
        }
    }

    #[test]
    fn the_k70_max_is_lit_through_the_interleaved_resource() {
        let keyboard = FakeInterleaved::new(128);
        let mut task = keyboard.open_as(models::find(0x1BC0).unwrap());
        assert_eq!(task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap().lighting, Some(Rgb { r: 1, g: 2, b: 3 }));
        assert!(task.confirm_by.is_some(), "given back unless the user confirms");
        let sent = keyboard.fake.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 6, "software mode, open, and a frame of four packets");
        assert_eq!(&sent[0][..6], &[0x08, 0x01, 0x03, 0x00, 0x02, 0x00]);
        assert_eq!(&sent[1][..5], &[0x08, 0x0D, 0x00, 0x22, 0x00]);
        // 2 + 3 x 142 bytes.
        assert_eq!(&sent[2][..7], &[0x08, 0x06, 0x00, 0xAC, 0x01, 0x00, 0x00]);
        assert!(sent[3..].iter().all(|p| p[..3] == [0x08, 0x07, 0x00]));
        let mut data = sent[2][7..].to_vec();
        data.extend(sent[3..].iter().flat_map(|p| p[3..].to_vec()));
        assert_eq!(data[..2], [0x12, 0x00]);
        assert!(data[2..428].chunks(3).all(|led| led == [1, 2, 3]));
        assert!(data[428..].iter().all(|&b| b == 0));
        // Not confirmed in time: given back, handle closed first.
        task.confirm_by = Some(Instant::now());
        task.tick().unwrap();
        assert!(task.info.lighting.is_none());
        let sent = keyboard.fake.sent.lock().unwrap().clone();
        assert_eq!(&sent[6][..4], &[0x08, 0x05, 0x01, 0x00]);
        assert_eq!(&sent[7][..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert_eq!(sent.len(), 8);
    }

    #[test]
    fn the_k70_pro_tkl_gets_a_frame_no_longer_than_a_real_one_took() {
        let keyboard = FakeInterleaved::new(256);
        let mut task = keyboard.open_as(models::find(0x2B14).unwrap());
        task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap();
        assert!(task.confirm_by.is_some(), "given back unless the user confirms");
        let sent = keyboard.fake.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 4, "software mode, open, and a frame of two packets");
        assert_eq!(&sent[0][..6], &[0x08, 0x01, 0x03, 0x00, 0x02, 0x00]);
        assert_eq!(&sent[1][..5], &[0x08, 0x0D, 0x00, 0x22, 0x00]);
        // 2 + 3 x 125 bytes: 395 hung a real keyboard, 392 did not (docs/protocols/corsair-bragi.md).
        assert_eq!(&sent[2][..7], &[0x08, 0x06, 0x00, 0x79, 0x01, 0x00, 0x00]);
        assert_eq!(&sent[3][..3], &[0x08, 0x07, 0x00]);
        let data = [&sent[2][7..], &sent[3][3..]].concat();
        assert_eq!(data[..2], [0x12, 0x00]);
        assert!(data[2..377].chunks(3).all(|led| led == [1, 2, 3]));
        assert!(data[377..].iter().all(|&b| b == 0));
        task.turn_off_lighting().unwrap();
        let sent = keyboard.fake.sent.lock().unwrap().clone();
        assert_eq!(&sent[4][..4], &[0x08, 0x05, 0x01, 0x00]);
        assert_eq!(&sent[5][..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert_eq!(sent.len(), 6);
    }

    #[test]
    fn a_refused_lighting_resource_gives_the_keyboard_back_without_trying_another() {
        let keyboard = FakeInterleaved::new(128);
        // The K70 MAX as PeriHub 0.17.0 knew it, on resource 0x01: what issues #449 and #450 saw.
        let model = CorsairModel { lighting: LightingFormat::Planar, ..*models::find(0x1BC0).unwrap() };
        let mut task = keyboard.open_as(Box::leak(Box::new(model)));
        let error = task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap_err().to_string();
        assert!(error.contains("it refused to open its lighting (status 0x06)"), "{error}");
        assert_eq!(error.matches("unexpected response from the device").count(), 1, "said once (issue #508): {error}");
        assert!(error.ends_with("Experimental lighting was turned off."), "{error}");
        assert!(task.info.lighting.is_none());
        assert_eq!(keyboard.fake.commands(), [(0x01, 0x03), (0x0D, 0x00), (0x05, 0x01), (0x01, 0x03)]);
        let sent = keyboard.fake.sent.lock().unwrap().clone();
        assert_eq!(&sent[1][..5], &[0x08, 0x0D, 0x00, 0x01, 0x00]);
        assert_eq!(&sent[3][..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert!(task.dev.set_mode(MODE_SOFTWARE).is_err(), "nothing but reads any more");
    }

    #[test]
    fn lighting_that_is_not_confirmed_is_turned_off_by_the_thread() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap();
        task.confirm_by = Some(Instant::now());
        task.tick().unwrap();
        let sent = fake.sent.lock().unwrap().clone();
        assert_eq!(&sent.last().unwrap()[..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert!(task.info.lighting.is_none());
        assert!(!task.keep_lighting(), "too late to keep it");
    }

    #[test]
    fn confirmed_lighting_stays_on() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap();
        assert!(task.keep_lighting());
        task.tick().unwrap();
        assert!(task.info.lighting.is_some());
    }

    #[test]
    fn a_device_behind_a_receiver_stops_when_it_is_turned_off() {
        let fake = FakeMouse::default();
        *fake.channels.lock().unwrap() = 0b10;
        let model = models::find(0x1B4C).unwrap();
        let mut task = CorsairTask::open_behind(BragiDevice::new(fake.clone(), 64), model, 0x1BA6, 1).unwrap();
        assert_eq!(task.info.receiver, Some(0x1BA6));
        assert_eq!(task.info.battery, Some(85));
        // Every request after opening went to channel 1.
        assert!(fake.sent.lock().unwrap().iter().all(|p| p[0] == 0x09));
        task.last_presence_check = Instant::now() - PRESENCE_CHECK;
        task.tick().unwrap();
        // The check asks the receiver itself.
        assert_eq!(&fake.sent.lock().unwrap().last().unwrap()[..3], &[0x08, 0x02, 0x36]);
        *fake.channels.lock().unwrap() = 0;
        task.last_presence_check = Instant::now() - PRESENCE_CHECK;
        assert!(matches!(task.tick(), Err(Error::Unreachable)));
    }

    #[test]
    fn a_mouse_without_dpi_x_is_read_on_the_dpi_property() {
        let fake = FakeMouse::default();
        // Answers "not supported" to 0x21 only.
        struct NoDpiX(FakeMouse);
        impl Transport for NoDpiX {
            fn write(&self, data: &[u8]) -> Result<()> {
                self.0.write(data)
            }
            fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
                let n = self.0.read_timeout(buf, millis)?;
                let last = self.0.sent.lock().unwrap().last().unwrap().clone();
                if last[1] == 0x02 && last[2] == 0x21 {
                    buf[2] = 0x05;
                }
                if last[1] == 0x02 && last[2] == 0x20 {
                    buf[3..6].copy_from_slice(&[0x20, 0x03, 0]);
                }
                Ok(n)
            }
        }
        let model = models::behind_own_receiver(0x1B94).unwrap();
        let mut dev = BragiDevice::new(NoDpiX(fake.clone()), 64);
        dev.set_channel(1);
        let mut task = CorsairTask::open_behind(dev, model, 0x1B94, 1).unwrap();
        assert_eq!(task.info.dpi, Some(800));
        assert!(task.info.read_errors.is_empty(), "fallback to 0x20 leaves no read error: {:?}", task.info.read_errors);
        assert!(task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).is_err(), "no lighting on it yet");
        assert_eq!(task.info.battery, Some(85));
        assert_eq!(task.info.leds, 0);
        assert!(fake.commands().iter().all(|&(c, _)| c == 0x02), "{:?}", fake.commands());
        assert!(fake.sent.lock().unwrap().iter().all(|p| p[0] == 0x09), "channel 1 only");
    }

    /// Game lighting: only a model a tester confirmed takes part; the game's colour goes out as the user's does
    /// (software mode, then frames), and the way back is hardware mode, or the colour that was on before.
    #[test]
    fn game_lighting_takes_a_confirmed_model_and_gives_it_back_to_hardware_mode_or_the_colour_before() {
        use crate::game_lighting::allow;
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        assert!(!allow::corsair_may_take_part(&task.info), "nobody confirmed the model");
        task.info.tested = true;
        assert!(allow::corsair_may_take_part(&task.info));
        let (red, mine) = (Rgb { r: 255, g: 0, b: 0 }, Rgb { r: 1, g: 2, b: 3 });
        // As the engine does: the first frame, then the confirmation a game cannot ask for.
        let info = task.set_lighting(red).unwrap();
        task.keep_lighting();
        assert_eq!(info.lighting, Some(red));
        assert!(task.confirm_by.is_none());
        let writes = |fake: &FakeMouse| fake.commands().iter().filter(|(c, _)| *c == 0x06).count();
        let frames = writes(&fake);
        task.set_lighting(mine).unwrap();
        assert_eq!(writes(&fake), frames + 1, "one more frame, in software mode already");
        // No lighting before: the way back is hardware mode.
        let info = task.turn_off_lighting().unwrap();
        assert_eq!(info.lighting, None);
        assert_eq!(&fake.sent.lock().unwrap().last().unwrap()[..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
        // PeriHub's own lighting was on: the colour from before is sent again, and the mouse stays in software mode.
        task.set_lighting(mine).unwrap();
        let modes = |fake: &FakeMouse| fake.commands().iter().filter(|c| **c == (0x01, 0x03)).count();
        let before = modes(&fake);
        task.set_lighting(red).unwrap();
        task.set_lighting(mine).unwrap();
        assert_eq!(modes(&fake), before, "no mode change while the game gives the colour back");
        assert_eq!(task.info.lighting, Some(mine));
    }

    #[test]
    fn dropping_the_task_gives_the_mouse_back() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        task.set_lighting(Rgb { r: 1, g: 2, b: 3 }).unwrap();
        drop(task);
        let sent = fake.sent.lock().unwrap().clone();
        assert_eq!(&sent.last().unwrap()[..5], &[0x08, 0x01, 0x03, 0x00, 0x01]);
    }

    #[test]
    fn a_closed_task_without_lighting_sends_nothing() {
        let fake = FakeMouse::default();
        let mut task = open(&fake);
        fake.sent.lock().unwrap().clear();
        task.close().unwrap();
        drop(task);
        assert!(fake.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn open_behind_records_battery_and_masks_channel_unit_id() {
        #[derive(Clone, Default)]
        struct SlipstreamMouse {
            sent: Arc<Mutex<Vec<Vec<u8>>>>,
        }
        impl Transport for SlipstreamMouse {
            fn write(&self, data: &[u8]) -> Result<()> {
                self.sent.lock().unwrap().push(data[1..].to_vec());
                Ok(())
            }
            fn read_timeout(&self, buf: &mut [u8], _millis: i32) -> Result<usize> {
                let last = self.sent.lock().unwrap().last().unwrap().clone();
                buf.fill(0);
                buf[1] = last[1];
                match (last[0], last[2]) {
                    (0x08, 0x36) => {
                        buf[3] = 0x02;
                        buf[10..14].copy_from_slice(&[0xF1, 0x1B, 0x02, 0x10]);
                        buf[14..30].copy_from_slice(b"CANARYUNITID1234");
                    }
                    (0x09, 0x12) => buf[3..5].copy_from_slice(&[0xF1, 0x1B]),
                    (0x09, 0x13) => buf[3..6].copy_from_slice(&[5, 6, 25]),
                    (0x09, 0x03) => buf[3] = 1,
                    (0x09, 0x01) => buf[3] = 4,
                    (0x09, 0x21) => buf[3..5].copy_from_slice(&1200u16.to_le_bytes()),
                    (0x09, 0x0F) => buf[3..5].copy_from_slice(&410u16.to_le_bytes()),
                    _ => buf[2] = 0x05,
                }
                Ok(64)
            }
        }
        let mut dev = BragiDevice::new(SlipstreamMouse::default(), 64);
        assert_eq!(dev.connected_channels().unwrap(), [1]);
        dev.set_channel(1);
        assert_eq!(dev.product_id().unwrap(), 0x1BF1);
        let model = models::find(0x1BF1).unwrap();
        let task = CorsairTask::open_behind(dev, model, 0x1BDC, 1).unwrap();
        assert_eq!(task.info.firmware.as_deref(), Some("5.6.25"));
        assert_eq!(task.info.polling_hz, Some(1000));
        assert_eq!(task.info.dpi, Some(1200));
        assert_eq!(task.info.battery, Some(41));
        assert!(task.info.read_errors.is_empty());
        // The transcript holds the 0x0f battery read and masks the 16-byte id from 0x36.
        assert!(task.info.transcript.contains("\"00 09 02 0f\""), "{}", task.info.transcript);
        assert!(!task.info.transcript.contains("43 41 4e 41"), "{}", task.info.transcript);
        let t = crate::replay::Transcript::from_json(&task.info.transcript).unwrap();
        assert_eq!(t.slot, Some(1));
        let replay = crate::replay::Replay::new(&t, crate::replay::Classifier::Bragi).unwrap();
        let replayed =
            CorsairTask::open_behind(BragiDevice::new(replay.collection(crate::replay::MAIN), 64), model, 0x1BDC, 1)
                .unwrap();
        assert_eq!(replayed.info.battery, Some(41));
        assert!(replayed.info.read_errors.is_empty());
    }

    #[derive(Clone)]
    struct SimState {
        dpi_x: u16,
        dpi_y: u16,
        combined_only: bool,
        no_dpi_y: bool,
        polling_code: u8,
        mode: u8,
        /// Ignore DPI writes so read-back sees the old value (tests read-back mismatch undo).
        ignore_dpi_writes: bool,
        /// Ignore Y-axis DPI writes only (so X updates while Y stays at its old value).
        ignore_dpi_y_writes: bool,
        /// Reject DPI SET commands with status 0x05.
        refuse_dpi_set: bool,
        /// Ignore polling writes so read-back sees the old value.
        ignore_polling_writes: bool,
        /// Simulate USB disconnect/re-enumeration when SET 0x01 arrives (updates state, then returns Timeout).
        disconnect_on_polling_set: bool,
        /// Reject SET 0x01 with status 0x05.
        refuse_polling_set: bool,
        channels: u8,
        sent: Vec<Vec<u8>>,
    }

    impl Default for SimState {
        fn default() -> Self {
            Self {
                dpi_x: 1600,
                dpi_y: 1600,
                combined_only: false,
                no_dpi_y: false,
                polling_code: 4,
                mode: 1,
                ignore_dpi_writes: false,
                ignore_dpi_y_writes: false,
                refuse_dpi_set: false,
                ignore_polling_writes: false,
                disconnect_on_polling_set: false,
                refuse_polling_set: false,
                channels: 0b10,
                sent: Vec::new(),
            }
        }
    }

    #[derive(Clone, Default)]
    struct SimMouse(Arc<Mutex<SimState>>);

    impl SimMouse {
        fn new(state: SimState) -> Self {
            Self(Arc::new(Mutex::new(state)))
        }

        fn state(&self) -> std::sync::MutexGuard<'_, SimState> {
            self.0.lock().unwrap()
        }

        fn dpi_xy(&self) -> (u16, u16) {
            let st = self.0.lock().unwrap();
            (st.dpi_x, st.dpi_y)
        }

        fn set_commands(&self) -> Vec<(u8, u8, u16)> {
            self.0
                .lock()
                .unwrap()
                .sent
                .iter()
                .filter(|p| p[1] == 0x01)
                .map(|p| (p[0], p[2], u16::from_le_bytes([p[4], p[5]])))
                .collect()
        }
    }

    impl Transport for SimMouse {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.0.lock().unwrap().sent.push(data[1..].to_vec());
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], _millis: i32) -> Result<usize> {
            let mut st = self.0.lock().unwrap();
            let last = st.sent.last().unwrap().clone();
            buf.fill(0);
            buf[1] = last[1];
            match last[1] {
                0x02 => match last[2] {
                    0x13 => buf[3..7].copy_from_slice(&[1, 2, 3, 0]),
                    0x03 => buf[3] = st.mode,
                    0x01 => buf[3] = st.polling_code,
                    0x21 => {
                        if st.combined_only {
                            buf[2] = 0x05;
                        } else {
                            buf[3..5].copy_from_slice(&st.dpi_x.to_le_bytes());
                        }
                    }
                    0x22 => {
                        if st.combined_only || st.no_dpi_y {
                            buf[2] = 0x05;
                        } else {
                            buf[3..5].copy_from_slice(&st.dpi_y.to_le_bytes());
                        }
                    }
                    0x20 => {
                        if st.combined_only {
                            buf[3..5].copy_from_slice(&st.dpi_x.to_le_bytes());
                        } else {
                            buf[2] = 0x05;
                        }
                    }
                    0x0F => buf[3..5].copy_from_slice(&850u16.to_le_bytes()),
                    0x36 => buf[3] = st.channels,
                    0x41 => buf[3] = 2,
                    _ => buf[2] = 0x05,
                },
                0x01 => {
                    let val = u16::from_le_bytes([last[4], last[5]]);
                    match last[2] {
                        0x03 => st.mode = last[4],
                        0x21 => {
                            if st.combined_only || st.refuse_dpi_set {
                                buf[2] = 0x05;
                            } else if !st.ignore_dpi_writes {
                                st.dpi_x = val;
                            }
                        }
                        0x22 => {
                            if st.combined_only || st.no_dpi_y || st.refuse_dpi_set {
                                buf[2] = 0x05;
                            } else if !st.ignore_dpi_writes && !st.ignore_dpi_y_writes {
                                st.dpi_y = val;
                            }
                        }
                        0x20 => {
                            if !st.combined_only || st.refuse_dpi_set {
                                buf[2] = 0x05;
                            } else if !st.ignore_dpi_writes {
                                st.dpi_x = val;
                                st.dpi_y = val;
                            }
                        }
                        0x01 => {
                            if st.refuse_polling_set {
                                buf[2] = 0x05;
                            } else {
                                if !st.ignore_polling_writes {
                                    st.polling_code = last[4];
                                }
                                if st.disconnect_on_polling_set {
                                    return Err(Error::Timeout);
                                }
                            }
                        }
                        _ => buf[2] = 0x05,
                    }
                }
                _ => {}
            }
            Ok(64)
        }
    }

    fn temp_backups(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("perihub-corsair-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn no_programs() -> Vec<&'static str> {
        Vec::new()
    }

    fn icue_running() -> Vec<&'static str> {
        vec!["Corsair iCUE"]
    }

    fn open_sim(sim: &SimMouse, pid: u16, backups: PathBuf, programs: fn() -> Vec<&'static str>) -> CorsairTask {
        let model = models::find(pid).unwrap();
        CorsairTask::open_core(BragiDevice::new(sim.clone(), model.packet), model, None, backups, None, programs, true)
            .unwrap()
    }

    #[test]
    fn dpi_xy_write_reads_back_keeps_hardware_mode_and_supports_keep_and_undo() {
        let dir = temp_backups("dpi-xy");
        let sim = SimMouse::default();
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs); // M65 RGB ULTRA
        assert_eq!(task.info.dpi_limits, Some(DpiRange { min: 100, max: 26000, step: 100 }));
        assert_eq!(task.info.polling_rates_hz, models::POLLING_8000);
        sim.state().sent.clear();

        let info = task.set_dpi(3200).unwrap();
        assert_eq!(info.dpi, Some(3200));
        assert!(info.on_trial);
        assert_eq!(info.trial_setting, Some(TrialSetting::Dpi));
        assert_eq!(sim.state().mode, 1, "stays in hardware mode");
        assert_eq!(sim.set_commands(), [(0x08, 0x21, 3200), (0x08, 0x22, 3200)]);
        assert!(task.undo.mark_path().exists(), "pending-undo mark written to disk");

        // Explicit undo puts 1600 back on both axes and clears the mark.
        let undone = task.undo_settings().unwrap();
        assert_eq!(undone.dpi, Some(1600));
        assert!(!undone.on_trial);
        assert_eq!(sim.dpi_xy(), (1600, 1600));
        assert!(!task.undo.mark_path().exists());

        // Set again and keep: stays at 2400 even after drop.
        task.set_dpi(2400).unwrap();
        assert!(task.keep_settings());
        assert!(!task.info.on_trial);
        assert!(!task.undo.mark_path().exists());
        drop(task);
        assert_eq!(sim.dpi_xy(), (2400, 2400));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dpi_combined_0x20_mouse_writes_and_undoes_0x20() {
        let dir = temp_backups("dpi-0x20");
        let sim = SimMouse::new(SimState { dpi_x: 800, dpi_y: 800, combined_only: true, ..Default::default() });
        let mut task = open_sim(&sim, 0x2B2E, dir.clone(), no_programs); // HARPOON V2 (unambiguous 0x20)
        assert_eq!(task.info.dpi, Some(800));
        assert_eq!(task.info.dpi_limits, Some(DpiRange { min: 100, max: 26000, step: 100 }));
        sim.state().sent.clear();

        let info = task.set_dpi(1200).unwrap();
        assert_eq!(info.dpi, Some(1200));
        assert!(info.on_trial);
        assert_eq!(sim.set_commands(), [(0x08, 0x20, 1200)]);

        // Expire the 20 s countdown: tick() undoes back to 800 via 0x20.
        task.undo.expire();
        task.tick().unwrap();
        assert_eq!(task.info.dpi, Some(800));
        assert!(!task.info.on_trial);
        assert_eq!(sim.state().dpi_x, 800);
        assert!(!task.keep_settings(), "too late after auto-undo");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dpi_disagreed_models_stay_read_only_for_dpi_and_allow_cable_polling() {
        let dir = temp_backups("dpi-disagreed");
        for pid in [0x1B93, 0x1B70, 0x1B5E] {
            for combined_only in [false, true] {
                let sim = SimMouse::new(SimState { combined_only, ..Default::default() });
                let mut task = open_sim(&sim, pid, dir.clone(), no_programs);
                assert_eq!(task.info.dpi_limits, None, "{pid:#06x} combined={combined_only}");
                assert_eq!(task.info.polling_rates_hz, models::POLLING_1000, "{pid:#06x}");
                sim.state().sent.clear();
                assert!(task.set_dpi(800).is_err(), "{pid:#06x} must refuse DPI writes");
                assert!(sim.set_commands().is_empty(), "{pid:#06x} must send no SET for DPI");
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn asymmetric_xy_dpi_and_unreadable_dpi_y_are_refused_without_writing() {
        let dir = temp_backups("dpi-asym");
        let sim = SimMouse::new(SimState { dpi_x: 800, dpi_y: 1200, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        sim.state().sent.clear();
        let err = task.set_dpi(1600).unwrap_err().to_string();
        assert!(err.contains("separate X and Y DPI"), "{err}");
        assert!(sim.set_commands().is_empty(), "must not write when X != Y");

        let sim2 = SimMouse::new(SimState { no_dpi_y: true, ..Default::default() });
        let mut task2 = open_sim(&sim2, 0x1B9E, dir.clone(), no_programs);
        sim2.state().sent.clear();
        let err = task2.set_dpi(800).unwrap_err().to_string();
        assert!(err.contains("0x22"), "{err}");
        assert!(sim2.set_commands().is_empty(), "must not write when 0x22 cannot be read");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dpi_readback_mismatch_undoes_immediately_and_restores_off_step_original() {
        let dir = temp_backups("dpi-mismatch");
        // Original DPI 850 (not a multiple of 100): X updates to 1600 while Y stays 850 ->
        // read-back mismatch shows both axes and undo puts 850 back on both axes!
        let sim = SimMouse::new(SimState { dpi_x: 850, dpi_y: 850, ignore_dpi_y_writes: true, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        sim.state().sent.clear();

        let err = task.set_dpi(1600).unwrap_err().to_string();
        assert!(err.contains("reads back 1600 x 850 DPI instead of 1600 x 1600"), "{err}");
        assert!(err.contains("put back"), "{err}");
        assert!(!task.info.on_trial);
        assert!(!task.info.pending_undo);
        assert!(!task.undo.mark_path().exists());
        assert_eq!(sim.dpi_xy(), (850, 850));
        // Attempted write 1600, then immediately restored 850 on both axes.
        assert_eq!(sim.set_commands(), [(0x08, 0x21, 1600), (0x08, 0x22, 1600), (0x08, 0x21, 850), (0x08, 0x22, 850)]);

        // When the mouse completely ignores DPI writes (both axes stayed at 850), undo sees the
        // mouse is already at (850, 850) and clears the mark without sending redundant SET writes.
        let sim2 = SimMouse::new(SimState { dpi_x: 850, dpi_y: 850, ignore_dpi_writes: true, ..Default::default() });
        let mut task2 = open_sim(&sim2, 0x1B9E, dir.clone(), no_programs);
        sim2.state().sent.clear();

        let err2 = task2.set_dpi(1600).unwrap_err().to_string();
        assert!(err2.contains("reads back 850 DPI instead of 1600"), "{err2}");
        assert!(err2.contains("put back"), "{err2}");
        assert!(!task2.info.on_trial);
        assert!(!task2.info.pending_undo);
        assert!(!task2.undo.mark_path().exists());
        assert_eq!(sim2.set_commands(), [(0x08, 0x21, 1600), (0x08, 0x22, 1600)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clean_first_dpi_set_refusal_clears_mark_without_sending_undo_set() {
        let dir = temp_backups("dpi-first-refusal");
        for (pid, combined_only, first_prop) in [(0x1B9E, false, 0x21), (0x2B2E, true, 0x20)] {
            let sim = SimMouse::new(SimState { combined_only, refuse_dpi_set: true, ..Default::default() });
            let mut task = open_sim(&sim, pid, dir.clone(), no_programs);
            sim.state().sent.clear();
            let err = task.set_dpi(800).unwrap_err().to_string();
            assert!(err.contains("not supported"), "{err}");
            assert!(!task.info.on_trial);
            assert!(!task.info.pending_undo);
            assert!(!task.undo.mark_path().exists(), "clean refusal must not leave a pending-undo mark");
            assert_eq!(
                sim.set_commands(),
                [(0x08, first_prop, 800)],
                "must not send 0x22 or an undo SET after clean first SET refusal"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unconfirmed_dpi_is_undone_on_shutdown_and_drop() {
        let dir = temp_backups("dpi-drop");
        let sim = SimMouse::default();
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        task.set_dpi(3200).unwrap();
        assert_eq!(sim.state().dpi_x, 3200);
        drop(task);
        assert_eq!(sim.dpi_xy(), (1600, 1600), "unconfirmed change undone on drop");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn polling_rate_write_enforces_model_max_reads_back_and_auto_undoes() {
        let dir = temp_backups("poll-basic");
        // KATAR PRO: max 1000 Hz.
        let sim = SimMouse::default();
        let mut task = open_sim(&sim, 0x1B93, dir.clone(), no_programs);
        assert_eq!(task.info.polling_rates_hz, models::POLLING_1000);
        assert!(task.set_polling_rate(2000).is_err(), "1000 Hz mouse refuses 2000 Hz");
        assert!(task.set_polling_rate(8000).is_err(), "1000 Hz mouse refuses 8000 Hz");
        assert!(sim.set_commands().is_empty());

        let info = task.set_polling_rate(500).unwrap();
        assert_eq!(info.polling_hz, Some(500));
        assert!(info.on_trial);
        assert_eq!(info.trial_setting, Some(TrialSetting::PollingRate));
        assert_eq!(sim.set_commands(), [(0x08, 0x01, 3)]);

        // Timeout auto-undoes back to 1000 Hz (code 4).
        task.undo.expire();
        task.tick().unwrap();
        assert_eq!(task.info.polling_hz, Some(1000));
        assert!(!task.info.on_trial);
        assert_eq!(sim.state().polling_code, 4);

        // M65 RGB ULTRA: supports up to 8000 Hz (code 7).
        let sim8k = SimMouse::default();
        let mut task8k = open_sim(&sim8k, 0x1B9E, dir.clone(), no_programs);
        let info8k = task8k.set_polling_rate(8000).unwrap();
        assert_eq!(info8k.polling_hz, Some(8000));
        assert_eq!(sim8k.set_commands(), [(0x08, 0x01, 7)]);
        assert!(task8k.keep_settings());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn polling_rate_readback_mismatch_undoes_immediately() {
        let dir = temp_backups("poll-mismatch");
        let sim = SimMouse::new(SimState { ignore_polling_writes: true, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B93, dir.clone(), no_programs);
        let err = task.set_polling_rate(500).unwrap_err().to_string();
        assert!(err.contains("reads back 1000 Hz instead of 500 Hz"), "{err}");
        assert!(!task.info.on_trial);
        assert!(!task.undo.mark_path().exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn polling_rate_usb_reconnect_resumes_trial_on_reopen_and_auto_undoes_if_not_kept() {
        let dir = temp_backups("poll-reconnect");
        let sim = SimMouse::new(SimState { disconnect_on_polling_set: true, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B93, dir.clone(), no_programs);

        let info = task.set_polling_rate(500).unwrap();
        assert!(info.reconnecting, "detected USB disconnect on polling write");
        assert!(!info.on_trial);
        assert!(task.undo.mark_path().exists(), "pending-undo mark kept on disk across reconnect");
        assert_eq!(sim.state().polling_code, 3);
        // Dropping the disconnected task must NOT write to the dead handle or remove the mark.
        let count_before_drop = sim.set_commands().len();
        drop(task);
        assert_eq!(sim.set_commands().len(), count_before_drop);

        // Mouse re-enumerates on USB within 15 s at 500 Hz -> resumes trial instead of undoing immediately!
        sim.state().disconnect_on_polling_set = false;
        let mut reopened = open_sim(&sim, 0x1B93, dir.clone(), no_programs);
        assert_eq!(reopened.info.polling_hz, Some(500));
        assert!(reopened.info.on_trial, "resumed 15 s confirmation trial after reconnect");
        assert_eq!(reopened.info.trial_setting, Some(TrialSetting::PollingRate));

        // User does not confirm -> timeout restores 1000 Hz!
        reopened.undo.expire();
        reopened.tick().unwrap();
        assert_eq!(reopened.info.polling_hz, Some(1000));
        assert!(!reopened.info.on_trial);
        assert_eq!(sim.state().polling_code, 4);
        assert!(!reopened.undo.mark_path().exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_polling_reconnect_mark_undoes_immediately_on_open() {
        let dir = temp_backups("poll-stale");
        let sim = SimMouse::new(SimState { disconnect_on_polling_set: true, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B93, dir.clone(), no_programs);
        task.set_polling_rate(500).unwrap();
        let mark = task.undo.mark_path();
        drop(task);
        // Rewrite the timestamp in the mark so it is older than RECONNECT_WINDOW_SECS.
        let text = std::fs::read_to_string(&mark).unwrap();
        let id = text.lines().next().unwrap();
        let old_ts = now_unix_secs().saturating_sub(RECONNECT_WINDOW_SECS + 60);
        std::fs::write(&mark, format!("{id}\npolling\n500\n{old_ts}")).unwrap();

        sim.state().disconnect_on_polling_set = false;
        let reopened = open_sim(&sim, 0x1B93, dir.clone(), no_programs);
        assert_eq!(reopened.info.polling_hz, Some(1000), "stale reconnect mark immediately restored 1000 Hz");
        assert!(!reopened.info.on_trial);
        assert!(!mark.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn icue_running_and_read_only_mode_refuse_dpi_and_polling_writes() {
        let dir = temp_backups("icue-ro");
        let sim = SimMouse::default();
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), icue_running);
        let err = task.set_dpi(800).unwrap_err().to_string();
        assert!(err.contains("Corsair iCUE"), "{err}");
        let err = task.set_polling_rate(500).unwrap_err().to_string();
        assert!(err.contains("Corsair iCUE"), "{err}");
        assert!(sim.set_commands().is_empty());

        let mut task2 = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        let _ro = crate::writes::test::read_only_mode();
        assert!(matches!(task2.set_dpi(800), Err(Error::ReadOnly)));
        assert!(matches!(task2.set_polling_rate(500), Err(Error::ReadOnly)));
        assert!(sim.set_commands().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keyboards_non_bragi_m75_air_and_receivers_refuse_disallowed_writes() {
        let dir = temp_backups("refusals");
        // Keyboard refuses both DPI and polling rate.
        let sim_kb = SimMouse::default();
        let mut kb = open_sim(&sim_kb, 0x1B73, dir.clone(), no_programs); // K70 RGB TKL
        assert_eq!(kb.info.dpi_limits, None);
        assert!(kb.info.polling_rates_hz.is_empty());
        assert!(kb.set_dpi(800).is_err());
        assert!(kb.set_polling_rate(500).is_err());
        assert!(sim_kb.set_commands().is_empty());

        // SABRE V2 PRO (non-Bragi) refuses both DPI and polling rate.
        let sim_v2 = SimMouse::default();
        let mut v2 = open_sim(&sim_v2, 0x2B28, dir.clone(), no_programs);
        assert_eq!(v2.info.dpi_limits, None);
        assert!(v2.info.polling_rates_hz.is_empty());
        assert!(v2.set_dpi(800).is_err());
        assert!(v2.set_polling_rate(500).is_err());
        assert!(sim_v2.set_commands().is_empty());

        // M75 AIR WIRELESS refuses polling rate (0x01 0xc9 unknown) but allows DPI.
        let sim_air = SimMouse::default();
        let mut air = open_sim(&sim_air, 0x1BF2, dir.clone(), no_programs);
        assert!(air.info.dpi_limits.is_some());
        assert!(air.info.polling_rates_hz.is_empty());
        assert!(air.set_polling_rate(500).is_err());
        assert!(air.set_dpi(800).is_ok());
        assert!(air.keep_settings());

        // Mouse behind a wireless receiver refuses polling rate, allows DPI on channel 1 (0x09).
        let sim_rx = SimMouse::new(SimState { dpi_x: 800, dpi_y: 800, combined_only: true, ..Default::default() });
        let model = models::behind_own_receiver(0x1B94).unwrap();
        let mut rx = CorsairTask::open_behind_core(
            BragiDevice::new(sim_rx.clone(), model.packet),
            model,
            0x1B94,
            1,
            dir.clone(),
            None,
            no_programs,
            true,
        )
        .unwrap();
        assert!(rx.info.dpi_limits.is_some());
        assert!(rx.info.polling_rates_hz.is_empty());
        assert!(rx.set_polling_rate(500).is_err());
        let info = rx.set_dpi(1600).unwrap();
        assert_eq!(info.dpi, Some(1600));
        assert_eq!(sim_rx.set_commands(), [(0x09, 0x20, 1600)]);
        assert!(rx.keep_settings());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dpi_validation_rejects_out_of_range_and_off_step_values() {
        let dir = temp_backups("dpi-range");
        let sim = SimMouse::default();
        let mut task = open_sim(&sim, 0x1B4C, dir.clone(), no_programs); // IRONCLAW RGB WIRELESS: 200..=18000 step 100
        assert!(task.set_dpi(100).is_err(), "below min 200");
        assert!(task.set_dpi(18100).is_err(), "above max 18000");
        assert!(task.set_dpi(850).is_err(), "off step 100");
        assert!(sim.set_commands().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn other_program_starting_mid_trial_defers_undo_without_busy_spinning() {
        let dir = temp_backups("mid-trial-icue");
        let sim = SimMouse::new(SimState { dpi_x: 1600, dpi_y: 1600, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        task.set_dpi(2400).unwrap();
        assert_eq!(sim.dpi_xy(), (2400, 2400));

        // iCUE starts before the undo countdown expires: tick must neither write nor busy-spin.
        task.programs = icue_running;
        task.undo.expire();
        let wait = task.tick().unwrap();
        assert_eq!(wait, IDLE, "must sleep for IDLE instead of busy-spinning at 0");
        assert!(task.info.pending_undo);
        assert!(!task.info.on_trial);
        assert_eq!(sim.dpi_xy(), (2400, 2400), "must not collide with iCUE");

        // Late keep_settings() after expiry while iCUE runs must return false and keep the mark on disk (B5).
        assert!(!task.keep_settings(), "too late: timer already expired while iCUE ran");
        assert!(task.info.pending_undo);
        assert!(task.undo.mark_path().exists(), "pending-undo mark must survive rejected late keep");

        // Once iCUE quits, the next tick restores the backup cleanly.
        task.programs = no_programs;
        task.tick().unwrap();
        assert_eq!(sim.dpi_xy(), (1600, 1600));
        assert!(!task.info.pending_undo);
        assert_eq!(task.info.dpi, Some(1600));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_undo_sets_pending_undo_blocks_new_writes_and_never_retries_in_tick() {
        let dir = temp_backups("failed-undo-no-loop");
        let sim = SimMouse::new(SimState { dpi_x: 1600, dpi_y: 1600, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        task.set_dpi(2400).unwrap();
        assert_eq!(sim.dpi_xy(), (2400, 2400));

        // Make undo fail cleanly with status 0x05.
        sim.state().refuse_dpi_set = true;
        sim.state().sent.clear();
        assert!(task.undo_settings().is_err());
        assert!(!task.info.on_trial, "B2: on_trial must be cleared after failed undo");
        assert_eq!(task.info.trial_setting, None);
        assert!(task.info.pending_undo, "B2: pending_undo must be set after failed undo");
        assert_eq!(task.pending_undo_state, PendingUndoState::Failed);
        assert!(task.undo.mark_path().exists(), "mark stays on disk for next open");

        // B2: subsequent set_dpi and set_polling_rate must be refused so the original backup is never overwritten.
        let sets_after_fail = sim.set_commands().len();
        assert!(task.set_dpi(800).is_err(), "must refuse new DPI write while failed undo is pending");
        assert!(task.set_polling_rate(500).is_err(), "must refuse polling write while failed undo is pending");
        assert!(!task.keep_settings(), "must refuse keep_settings after failed undo");
        assert!(task.undo.mark_path().exists(), "mark must remain intact");

        // B1: repeated ticks must NOT retry HID writes in this session.
        sim.state().refuse_dpi_set = false;
        for _ in 0..5 {
            task.tick().unwrap();
        }
        assert_eq!(sim.set_commands().len(), sets_after_fail, "B1: tick() must never loop HID retries on Failed");
        assert!(task.info.pending_undo);
        assert!(task.undo.mark_path().exists());

        // Reopening the device (next session) restores the original 1600 DPI from the preserved mark.
        drop(task);
        let reopened = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        assert_eq!(reopened.info.dpi, Some(1600));
        assert!(!reopened.info.pending_undo);
        assert_eq!(sim.dpi_xy(), (1600, 1600));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wireless_polling_pending_undo_waits_for_cable_without_retrying_in_tick() {
        let dir = temp_backups("wireless-needs-cable");
        // Write a cable polling change and drop without confirming, leaving pending-undo on disk.
        let sim_cable = SimMouse::new(SimState { polling_code: 4, ..Default::default() });
        let mut cable = open_sim(&sim_cable, 0x1BB5, dir.clone(), no_programs); // M65 RGB ULTRA WIRELESS
        cable.set_polling_rate(500).unwrap();
        let mark = cable.undo.mark_path();
        assert!(mark.exists());
        // Simulate abrupt disconnect / power loss by leaving the mark in place without undo on drop.
        cable.reconnecting = true;
        drop(cable);

        // Mouse reconnects behind a SLIPSTREAM receiver: cannot undo polling rate over radio.
        let sim_rx = SimMouse::new(SimState { polling_code: 3, ..Default::default() });
        let model = models::find(0x1BB5).unwrap();
        let mut rx = CorsairTask::open_behind_core(
            BragiDevice::new(sim_rx.clone(), model.packet),
            model,
            0x1BDC,
            1,
            dir.clone(),
            None,
            no_programs,
            true,
        )
        .unwrap();
        assert!(rx.info.pending_undo);
        assert_eq!(rx.pending_undo_state, PendingUndoState::NeedsCable);
        assert!(mark.exists());
        sim_rx.state().sent.clear();

        // Repeated ticks must not re-run finish_pending_undo or send any HID commands.
        for _ in 0..5 {
            rx.tick().unwrap();
        }
        assert!(sim_rx.state().sent.is_empty(), "B1: NeedsCable must not retry or talk to HID on tick");
        assert!(rx.info.pending_undo);
        assert_eq!(rx.pending_undo_state, PendingUndoState::NeedsCable);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keep_settings_after_expiry_in_read_only_mode_returns_false_and_preserves_mark() {
        let dir = temp_backups("ro-expired-keep");
        let sim = SimMouse::new(SimState { dpi_x: 1600, dpi_y: 1600, ..Default::default() });
        let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
        task.set_dpi(2400).unwrap();
        let mark = task.undo.mark_path();
        {
            let _ro = crate::writes::test::read_only_mode();
            task.undo.expire();
            task.tick().unwrap();
            assert!(task.info.pending_undo);
            assert!(!task.info.on_trial);
            assert!(!task.keep_settings(), "B5: keep_settings must fail after expiry even in read-only mode");
            assert!(task.info.pending_undo);
            assert!(mark.exists());
        }
        // Once read-only turns off, tick finishes the deferred undo.
        task.tick().unwrap();
        assert_eq!(sim.dpi_xy(), (1600, 1600));
        assert!(!task.info.pending_undo);
        assert!(!mark.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_rejects_zero_or_out_of_bounds_backup_dpi_without_writing_to_hid() {
        let dir = temp_backups("bad-backup-dpi");
        for bad_dpi in [0u16, 40_000u16] {
            let sim = SimMouse::new(SimState { dpi_x: 1600, dpi_y: 1600, ..Default::default() });
            let mut task = open_sim(&sim, 0x1B9E, dir.clone(), no_programs);
            let backup =
                SettingBackup { kind: TrialSetting::Dpi, dpi_x: Some(bad_dpi), dpi_y: Some(bad_dpi), polling_hz: None };
            let id = task.write_backup(&backup).unwrap();
            task.undo.arm(id, &["dpi"]).unwrap();
            sim.state().sent.clear();

            let err = task.undo_settings().unwrap_err().to_string();
            assert!(err.contains("outside the valid range"), "{bad_dpi}: {err}");
            assert!(sim.set_commands().is_empty(), "must never send corrupted backup DPI {bad_dpi} to HID");
            assert!(task.info.pending_undo);
            assert_eq!(task.pending_undo_state, PendingUndoState::Failed);
            let _ = std::fs::remove_file(task.undo.mark_path());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mode_7_tournament_switch_keeps_connection_read_only_and_refuses_writes() {
        let dir = temp_backups("tournament-mode-7");
        let sim = SimMouse::new(SimState { mode: MODE_TOURNAMENT, ..Default::default() });
        let model = models::find(0x1B73).unwrap(); // K70 RGB TKL
        let mut task = CorsairTask::open_core(
            BragiDevice::new(sim.clone(), model.packet),
            model,
            None,
            dir.clone(),
            None,
            no_programs,
            false,
        )
        .unwrap();
        assert_eq!(task.info.mode, Some(MODE_TOURNAMENT));
        assert!(task.info.read_only, "mode 7 must mark this connection read-only");
        let mut tested_info = task.info.clone();
        tested_info.tested = true;
        assert!(
            !crate::game_lighting::allow::corsair_may_take_part(&tested_info),
            "game lighting must not drive a read-only or Tournament Switch device"
        );
        sim.state().sent.clear();
        let err = task.set_lighting(Rgb::WHITE).unwrap_err().to_string();
        assert!(err.contains("Tournament Switch"), "{err}");
        assert!(sim.state().sent.is_empty(), "mode 7 must never send HID writes");

        // Same safeguard applies if a mouse reports mode 7: performance controls stay hidden and unused.
        let mouse_sim = SimMouse::new(SimState { mode: MODE_TOURNAMENT, ..Default::default() });
        let mut mouse = open_sim(&mouse_sim, 0x1B9E, dir.clone(), no_programs);
        assert!(mouse.info.read_only);
        assert_eq!(mouse.info.dpi_limits, None);
        assert!(mouse.info.polling_rates_hz.is_empty());
        mouse_sim.state().sent.clear();
        assert!(mouse.set_dpi(800).unwrap_err().to_string().contains("Tournament Switch"));
        assert!(mouse.set_polling_rate(1000).unwrap_err().to_string().contains("Tournament Switch"));
        assert!(mouse.set_lighting(Rgb::WHITE).unwrap_err().to_string().contains("Tournament Switch"));
        assert!(mouse_sim.state().sent.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn k70_rgb_tkl_writes_193_led_planar_frame_on_resource_0x01() {
        let dir = temp_backups("k70-tkl-planar-193");
        let sim = SimMouse::new(SimState { mode: MODE_HARDWARE, ..Default::default() });
        let model = models::find(0x1B73).unwrap(); // K70 RGB TKL
        let mut task = CorsairTask::open_core(
            BragiDevice::new(sim.clone(), model.packet),
            model,
            None,
            dir.clone(),
            None,
            no_programs,
            false,
        )
        .unwrap();
        assert_eq!(task.info.leds, 193);
        sim.state().sent.clear();

        let purple = Rgb { r: 0xFF, g: 0x00, b: 0xFF };
        task.set_lighting(purple).unwrap();

        let sent = sim.state().sent.clone();
        // SimMouse strips report id 0: marker 0x08 at [0], command at [1].
        let opens: Vec<&Vec<u8>> = sent.iter().filter(|p| p[1] == 0x0D).collect();
        assert_eq!(opens.len(), 1);
        assert_eq!(&opens[0][..5], &[0x08, 0x0D, 0x00, 0x01, 0x00], "must open handle 0 on resource 0x01");

        let writes: Vec<&Vec<u8>> = sent.iter().filter(|p| p[1] == 0x06).collect();
        assert_eq!(writes.len(), 1, "579 bytes must fit in one 1024-byte packet");
        assert_eq!(writes[0].len(), 1024);
        let payload_len = u32::from_le_bytes([writes[0][3], writes[0][4], writes[0][5], writes[0][6]]);
        assert_eq!(payload_len, 3 * 193);

        // Data starts at index 7 (7-byte Bragi write header).
        let data = &writes[0][7..7 + 3 * 193];
        assert!(data[..193].iter().all(|&b| b == 0xFF), "red plane");
        assert!(data[193..386].iter().all(|&b| b == 0x00), "green plane");
        assert!(data[386..579].iter().all(|&b| b == 0xFF), "blue plane");

        // Logo (LEDs 1 and 3) and regular keys (LEDs 4..=128) all read (255, 0, 255) under stride 193.
        for led in [1usize, 3, 4, 66, 67, 128] {
            assert_eq!((data[led], data[193 + led], data[386 + led]), (0xFF, 0x00, 0xFF), "led {led}");
        }

        // Prevent Drop from sending extra packets after the assertions finish.
        task.closed = true;
        let _ = std::fs::remove_dir_all(dir);
    }
}
