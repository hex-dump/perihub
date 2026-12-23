//! The Attack Shark X11, on its cable (`1d57:fa55`) and through its 2.4 GHz receiver (`1d57:fa60`). Described in
//! `docs/protocols/attack-shark-x11.md`, from the USB recordings and the hardware tests of MIT projects; no code was
//! copied. Nobody has tried it with PeriHub yet.
//!
//! The receiver's USB id is shared with other Attack Shark mice, so nothing is sent through it until the mouse has said by
//! itself which model it is. Every read must be asked for with report `a0` and is answered once. The settings are read again
//! only when they may have changed: asking every few seconds could keep the mouse awake.
//!
//! The mouse stores every change by itself: only Save to memory, with backup, read-back and undo, on the profile in use.
//! Report `10` restarts the mouse in its bootloader even when it is only read, so it is never named here. It is on the same
//! interface, which is why the mouse is not opened on Linux for now (see [`super::opened_on_linux`]).

use std::time::{Duration, Instant};

use super::task::Driver;
use super::{
    ButtonView, Choice, Command, DpiLimits, Effect, Io, Kind, Led, LedLimits, Limits, Model, Protocol, Reading,
    Settings, hex,
};
use crate::color::Rgb;
use crate::error::{Error, Result};

const VENDOR: u16 = 0x1D57;
const RECEIVER: u16 = 0xFA60;
const CABLE: u16 = 0xFA55;

/// How the X11 names itself in the reports it sends (byte 1).
const X11: u8 = 0x55;
/// The name shown until the mouse behind the receiver has said that it is an X11.
const UNNAMED: &str = "mouse (receiver fa60)";

const DPI: u8 = 0x04;
const PREFERENCES: u8 = 0x05;
const POLLING: u8 = 0x06;
const BUTTONS: u8 = 0x08;
const PROFILE: u8 = 0x0C;
const PERMISSION: u8 = 0xA0;

/// The feature reports PeriHub reads: number, length, and length on the cable, all with the report number.
const REPORTS: [(u8, u8, u8); 5] =
    [(PROFILE, 10, 6), (DPI, 56, 52), (PREFERENCES, 15, 13), (POLLING, 9, 9), (BUTTONS, 59, 59)];
const PERMISSION_LEN: usize = 8;

/// The mouse needs this long between two reports, or it stops answering.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 250 });
/// How often the permission of a read is looked at.
const PERMISSION_TRIES: usize = 8;
/// The longest wait for the mouse's answer to a write: 10 to 61 ms in the tests of the source.
const ANSWER_WAIT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1000 });
/// How long a reading waits for the first report of a mouse behind the receiver.
const FIRST_REPORT_WAIT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1000 });

// What the mouse sends by itself (input report 3).
const EVENTS: u8 = 0x03;
const EVENT_LEN: usize = 5;
const STAGE_EVENT: u8 = 0x10;
const BATTERY_EVENTS: [u8; 2] = [0x40, 0x41];
const ANSWER_EVENT: u8 = 0x50;
const PROFILE_EVENT: u8 = 0x80;

const STAGES: usize = 8;
const MAX_PROFILES: u8 = 5;
const DPI_LIMITS: DpiLimits = DpiLimits { min: 50, max: 22_000, step: 50 };
const RATES: [(u8, u16); 4] = [(0x08, 125), (0x04, 250), (0x02, 500), (0x01, 1000)];
const MODES: [(u8, &str); 7] = [
    (0, "Off"),
    (1, "Static"),
    (2, "Breathing"),
    (3, "Neon"),
    (4, "Colour breathing"),
    (5, "Static, colour of the DPI level"),
    (6, "Breathing, colour of the DPI level"),
];

const ANGLE_SNAPPING: &str = "angle_snapping";
const RIPPLE_CONTROL: &str = "ripple_control";
const DEBOUNCE: &str = "debounce";
const BRIGHTNESS: &str = "light_brightness";
const SPEED: &str = "light_speed";
const STAGE_LIGHT: &str = "dpi_light";

