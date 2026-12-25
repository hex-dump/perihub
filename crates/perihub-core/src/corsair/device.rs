//! A Corsair mouse or keyboard on its own thread: what PeriHub reads from it, and experimental lighting.
//!
//! Experimental lighting lasts for the session only. It puts the device in software mode, which
//! PeriHub keeps with a keep-alive, and gives it back to its own settings (hardware mode) when it
//! is turned off, when the thread stops (unplugged, PeriHub quitting) and as soon as a command
//! fails, so that PeriHub never holds a device it can no longer talk to.

use std::time::{Duration, Instant};

use serde::Serialize;

use super::models::CorsairModel;
use super::{BragiDevice, LightingFormat, MODE_HARDWARE, MODE_SOFTWARE, property};
use crate::color::Rgb;
use crate::error::{Error, Result};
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

#[derive(Debug, Clone, Serialize)]
pub struct CorsairInfo {
    pub product_id: u16,
    pub model: String,
    pub kind: super::models::Kind,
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
    /// Every request and answer of the reading when PeriHub connected, in full, as a transcript
    /// (`crate::replay`) in JSON, for test reports.
    pub transcript: String,
}

pub struct CorsairTask {
    dev: BragiDevice,
    pub info: CorsairInfo,
    /// How this model takes its lighting.
    format: LightingFormat,
    last_keep_alive: Instant,
    /// When lighting is turned off unless the user confirms that the device still works.
    confirm_by: Option<Instant>,
    /// Behind a receiver: its channel, and when PeriHub last checked that it is still connected.
    channel: Option<u8>,
    last_presence_check: Instant,
    closed: bool,
}

fn polling_hz(value: u32) -> Option<u16> {
    match value {
        1 => Some(125),
        2 => Some(250),
        3 => Some(500),
        4 => Some(1000),
        _ => None,
    }
}

impl CorsairTask {
    /// Reads what it can without changing anything. A device that answers nothing at all is an error.
    pub fn open(dev: BragiDevice, model: &'static CorsairModel) -> Result<Self> {
        Self::open_inner(dev, model, None)
    }

    /// Opens the device on `channel` of a receiver (see [`CorsairTask::open`]).
    pub fn open_behind(dev: BragiDevice, model: &'static CorsairModel, receiver: u16, channel: u8) -> Result<Self> {
        Self::open_inner(dev, model, Some((receiver, channel)))
    }

    fn open_inner(mut dev: BragiDevice, model: &'static CorsairModel, receiver: Option<(u16, u8)>) -> Result<Self> {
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
        let layout = if model.kind == super::models::Kind::Keyboard {
            read("physical layout", property::PHYSICAL_LAYOUT, &mut answered).map(crate::kblayout::corsair)
        } else {
            None
        };
        drop(read);
        // Keyboards have no DPI. Some mice have one DPI property (0x20) for both axes instead of DPI_X (0x21):
        // only record an error if both fail, so a mouse that answers on 0x20 does not show a spurious read error.
        let dpi = if model.kind == super::models::Kind::Mouse {
            match dev.property(property::DPI_X) {
                Ok(v) => {
                    answered = true;
                    Some(v)
                }
                Err(first_err) => {
                    if !matches!(first_err, Error::Timeout | Error::Hid(_)) {
                        answered = true;
                    }
                    match dev.property(property::DPI) {
                        Ok(v) => {
                            answered = true;
                            Some(v)
                        }
                        Err(e) => {
                            note("DPI", first_err, &mut answered);
                            note("DPI (0x20)", e, &mut answered);
                            None
                        }
                    }
                }
            }
        } else {
            None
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
        let mut info = CorsairInfo {
            product_id: model.product_id,
            model: model.name.into(),
            kind: model.kind,
            tested: crate::confirmed::usb_confirmed(super::CORSAIR, model.product_id),
            read_only: super::models::reads_only(model.product_id),
            receiver: receiver.map(|(id, _)| id),
            leds: model.leds,
            firmware,
            mode,
            polling_hz: polling.and_then(polling_hz),
            dpi: dpi.map(|v| v as u16),
            battery,
            read_errors: errors,
            lighting: None,
            layout,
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
        Ok(Self {
            dev,
            info,
            format: model.lighting,
            last_keep_alive: Instant::now(),
            confirm_by: None,
            channel: receiver.map(|(_, ch)| ch),
            last_presence_check: Instant::now(),
            closed: false,
        })
    }

    /// Shows one colour on every LED (experimental). The first time it takes the device into
    /// software mode. If anything fails the device is given back at once.
    pub fn set_lighting(&mut self, color: Rgb) -> Result<CorsairInfo> {
        crate::writes::refuse_if_read_only()?;
        if self.info.read_only {
            return Err(Error::Invalid(format!("PeriHub only reads the {} for now", self.info.model)));
        }
        if self.info.leds == 0 {
            return Err(Error::Invalid(format!("the {} has no lighting", self.info.model)));
        }
        if self.info.lighting.is_none() {
            let others = crate::conflicts::corsair_programs_running();
            if !others.is_empty() {
                return Err(Error::Invalid(format!(
                    "quit {} first: two programs driving the same Corsair device can leave it unable to click or type",
                    others.join(" and ")
                )));
            }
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

    /// Gives the device back to its own settings.
    pub fn turn_off_lighting(&mut self) -> Result<CorsairInfo> {
        self.release();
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
        self.dev.lighting.is_some()
    }

    /// Before the manager drops the device: give it back, then stop the thread.
    pub fn close(&mut self) -> Result<()> {
        self.release();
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
}

impl DeviceTask for CorsairTask {
    fn tick(&mut self) -> Result<Duration> {
        if self.closed {
            return Err(Error::NotConnected);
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
        if self.info.lighting.is_none() {
            return Ok(idle);
        }
        if self.confirm_by.is_some_and(|at| Instant::now() >= at) {
            log::warn!("Corsair {}: lighting was not confirmed: giving the device back", self.info.model);
            self.release();
            return Ok(idle);
        }
        if self.last_keep_alive.elapsed() >= KEEP_ALIVE {
            let others = crate::conflicts::corsair_programs_running();
            if !others.is_empty() {
                log::warn!("Corsair {}: {} started: giving the device back", self.info.model, others.join(", "));
                self.release();
                return Ok(idle);
            }
            self.last_keep_alive = Instant::now();
            if let Err(e) = self.dev.keep_alive() {
                log::warn!("Corsair {}: keep-alive failed ({e}): giving the device back", self.info.model);
                self.release();
                return Err(e);
            }
        }
        let next = KEEP_ALIVE.saturating_sub(self.last_keep_alive.elapsed()).min(idle);
        Ok(match self.confirm_by {
            Some(at) => next.min(at.saturating_duration_since(Instant::now())),
            None => next,
        })
    }
}

impl Drop for CorsairTask {
    fn drop(&mut self) {
        self.release();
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
}