/// Everything PeriHub may send. A read is asked for by naming the report and its length; no other report can be named.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &[PERMISSION, PROFILE, 10, 0], at: 0, effect: Effect::Read, name: "ask to read the profile" },
    Command { prefix: &[PERMISSION, DPI, 56, 0], at: 0, effect: Effect::Read, name: "ask to read the DPI" },
    Command { prefix: &[PERMISSION, PREFERENCES, 15, 0], at: 0, effect: Effect::Read, name: "ask to read lighting" },
    Command { prefix: &[PERMISSION, POLLING, 9, 0], at: 0, effect: Effect::Read, name: "ask to read the polling rate" },
    Command { prefix: &[PERMISSION, BUTTONS, 59, 0], at: 0, effect: Effect::Read, name: "ask to read the buttons" },
    Command { prefix: &[DPI, 56], at: 0, effect: Effect::Change, name: "DPI" },
    Command { prefix: &[PREFERENCES, 15], at: 0, effect: Effect::Change, name: "lighting and debounce" },
    Command { prefix: &[POLLING, 9], at: 0, effect: Effect::Change, name: "polling rate" },
];

pub const MODELS: &[Model] = &[Model {
    vendor_id: VENDOR,
    product_ids: &[RECEIVER, CABLE],
    brand: "Attack Shark",
    name: "X11",
    kind: Kind::Mouse,
    interface: Some(2),
    usage_page: Some(0x000B),
    protocol: Protocol::AttackShark,
}];

/// The usage page of the collection with the mouse's own reports, on the same interface: a path of its own on Windows.
pub const EVENTS_PAGE: u16 = 0x000A;

/// The byte of a sensor resolution, in steps of 42.5 DPI from 42.5. 300 is the one value the recordings store one step lower.
fn step_of(dpi: u16) -> u8 {
    match dpi {
        300 => 6,
        d => ((2 * u32::from(d) - 1) / 85) as u8,
    }
}

/// How a DPI value is stored: its byte, the flag in the second table, and its bit in the two masks. `None`: a value the
/// mouse does not take as it is.
fn encode_dpi(dpi: u16) -> Option<(u8, u8, bool)> {
    match dpi {
        50..=10_000 if dpi.is_multiple_of(50) => Some((step_of(dpi), 0, false)),
        10_100..=12_000 if dpi.is_multiple_of(100) => Some((step_of(dpi / 2), 1, false)),
        12_100..=20_000 if dpi.is_multiple_of(100) => Some((step_of(dpi / 2), 0, true)),
        20_200..=22_000 if dpi.is_multiple_of(200) => Some((step_of(dpi / 4), 1, true)),
        _ => None,
    }
}

fn decode_dpi(stored: (u8, u8, bool)) -> Option<u16> {
    (DPI_LIMITS.min..=DPI_LIMITS.max).step_by(50).find(|&dpi| encode_dpi(dpi) == Some(stored))
}

fn sum(bytes: &[u8]) -> [u8; 2] {
    bytes.iter().map(|&b| u16::from(b)).sum::<u16>().to_be_bytes()
}

/// Where a report keeps the sum of its bytes from the third on.
fn sum_at(report: u8) -> Option<usize> {
    match report {
        DPI => Some(50),
        PREFERENCES => Some(11),
        BUTTONS => Some(57),
        _ => None,
    }
}

/// The profile in use and how many there are. The sources show the two pairs (a number and its complement) at two
/// places, which cannot be taken for each other.
fn profiles_of(r: &[u8]) -> Option<(u8, u8)> {
    let pairs = |at: usize| {
        let p = r.get(at..at + 4)?;
        let good = p[1] == !p[0] && p[3] == !p[2] && (1..=MAX_PROFILES).contains(&p[2]) && (1..=p[2]).contains(&p[0]);
        good.then_some((p[0], p[2]))
    };
    pairs(2).or_else(|| pairs(3))
}

/// What the mouse stores, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stored {
    profile: u8,
    profiles: u8,
    dpi: Vec<u8>,
    preferences: Vec<u8>,
    polling: Vec<u8>,
    /// Only shown: a mouse that does not give them is not in trouble.
    buttons: Option<Vec<u8>>,
}

impl Stored {
    fn report(&mut self, id: u8) -> &mut Vec<u8> {
        match id {
            DPI => &mut self.dpi,
            PREFERENCES => &mut self.preferences,
            _ => &mut self.polling,
        }
    }

    /// The enabled DPI levels, by their place in the report.
    fn stages(&self) -> Vec<usize> {
        (0..STAGES).filter(|i| (self.dpi[5] >> i) & 1 == 1).collect()
    }

    fn dpi_of(&self, stage: usize) -> Option<u16> {
        decode_dpi((self.dpi[8 + stage], self.dpi[16 + stage], (self.dpi[6] >> stage) & 1 == 1))
    }

    fn stage_color(&self, stage: usize) -> Rgb {
        Rgb::from_bytes(&self.dpi[25 + 3 * stage..28 + 3 * stage])
    }

    /// What the page shows. An error: something is not as documented, and nothing may be changed.
    fn reading(&self, wired: bool) -> std::result::Result<Reading, String> {
        let (dpi, p) = (&self.dpi, &self.preferences);
        let mut reading = Reading { active_profile: Some(self.profile), ..Default::default() };
        let mut limits = Limits::default();
        let mut settings = Settings::default();
        let mut detail = |label: &str, value: String| reading.details.push((label.into(), value));

        let stages = self.stages();
        // The second mask repeats the first in the recordings; attack-shark-x11-windows leaves it at 0.
        if stages.is_empty() || (dpi[7] != dpi[6] && dpi[7] != 0) {
            return Err(format!("DPI levels {}", hex(&dpi[5..8])));
        }
        match stages.iter().map(|&s| self.dpi_of(s)).collect::<Option<Vec<u16>>>() {
            Some(levels) => {
                settings.dpi_levels = levels;
                limits.dpi = Some(DPI_LIMITS);
            }
            // Values over 22000 DPI, which no recording shows: the other settings can still be changed.
            None => {
                let levels: Vec<String> =
                    stages.iter().map(|&s| self.dpi_of(s).map_or("not known".into(), |d| d.to_string())).collect();
                detail("DPI levels", format!("{} (not changed: PeriHub does not know one of them)", levels.join(", ")));
            }
        }
        reading.active_dpi = stages.iter().position(|s| s + 1 == usize::from(dpi[24])).map(|i| i as u8 + 1);

        let rate = RATES.iter().find(|(code, _)| *code == self.polling[3]);
        let (_, hz) = rate.ok_or_else(|| format!("polling rate {:02x}", self.polling[3]))?;
        settings.polling_hz = Some(*hz);
        if wired {
            detail("Polling rate", "changed only through the receiver for now".into());
        } else {
            limits.polling_hz = RATES.iter().map(|(_, hz)| *hz).collect();
        }

        let mut option = |id: &'static str, label: &'static str, value: u8, values: Vec<(u16, String)>| {
            let value = u16::from(value);
            if super::label_of(&values, value).is_none() {
                return Err(format!("{label} {value}"));
            }
            settings.options.insert(id.into(), value);
            limits.options.push(Choice { id, label, values });
            Ok(())
        };
        let switch = || vec![(0, "Off".into()), (1, "On".into())];
        option(ANGLE_SNAPPING, "Angle snapping", dpi[3] & 0x0F, switch())?;
        option(RIPPLE_CONTROL, "Ripple control", dpi[4] & 0x0F, switch())?;
        let ms = (4..=50).step_by(2).map(|ms| (ms, format!("{ms} ms"))).collect();
        option(DEBOUNCE, "Debounce time", p[10].saturating_mul(2), ms)?;
        let levels = (1..=8).map(|n| (n, n.to_string())).collect();
        option(BRIGHTNESS, "Light brightness", p[5] & 0x0F, levels)?;
        // The mouse counts the other way round: 5 is the slowest.
        let speeds = (1..=5u16)
            .map(|n| (n, format!("{n}{}", [" (slowest)", "", "", "", " (fastest)"][usize::from(n) - 1])))
            .collect();
        option(SPEED, "Light speed", 6u8.saturating_sub(p[4] & 0x0F), speeds)?;
        let shown = [(0, "Off"), (1, "Blinks"), (2, "Stays on for a few seconds")];
        let shown = shown.iter().map(|(n, label)| (*n, (*label).to_string())).collect();
        option(STAGE_LIGHT, "Light when the DPI level changes", dpi[49], shown)?;

        let led = |mode: u8, color: Rgb| Led { mode, brightness: None, color };
        settings.leds.push(led(p[3] >> 4, Rgb::from_bytes(&p[6..9])));
        limits.leds.push(LedLimits { name: "Light".into(), modes: MODES.to_vec(), brightness_step: None, color: true });
        for (n, &stage) in stages.iter().enumerate() {
            settings.leds.push(led(0, self.stage_color(stage)));
            let name = format!("DPI level {}", n + 1);
            limits.leds.push(LedLimits { name, modes: Vec::new(), brightness_step: None, color: true });
        }

        let half_minutes = p[9];
        detail("Sleep after", format!("{} min", f32::from(half_minutes) / 2.0));
        detail("Deep sleep after", format!("{} min", (p[4] & 0xF0) | (p[5] >> 4)));
        reading.buttons = self.buttons.as_deref().map(buttons).unwrap_or_default();
        reading.settings = settings;
        reading.limits = limits;
        Ok(reading)
    }

    /// The reports that hold `wanted`, the rest as read.
    fn with(&self, wanted: &Settings, wired: bool) -> Result<Stored> {
        let mut new = self.clone();
        let option = |id: &str, max: u16| {
            let value = wanted.options.get(id).copied().filter(|&v| v <= max);
            value.map(|v| v as u8).ok_or_else(|| Error::Invalid(id.into()))
        };
        let stages = self.stages();
        for (&stage, &dpi) in stages.iter().zip(&wanted.dpi_levels) {
            if self.dpi_of(stage) == Some(dpi) {
                continue;
            }
            let (step, flag, high) = encode_dpi(dpi).ok_or_else(|| Error::Invalid(format!("{dpi} DPI")))?;
            new.dpi[8 + stage] = step;
            new.dpi[16 + stage] = flag;
            new.dpi[6] = (new.dpi[6] & !(1 << stage)) | (u8::from(high) << stage);
            new.dpi[7] = new.dpi[6];
        }
        new.dpi[3] = (self.dpi[3] & 0xF0) | option(ANGLE_SNAPPING, 1)?;
        new.dpi[4] = (self.dpi[4] & 0xF0) | option(RIPPLE_CONTROL, 1)?;
        new.dpi[49] = option(STAGE_LIGHT, 2)?;
        let (light, colors) = wanted.leds.split_first().ok_or_else(|| Error::Invalid("lighting".into()))?;
        for (&stage, led) in stages.iter().zip(colors) {
            new.dpi[25 + 3 * stage..28 + 3 * stage].copy_from_slice(&led.color.to_bytes());
        }

        let p = &mut new.preferences;
        p[3] = (p[3] & 0x0F) | (light.mode << 4);
        p[4] = (p[4] & 0xF0) | 6u8.saturating_sub(option(SPEED, 5)?);
        p[5] = (p[5] & 0xF0) | option(BRIGHTNESS, 8)?;
        p[6..9].copy_from_slice(&light.color.to_bytes());
        p[10] = option(DEBOUNCE, 50)? / 2;

        let hz = wanted.polling_hz.unwrap_or_default();
        let (rate, _) = RATES.iter().find(|(_, r)| *r == hz).ok_or_else(|| Error::Invalid(format!("{hz} Hz")))?;
        if *rate != self.polling[3] && wired {
            return Err(Error::Invalid("the polling rate is changed only through the receiver".into()));
        }
        new.polling[3..5].copy_from_slice(&[*rate, !*rate]);

        for id in [DPI, PREFERENCES] {
            let at = sum_at(id).expect("both have a sum");
            let report = new.report(id);
            let total = sum(&report[3..at]);
            report[at..at + 2].copy_from_slice(&total);
        }
        Ok(new)
    }
}

/// The assignments of the 18 places of report 8 the recordings explain. Which button each place stands for is not known for
/// all of them, so the places are numbered.
fn buttons(report: &[u8]) -> Vec<ButtonView> {
    let action = |a: &[u8]| match (a[0], a[1], a[2]) {
        (0x01, ..) => "Disabled".into(),
        (0x02, ..) => "Left click".into(),
        (0x03, ..) => "Right click".into(),
        (0x04, ..) => "Middle click".into(),
        (0x05, ..) => "Back".into(),
        (0x06, ..) => "Forward".into(),
        (0x09, ..) => "Scroll up".into(),
        (0x0A, ..) => "Scroll down".into(),
        (0x0D, ..) => "Next DPI level".into(),
        _ => format!("{} (as stored)", hex(a)),
    };
    let places = report[3..57].chunks(3).enumerate().filter(|(_, a)| a[0] != 0);
    places.map(|(i, a)| ButtonView { name: format!("Place {}", i + 1), action: action(a) }).collect()
}

#[derive(Default)]
pub struct AttackShark {
    wired: bool,
    /// The report descriptor was looked at and has the documented reports.
    checked: bool,
    /// The mouse's own reports can be read.
    listens: bool,
    /// The model the mouse named in its own reports.
    model: Option<u8>,
    /// The mouse sent something since it last did not let a report be read.
    awake: bool,
    battery: Option<(u8, bool)>,
    /// The mouse's answer to a write: its status (0 is good) and the report it is about.
    answer: Option<(u8, u8)>,
    stored: Option<Stored>,
    /// The DPI level or the profile was changed on the mouse since `stored` was read.
    outdated: bool,
    /// Something was sent since `stored` was read, or is about to be: only what the mouse says now counts.
    ask_again: bool,
    last_sent: Option<Instant>,
}

impl AttackShark {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the interface has the documented reports. Nothing is sent to the mouse.
    ///
    /// The mouse declares these reports as constant data, which Windows leaves out of the descriptor it rebuilds. There the
    /// collection was found by its usage page and has the one of the mouse's own reports beside it: a descriptor that lists
    /// no feature report says nothing against it.
    fn check_descriptor(&mut self, io: &mut Io) -> Result<()> {
        let unexpected = || Error::Protocol("its report descriptor is not the X11's".into());
        let descriptor = match io.report_descriptor() {
            Err(_) if io.has_second() => Vec::new(),
            other => other?,
        };
        if super::descriptor_carries_typing(&descriptor) {
            return Err(unexpected());
        }
        let collections = crate::hid_descriptor::summarize(&descriptor).unwrap_or_default();
        let reports: Vec<_> = collections.into_iter().flat_map(|c| c.reports).collect();
        let left_out = io.has_second() && reports.iter().all(|r| r.feature == 0);
        let wanted = REPORTS.iter().map(|&(id, long, short)| (id, if self.wired { short } else { long }));
        for (id, len) in wanted.chain([(PERMISSION, PERMISSION_LEN as u8)]) {
            if !left_out && !reports.iter().any(|r| r.id == id && r.feature == u32::from(len)) {
                return Err(unexpected());
            }
        }
        self.listens = io.has_second() || reports.iter().any(|r| r.id == EVENTS && r.input > 0);
        self.checked = true;
        Ok(())
    }

    fn hear(&mut self, report: &[u8]) {
        let &[EVENTS, model, event, a, b, ..] = report else { return };
        // Only the reports a source explains say which mouse it is.
        if !BATTERY_EVENTS.contains(&event) && ![STAGE_EVENT, ANSWER_EVENT, PROFILE_EVENT].contains(&event) {
            return;
        }
        if matches!(model, 0x00 | 0xFF) {
            return;
        }
        self.model = Some(model);
        self.awake = true;
        match event {
            STAGE_EVENT | PROFILE_EVENT => self.outdated = true,
            ANSWER_EVENT => self.answer = Some((a, b)),
            // 1 on its battery, 2 full, 3 charging.
            _ if (1..=3).contains(&a) && b <= 100 => self.battery = Some((b, a != 1)),
            _ => {}
        }
    }

    /// Takes what the mouse sent by itself: what is waiting, then what comes until `done` or for `wait`.
    fn listen(&mut self, io: &mut Io, wait: Duration, done: impl Fn(&Self) -> bool) -> Result<()> {
        if !self.listens {
            return Ok(());
        }
        let end = Instant::now() + wait;
        while !done(self) {
            let left = end.saturating_duration_since(Instant::now());
            match io.next_report_second(left)? {
                Some(report) if report.len() >= EVENT_LEN => self.hear(&report),
                Some(_) => {}
                None if left.is_zero() => break,
                None => {}
            }
        }
        Ok(())
    }

    /// Sends a feature report, not sooner after the one before than the mouse can take.
    fn send(&mut self, io: &mut Io, report: &[u8]) -> Result<()> {
        if let Some(last) = self.last_sent {
            std::thread::sleep(PAUSE.saturating_sub(last.elapsed()));
        }
        let sent = io.send_numbered(report);
        self.last_sent = Some(Instant::now());
        sent
    }

    /// Reads one report of `profile`: asks for it, waits until the mouse allows it, and takes it once.
    /// [`Error::Timeout`]: the mouse did not allow it, as when it is asleep.
    fn fetch(&mut self, io: &mut Io, id: u8, profile: u8) -> Result<Vec<u8>> {
        match self.fetch_once(io, id, profile) {
            // A lost answer: the whole sequence again, once.
            Err(Error::Hid(_) | Error::Protocol(_)) => self.fetch_once(io, id, profile),
            other => other,
        }
    }

    fn fetch_once(&mut self, io: &mut Io, id: u8, profile: u8) -> Result<Vec<u8>> {
        let &(_, len, cable_len) = REPORTS.iter().find(|(r, ..)| *r == id).expect("a report of the table");
        self.send(io, &[PERMISSION, id, len, 0, profile, 0, 0, 0])?;
        let mut allowed = false;
        for _ in 0..PERMISSION_TRIES {
            std::thread::sleep(PAUSE);
            let mut answer = [0u8; PERMISSION_LEN];
            let n = io.read_numbered(PERMISSION, &mut answer)?;
            match answer[..2] {
                [PERMISSION, 1] if n >= 2 => {
                    allowed = true;
                    break;
                }
                [PERMISSION, 0] if n >= 2 => {}
                _ => return Err(Error::Protocol(format!("permission to read {id:02x}: {}", hex(&answer)))),
            }
        }
        if !allowed {
            return Err(Error::Timeout);
        }
        let mut report = vec![0u8; usize::from(len)];
        let n = io.read_numbered(id, &mut report)?;
        let mine = id == PROFILE || report[2] == profile;
        let summed = sum_at(id).is_none_or(|at| sum(&report[3..at]) == report[at..at + 2]);
        let paired = id != POLLING || report[4] == !report[3];
        if n < usize::from(if self.wired { cable_len } else { len })
            || report[..2] != [id, len]
            || !(mine && summed && paired)
        {
            return Err(Error::Protocol(format!("report {id:02x}, {n} bytes: {}", hex(&report))));
        }
        Ok(report)
    }

    fn fetch_profile(&mut self, io: &mut Io) -> Result<(u8, u8)> {
        let report = self.fetch(io, PROFILE, 0)?;
        profiles_of(&report).ok_or_else(|| Error::Protocol(format!("profile: {}", hex(&report))))
    }

    fn fetch_all(&mut self, io: &mut Io) -> Result<Stored> {
        let (profile, profiles) = self.fetch_profile(io)?;
        let dpi = self.fetch(io, DPI, profile)?;
        let preferences = self.fetch(io, PREFERENCES, profile)?;
        let polling = self.fetch(io, POLLING, profile)?;
        let buttons = match self.fetch(io, BUTTONS, profile) {
            Ok(report) => Some(report),
            Err(Error::Protocol(_) | Error::Timeout) => None,
            Err(e) => return Err(e),
        };
        Ok(Stored { profile, profiles, dpi, preferences, polling, buttons })
    }

    /// Sends one settings report and makes sure the mouse has it.
    fn store(&mut self, io: &mut Io, report: &[u8], profile: u8) -> Result<()> {
        let id = report[0];
        let &(_, _, cable_len) = REPORTS.iter().find(|(r, ..)| *r == id).expect("a report of the table");
        let sent = if self.wired { &report[..usize::from(cable_len)] } else { report };
        // From here on what was read is no longer what the mouse holds.
        self.ask_again = true;
        for last in [false, true] {
            self.listen(io, Duration::ZERO, |_| false)?;
            self.answer = None;
            match self.send(io, sent) {
                // On the cable a write can stall once: the same report again.
                Err(Error::Hid(_)) if !last => continue,
                other => other?,
            }
            self.listen(io, ANSWER_WAIT, |s| s.answer.is_some_and(|(_, about)| about == id))?;
            match self.answer.filter(|&(_, about)| about == id) {
                Some((0, _)) => return Ok(()),
                Some((status, _)) => {
                    return Err(Error::Protocol(format!("the mouse refused report {id:02x} (status {status})")));
                }
                // The answer gets lost sometimes: what the mouse holds decides.
                None => {
                    if self.fetch(io, id, profile)?[..sent.len()] == *sent {
                        return Ok(());
                    }
                }
            }
        }
        Err(Error::Protocol(format!("the mouse did not take report {id:02x}")))
    }

    fn waiting(&self, status: &str) -> Reading {
        Reading {
            battery: self.battery,
            details: vec![("Status".into(), status.into())],
            waiting: true,
            ..Default::default()
        }
    }

    /// Keeps the reports of the last reading in what a test report shows, when nothing was asked in this one.
    fn note_stored(&self, io: &mut Io) {
        let Some(s) = &self.stored else { return };
        io.note_line("not asked again, as last read:".into());
        for report in [Some(&s.dpi), Some(&s.preferences), Some(&s.polling), s.buttons.as_ref()].into_iter().flatten() {
            io.note_line(format!("  feature {}: {}", report[0], hex(report)));
        }
    }
}

fn trouble(problem: String) -> Reading {
    Reading { problem: Some(problem), ..Default::default() }
}

impl Driver for AttackShark {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn identify(&mut self, _vendor_id: u16, product_id: u16) {
        self.wired = product_id == CABLE;
    }

    /// Other mice share the receiver's USB id: only one that says so is called X11.
    fn model_variant(&self) -> Option<&'static str> {
        Some(match self.model {
            Some(X11) => MODELS[0].name,
            None if self.wired => MODELS[0].name,
            _ => UNNAMED,
        })
    }

    fn source(&self) -> &'static str {
        "attack-shark-x11-driver and attack-shark-x11-windows"
    }

    fn profiles(&self) -> u8 {
        self.stored.as_ref().map_or(MAX_PROFILES, |s| s.profiles)
    }

    fn can_save(&self) -> bool {
        false
    }

    fn changes_stay(&self) -> bool {
        true
    }

    /// Above 10000 the mouse stores steps of 100, above 20000 steps of 200: the value below.
    fn normalize(&self, wanted: &Settings) -> Settings {
        let mut wanted = wanted.clone();
        for dpi in wanted.dpi_levels.iter_mut().filter(|d| DPI_LIMITS.accepts(**d)) {
            *dpi -= match *dpi {
                20_001.. => *dpi % 200,
                10_001.. => *dpi % 100,
                _ => 0,
            };
        }
        wanted
    }

    fn read_again(&mut self) {
        self.ask_again = true;
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        if !self.checked {
            match self.check_descriptor(io) {
                Err(Error::Hid(e)) => return Err(Error::Hid(e)),
                Err(e) => return Ok(trouble(format!("{e}: nothing was sent to it"))),
                Ok(()) => {}
            }
        }
        self.listen(io, Duration::ZERO, |_| false)?;
        if !self.wired {
            self.listen(io, FIRST_REPORT_WAIT, |s| s.model.is_some())?;
        }
        if let Some(other) = self.model.filter(|&m| m != X11) {
            return Ok(trouble(format!(
                "the mouse calls itself model {other:02x}, not X11 ({X11:02x}): its settings are not read"
            )));
        }
        if self.model.is_none() && !self.wired {
            return Ok(self.waiting(
                "waiting for the mouse to say which model it is: turn it on and move it. Nothing is sent to it until then",
            ));
        }
        if self.stored.is_none() || self.outdated || self.ask_again {
            if self.stored.is_none() && !self.wired && !self.awake {
                return Ok(self.waiting("the mouse does not let its settings be read yet: move it"));
            }
            match self.fetch_all(io) {
                Ok(stored) => {
                    self.stored = Some(stored);
                    self.outdated = false;
                    self.ask_again = false;
                }
                Err(e) if self.ask_again => return Err(e),
                Err(Error::Timeout) => {
                    self.awake = false;
                    if self.stored.is_none() {
                        return Ok(self.waiting("the mouse does not let its settings be read yet: move it"));
                    }
                }
                Err(Error::Protocol(why)) => return Ok(trouble(format!("unexpected answer: {why}"))),
                Err(Error::Hid(e)) if self.stored.is_none() => {
                    return Ok(trouble(format!("the mouse refused a read: {e}")));
                }
                Err(e) => return Err(e),
            }
        } else {
            self.note_stored(io);
        }
        let stored = self.stored.as_ref().expect("read above, or before");
        Ok(match stored.reading(self.wired) {
            Ok(reading) => Reading { battery: self.battery, ..reading },
            Err(why) => trouble(format!("unexpected value: {why}")),
        })
    }

    /// What was read just before the change (see [`Driver::read_again`]), with only what differs changed: a write replaces a
    /// whole report.
    fn apply(&mut self, io: &mut Io, _from: &Settings, to: &Settings) -> Result<()> {
        let nothing = || Error::Invalid("the settings of the mouse were not read".into());
        let mut now = self.stored.clone().ok_or_else(nothing)?;
        let mut new = now.with(to, self.wired)?;
        for id in [DPI, PREFERENCES, POLLING] {
            if new.report(id) != now.report(id) {
                let report = new.report(id).clone();
                self.store(io, &report, now.profile)?;
            }
        }
        Ok(())
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("this mouse stores every change by itself".into()))
    }
}

#[cfg(test)]
mod tests;
