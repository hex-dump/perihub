//! Corsair mice of the older protocol (the one the K55 RGB speaks too, see [`super::corsair_legacy`]): the SCIMITAR RGB
//! (`1b1c:1b1e`), the HARPOON RGB (`1b1c:1b3c`, read-only) and the SCIMITAR PRO RGB (`1b1c:1b3e`, read-only
//! identification). The protocol is in `docs/protocols/corsair-legacy-mouse.md`, written from USB recordings of iCUE in
//! issues #298 and #601, the HID descriptors in issues #412 and #601, and facts in ckb-next and OpenRGB (GPL: no code
//! was copied).
//!
//! The SCIMITAR RGB and HARPOON RGB are asked on their control interface (1, usage page `ffc2`) and, on the firmware of
//! the recording, answer on their first interface (0), in report 0e: PeriHub opens that collection too and reads the
//! answers there (and on the control interface, for firmware that answers there). It reads the identification
//! (firmware, bootloader, polling interval, kind), the six DPI settings of the mouse's own profile (the two DPI values,
//! the colour of the DPI light), which of them are on and which is in use. The page keeps to read-only, with the
//! reason, if any of it does not look as documented.
//!
//! The SCIMITAR PRO RGB (`1b1c:1b3e`) has a keyboard collection (`0001/0006`, report `10`) on interface 0 and its
//! capture in issue #601 is truncated after identification (which it answered as a feature report on interface 1) and
//! `0e 17 04`. PeriHub opens only interface 1 for it, sends only `0e 01` (feature report first, then output report on
//! interface 1), and keeps it strictly read-only.
//!
//! What PeriHub changes on the SCIMITAR RGB: the DPI of the five stages (1 to 5) of the mouse's own profile, written the
//! way iCUE wrote them in the recording, read back and undone like every experimental change; the mouse keeps them. The
//! lighting is sent one setting at a time, as blind settings: no source reads the zones back. The HARPOON RGB has no
//! USB recording of iCUE yet and is strictly read-only: only `0e` read commands are listed or allowed, with zero `07`
//! writes. Nothing else is sent: the key input table, the special-function switch (it takes the DPI buttons away from
//! the mouse), the software DPI settings, the choice of the stage in use and the mask of stages on are in the protocol
//! page as left out.

use std::time::Duration;

use super::corsair_legacy::{GET, HARDWARE, IDENT, Ident, LIGHTING, PACKET, SET, SOFTWARE, packet, refused};
use super::task::Driver;
use super::{
    BlindKind, BlindSetting, BlindValue, Command, DpiLimits, Effect, Io, Kind, Limits, Model, Protocol, Reading,
    Settings,
};
use crate::color::Rgb;
use crate::error::{Error, Result};

pub const VENDOR: u16 = crate::corsair::CORSAIR;
pub const SCIMITAR_RGB: u16 = 0x1B1E;
pub const HARPOON_RGB: u16 = 0x1B3C;
pub const SCIMITAR_PRO_RGB: u16 = 0x1B3E;

/// Per-model parameters for Corsair legacy mice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub product_id: u16,
    pub model_name: &'static str,
    pub read_only: bool,
    /// Only read identification (`0e 01`) on the control interface (interface 1), never opening interface 0.
    pub ident_only: bool,
}
/// The control interface, where the requests go: the same number as the other Corsair devices'.
const INTERFACE: i32 = crate::corsair::CONTROL_INTERFACE;
const USAGE_PAGE: u16 = 0xFFC2;

/// How long the mouse has to answer a read.
const TIMEOUT: Duration = Duration::from_millis(1000);
/// How long to wait before reading the feature report that follows a request sent as one.
const FEATURE_WAIT: Duration = Duration::from_millis(30);

/// The field of the DPI settings and of the mouse's other settings (`0e 13`, `07 13`).
const MOUSE: u8 = 0x13;
/// The DPI stage in use, and the stages that are on, as a mask of the six DPI settings (read with `01` after them).
const IN_USE: u8 = 0x02;
const MASK: u8 = 0x05;
/// The first of the six DPI settings (`d0` to `d5`).
const DPI: u8 = 0xD0;
/// The mouse's own profile, as opposed to the one iCUE keeps in the computer's memory (`00`).
const PROFILE: u8 = 0x01;
/// The colours of the lighting zones.
const ZONE_COLORS: u8 = 0x22;
/// The lighting control byte for a mouse: 1 turns the software lighting on (ckb-next, OpenRGB).
const MOUSE_LIGHTING: u8 = 0x01;

/// The kind byte of the identification: a mouse.
const KIND_MOUSE: u8 = 0xC1;

/// The six DPI settings, the first (`d0`) not shown as a level.
const SETTINGS: usize = 6;
/// The stages shown as DPI levels: `d1` to `d5`.
const STAGES: usize = 5;
/// The lighting zones the recording sends, numbered from 1.
const ZONES: usize = 5;
/// What PeriHub accepts as a DPI: the maker publishes 12000 for this mouse; the step is a guess that the read back
/// after a change checks (the recording uses multiples of 100).
const DPI_MIN: u16 = 100;
const DPI_MAX: u16 = 12_000;
const DPI_STEP: u16 = 100;

pub const ZONE_IDS: [&str; ZONES] = ["zone-1", "zone-2", "zone-3", "zone-4", "zone-5"];
const ZONE_LABELS: [&str; ZONES] = ["Zone 1", "Zone 2", "Zone 3", "Zone 4", "Zone 5"];
pub const ALL_ID: &str = "colour";
pub const CONTROL_ID: &str = "control";
const PERIHUB: &str = "PeriHub, with the colours above";
/// What the page and the test report say the DPI rows are: the mouse's own profile (mode `01`), which is not the one
/// iCUE shows. In the recording of issue #298 iCUE writes its own DPI with mode `00`, and the report of issue #318 has
/// a mouse whose own profile holds 100 DPI in four settings while iCUE showed 800 to 9000.
const ONBOARD: &str =
    "the mouse's own memory (iCUE may keep other DPI in the computer, and PeriHub does not read those)";
const MOUSE_ITSELF: &str = "The mouse itself";

const fn read(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Read, name }
}

const fn change(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Change, name }
}

/// Identification-only commands: zero DPI or write commands are listed or allowed.
pub const IDENT_ONLY_COMMANDS: &[Command] = &[read(&[GET, IDENT], "read identification")];

/// Read-only commands: identification, DPI stage in use, stages that are on, and the six DPI settings of the mouse's
/// own profile. Zero write (`07`) commands are listed or allowed.
pub const READ_ONLY_COMMANDS: &[Command] = &[
    read(&[GET, IDENT], "read identification"),
    read(&[GET, MOUSE, IN_USE, PROFILE], "read DPI stage in use"),
    read(&[GET, MOUSE, MASK, PROFILE], "read DPI stages that are on"),
    read(&[GET, MOUSE, DPI, PROFILE], "read DPI setting 0"),
    read(&[GET, MOUSE, DPI + 1, PROFILE], "read DPI setting 1"),
    read(&[GET, MOUSE, DPI + 2, PROFILE], "read DPI setting 2"),
    read(&[GET, MOUSE, DPI + 3, PROFILE], "read DPI setting 3"),
    read(&[GET, MOUSE, DPI + 4, PROFILE], "read DPI setting 4"),
    read(&[GET, MOUSE, DPI + 5, PROFILE], "read DPI setting 5"),
];

/// Everything PeriHub may send to the SCIMITAR RGB: the identification, the reads of the DPI settings, the writes of DPI
/// stages 1 to 5 of the mouse's own profile, and the lighting (software control and the colours of the zones). Every
/// other field is left out: the special-function switch (07 04), the software DPI settings (07 13 with 00), the mask
/// and the stage in use (07 13 05, 07 13 02), the key input table (07 40), the resets (07 02), the firmware update
/// (07 0c, 07 0d).
pub const COMMANDS: &[Command] = &[
    read(&[GET, IDENT], "read identification"),
    read(&[GET, MOUSE, IN_USE, PROFILE], "read DPI stage in use"),
    read(&[GET, MOUSE, MASK, PROFILE], "read DPI stages that are on"),
    read(&[GET, MOUSE, DPI, PROFILE], "read DPI setting 0"),
    read(&[GET, MOUSE, DPI + 1, PROFILE], "read DPI setting 1"),
    read(&[GET, MOUSE, DPI + 2, PROFILE], "read DPI setting 2"),
    read(&[GET, MOUSE, DPI + 3, PROFILE], "read DPI setting 3"),
    read(&[GET, MOUSE, DPI + 4, PROFILE], "read DPI setting 4"),
    read(&[GET, MOUSE, DPI + 5, PROFILE], "read DPI setting 5"),
    change(&[SET, MOUSE, DPI + 1, PROFILE], "DPI of stage 1"),
    change(&[SET, MOUSE, DPI + 2, PROFILE], "DPI of stage 2"),
    change(&[SET, MOUSE, DPI + 3, PROFILE], "DPI of stage 3"),
    change(&[SET, MOUSE, DPI + 4, PROFILE], "DPI of stage 4"),
    change(&[SET, MOUSE, DPI + 5, PROFILE], "DPI of stage 5"),
    change(&[SET, LIGHTING, SOFTWARE, 0x00, MOUSE_LIGHTING], "lighting to software"),
    change(&[SET, LIGHTING, HARDWARE], "lighting to hardware"),
    change(&[SET, ZONE_COLORS, ZONES as u8, 0x01], "colours of the five zones"),
];

pub const MODELS: &[Model] = &[
    Model {
        vendor_id: VENDOR,
        product_ids: &[SCIMITAR_RGB],
        brand: "Corsair",
        name: "SCIMITAR RGB",
        kind: Kind::Mouse,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::CorsairLegacyMouse(Params {
            product_id: SCIMITAR_RGB,
            model_name: "SCIMITAR RGB",
            read_only: false,
            ident_only: false,
        }),
    },
    Model {
        vendor_id: VENDOR,
        product_ids: &[HARPOON_RGB],
        brand: "Corsair",
        name: "HARPOON RGB",
        kind: Kind::Mouse,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::CorsairLegacyMouse(Params {
            product_id: HARPOON_RGB,
            model_name: "HARPOON RGB",
            read_only: true,
            ident_only: false,
        }),
    },
    Model {
        vendor_id: VENDOR,
        product_ids: &[SCIMITAR_PRO_RGB],
        brand: "Corsair",
        name: "SCIMITAR PRO RGB",
        kind: Kind::Mouse,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::CorsairLegacyMouse(Params {
            product_id: SCIMITAR_PRO_RGB,
            model_name: "SCIMITAR PRO RGB",
            read_only: true,
            ident_only: true,
        }),
    },
];

/// One DPI setting: the two axes and the colour of the DPI light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stage {
    x: u16,
    y: u16,
    color: Rgb,
}

/// What the mouse's own profile holds of the DPI.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Profile {
    /// The stage in use, as the mouse numbers them (1 to 5 are the levels).
    in_use: u8,
    /// A bit per DPI setting (0 to 5): on.
    mask: u8,
    stages: [Stage; SETTINGS],
}

impl Profile {
    fn on(&self, stage: usize) -> bool {
        self.mask >> stage & 1 == 1
    }

    /// The five levels PeriHub shows, with the DPI of their X axis.
    fn levels(&self) -> Vec<u16> {
        self.stages[1..].iter().map(|s| s.x).collect()
    }

    fn separate_axes(&self) -> bool {
        self.stages[1..].iter().any(|s| s.x != s.y)
    }

    fn details(&self) -> Vec<(String, String)> {
        let mut details = vec![
            ("DPI settings read from".into(), ONBOARD.into()),
            ("DPI stage in use".into(), self.in_use.to_string()),
            (
                "DPI stages that are on".into(),
                (0..SETTINGS).filter(|&n| self.on(n)).map(|n| n.to_string()).collect::<Vec<_>>().join(", "),
            ),
        ];
        for (n, s) in self.stages.iter().enumerate() {
            let axes = if s.x == s.y { format!("{} DPI", s.x) } else { format!("{} × {} DPI", s.x, s.y) };
            let what = if n == 0 { "Sniper DPI".to_string() } else { format!("DPI stage {n}") };
            details
                .push((what, format!("{axes}, light {}, {}", s.color.to_hex(), if self.on(n) { "on" } else { "off" })));
        }
        details
    }
}

/// `07 13 dN 01 00`, the two DPI as little endian words, and the colour: what iCUE wrote for each stage.
fn stage_packet(n: usize, s: &Stage) -> [u8; PACKET] {
    let [xl, xh] = s.x.to_le_bytes();
    let [yl, yh] = s.y.to_le_bytes();
    let [r, g, b] = s.color.to_bytes();
    packet(&[SET, MOUSE, DPI + n as u8, PROFILE, 0x00, xl, xh, yl, yh, r, g, b])
}

/// `07 22 05 01`, then the number and the colour of each zone: what iCUE sent in the recording.
fn zones_packet(zones: &[Rgb; ZONES]) -> [u8; PACKET] {
    let mut p = packet(&[SET, ZONE_COLORS, ZONES as u8, 0x01]);
    for (i, zone) in zones.iter().enumerate() {
        p[4 + 4 * i] = i as u8 + 1;
        p[5 + 4 * i..8 + 4 * i].copy_from_slice(&zone.to_bytes());
    }
    p
}

/// Asks the mouse; an answer repeats the first four bytes of the request (the request's last byte, which the sources
/// call a mode, included).
fn ask(io: &mut Io, request: &[u8]) -> Result<[u8; PACKET]> {
    let wanted = packet(request);
    let mut answer = [0u8; PACKET];
    let echoes = |a: &[u8]| a.len() >= 4 && a[..4] == wanted[..4];
    io.output_exchange_both(&wanted, &mut answer, TIMEOUT, echoes)?;
    Ok(answer)
}

/// Asks the mouse for its identification as a feature report first (observed on SCIMITAR PRO RGB firmware 3.14 in
/// issue #601), falling back to an output report on the control interface if the feature report times out or is
/// refused.
fn ask_ident_feature_first(io: &mut Io, request: &[u8], feature_error: &mut Option<String>) -> Result<[u8; PACKET]> {
    let wanted = packet(request);
    let echoes = |a: &[u8; PACKET]| a[..4] == wanted[..4];
    match io.feature_query(&wanted, FEATURE_WAIT, echoes) {
        Ok(answer) => Ok(answer),
        Err(Error::Timeout) => ask(io, request),
        Err(Error::Hid(why)) => {
            let msg = why.to_string();
            io.note_line(format!("identification as a feature report: {msg}"));
            *feature_error = Some(msg);
            ask(io, request)
        }
        Err(e) => Err(e),
    }
}

/// [`ask`], once more if the mouse gave no answer: a read changes nothing, so asking again is safe. The report of
/// issue #318 has a read that got no answer in the middle of a test whose other reads were answered; one answer
/// that never comes (the mouse busy with another program's request, or a report lost) must not fail a whole reading.
fn ask_again(io: &mut Io, request: &[u8]) -> Result<[u8; PACKET]> {
    match ask(io, request) {
        Err(Error::Timeout) => ask(io, request),
        answer => answer,
    }
}

/// What is wrong with the identification, if that makes it unsafe to go on: another vendor, product or kind.
fn problem(ident: &Ident, params: Params) -> Option<String> {
    if ident.vendor != VENDOR {
        return Some(format!("the identification names the vendor {:04x}, not Corsair ({VENDOR:04x})", ident.vendor));
    }
    if ident.product != params.product_id {
        return Some(format!(
            "the identification names the product {:04x}, not the {} ({:04x})",
            ident.product, params.model_name, params.product_id
        ));
    }
    if ident.kind != KIND_MOUSE {
        return Some(format!(
            "the identification says the device is of kind {:02x}, not a mouse ({KIND_MOUSE:02x})",
            ident.kind
        ));
    }
    None
}

/// The DPI settings of the mouse's own profile. A value the sources do not describe is a problem, which keeps the
/// page read-only: PeriHub would write over it.
fn read_profile(io: &mut Io) -> Result<std::result::Result<Profile, String>> {
    let in_use = ask_again(io, &[GET, MOUSE, IN_USE, PROFILE])?[4];
    let mask = ask_again(io, &[GET, MOUSE, MASK, PROFILE])?[4];
    let mut stages = [Stage { x: 0, y: 0, color: Rgb::BLACK }; SETTINGS];
    for (n, stage) in stages.iter_mut().enumerate() {
        let a = ask_again(io, &[GET, MOUSE, DPI + n as u8, PROFILE])?;
        // The byte before the two DPI is 0 in every answer of the recording: another value is not written over.
        if a[4] != 0 {
            return Ok(Err(format!("DPI setting {n} reads {:02x} where the recording has 00", a[4])));
        }
        let (x, y) = (u16::from_le_bytes([a[5], a[6]]), u16::from_le_bytes([a[7], a[8]]));
        if !(1..=20_000).contains(&x) || !(1..=20_000).contains(&y) {
            return Ok(Err(format!("DPI setting {n} reads {x} × {y}")));
        }
        *stage = Stage { x, y, color: Rgb::from_bytes(&a[9..12]) };
    }
    if mask & 0xC0 != 0 || in_use > 5 {
        return Ok(Err(format!("{mask:02x} as the stages that are on, stage {in_use} in use")));
    }
    Ok(Ok(Profile { in_use, mask, stages }))
}

pub struct CorsairLegacyMouse {
    params: Params,
    ident: Option<Ident>,
    profile: Option<Profile>,
    /// The HID error from the last `ident_only` feature-report attempt, surfaced if the fallback also times out.
    ident_feature_error: Option<String>,
    /// The lighting is in software control: PeriHub switched it there and has not given it back.
    software: bool,
    /// What PeriHub last sent to each zone since the switch (the switch turns every light off).
    zones: [Rgb; ZONES],
    sent: Vec<String>,
}

impl CorsairLegacyMouse {
    pub fn new(params: Params) -> Self {
        Self {
            params,
            ident: None,
            profile: None,
            ident_feature_error: None,
            software: false,
            zones: [Rgb::BLACK; ZONES],
            sent: Vec::new(),
        }
    }

    fn note(&mut self, what: &str) {
        if self.sent.len() >= 32 {
            self.sent.remove(0);
        }
        self.sent.push(what.to_string());
    }

    /// Sends one packet and keeps it in the list of what was sent.
    fn send(&mut self, io: &mut Io, what: &str, bytes: &[u8]) -> Result<()> {
        let result = io.send(&packet(bytes), false);
        match &result {
            Ok(()) => self.note(&format!("{what}: sent")),
            Err(e) => self.note(&format!("{what}: {e}")),
        }
        result
    }

    /// Software lighting: the switch turns the lights off.
    fn enter_software(&mut self, io: &mut Io) -> Result<()> {
        if self.software {
            return Ok(());
        }
        self.send(io, "lighting to software", &[SET, LIGHTING, SOFTWARE, 0x00, MOUSE_LIGHTING])?;
        self.software = true;
        self.zones = [Rgb::BLACK; ZONES];
        Ok(())
    }

    fn show(&mut self, io: &mut Io) -> Result<()> {
        let colours: Vec<String> = self.zones.iter().map(|z| z.to_hex()).collect();
        let what = format!("zones {}", colours.join(" "));
        let bytes = zones_packet(&self.zones);
        self.send(io, &what, &bytes)
    }

    /// Gives the mouse its own lighting back.
    fn leave_software(&mut self, io: &mut Io) -> Result<()> {
        self.send(io, "lighting to hardware", &[SET, LIGHTING, HARDWARE])?;
        self.software = false;
        self.zones = [Rgb::BLACK; ZONES];
        Ok(())
    }

    /// The identification, and (unless `ident_only`) the DPI of the mouse's own profile.
    fn read_all(&mut self, io: &mut Io) -> Result<Reading> {
        self.ident_feature_error = None;
        let ident_only = self.params.ident_only;
        let ask_ident = |io: &mut Io, feature_error: &mut Option<String>| {
            if ident_only { ask_ident_feature_first(io, &[GET, IDENT], feature_error) } else { ask(io, &[GET, IDENT]) }
        };
        // A mouse that answered before is asked again if one answer is missing; one that never did is not.
        let answer = match ask_ident(io, &mut self.ident_feature_error) {
            Err(Error::Timeout) if self.ident.is_some() => ask_ident(io, &mut self.ident_feature_error)?,
            answer => answer?,
        };
        let ident = Ident::parse(&answer);
        let mut details = ident.details();
        if let Some(problem) = problem(&ident, self.params) {
            return Ok(refused(problem, details));
        }
        let firmware = Some(Ident::version(ident.firmware));
        if self.params.ident_only {
            let settings = Settings {
                polling_hz: matches!(ident.poll_ms, 1 | 2 | 4 | 8).then(|| 1000 / u16::from(ident.poll_ms)),
                ..Default::default()
            };
            self.ident = Some(ident);
            return Ok(Reading { firmware, settings, details, ..Default::default() });
        }
        let profile = match read_profile(io) {
            Ok(Ok(profile)) => profile,
            Ok(Err(problem)) => {
                self.ident = Some(ident);
                return Ok(Reading { firmware, details, problem: Some(problem), ..Default::default() });
            }
            Err(Error::Timeout) if self.ident.is_none() => {
                self.ident = Some(ident);
                return Ok(Reading {
                    firmware,
                    details,
                    problem: Some("the mouse did not answer the requests for its DPI settings".into()),
                    ..Default::default()
                });
            }
            Err(e) => return Err(e),
        };
        let settings = Settings {
            dpi_levels: profile.levels(),
            polling_hz: matches!(ident.poll_ms, 1 | 2 | 4 | 8).then(|| 1000 / u16::from(ident.poll_ms)),
            ..Default::default()
        };
        // The levels are the X axis; with two different axes (or on a read-only model) the DPI is shown and not changed.
        let limits = Limits {
            dpi: (!self.params.read_only && !profile.separate_axes()).then_some(DpiLimits {
                min: DPI_MIN,
                max: DPI_MAX,
                step: DPI_STEP,
            }),
            ..Default::default()
        };
        details.extend(profile.details());
        let active_dpi = (1..=STAGES as u8).contains(&profile.in_use).then_some(profile.in_use);
        self.ident = Some(ident);
        self.profile = Some(profile);
        Ok(Reading { firmware, active_dpi, settings, limits, details, ..Default::default() })
    }
}

impl Driver for CorsairLegacyMouse {
    fn commands(&self) -> Vec<Command> {
        if self.params.ident_only {
            IDENT_ONLY_COMMANDS.to_vec()
        } else if self.params.read_only {
            READ_ONLY_COMMANDS.to_vec()
        } else {
            COMMANDS.to_vec()
        }
    }

    fn source(&self) -> &'static str {
        if self.params.ident_only {
            "a USB recording of iCUE (#601), ckb-next and OpenRGB (facts only)"
        } else if self.params.read_only {
            "ckb-next and OpenRGB (facts only)"
        } else {
            "a USB recording of iCUE, ckb-next and OpenRGB"
        }
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    /// The SCIMITAR RGB keeps the DPI it is given in its own profile; read-only models change nothing.
    fn changes_stay(&self) -> bool {
        !self.params.read_only
    }

    fn sent(&self) -> Vec<String> {
        self.sent.clone()
    }

    fn blind_settings(&self) -> Vec<BlindSetting> {
        if self.params.read_only {
            return Vec::new();
        }
        let color = |id, label| BlindSetting::new(id, label, BlindKind::Color);
        let mut settings = vec![color(ALL_ID, "Whole mouse, one colour")];
        settings.extend(ZONE_IDS.iter().zip(ZONE_LABELS).map(|(&id, label)| color(id, label)));
        settings.push(BlindSetting::new(
            CONTROL_ID,
            "Who controls the lighting",
            BlindKind::Choice { values: vec![PERIHUB.into(), MOUSE_ITSELF.into()] },
        ));
        settings
    }

    fn send_blind(&mut self, io: &mut Io, id: &str, value: &BlindValue) -> Result<()> {
        if self.params.read_only {
            return Err(Error::Invalid("this mouse is read-only".into()));
        }
        log::info!("Corsair {}: {id} ← {value:?}", self.params.model_name);
        match (id, value) {
            (ALL_ID, BlindValue::Color(color)) => {
                self.enter_software(io)?;
                self.zones = [*color; ZONES];
                self.show(io)
            }
            (zone, BlindValue::Color(color)) if ZONE_IDS.contains(&zone) => {
                let index = ZONE_IDS.iter().position(|&z| z == zone).expect("found above");
                self.enter_software(io)?;
                self.zones[index] = *color;
                self.show(io)
            }
            (CONTROL_ID, BlindValue::Choice(name)) if name == PERIHUB => {
                self.enter_software(io)?;
                self.show(io)
            }
            (CONTROL_ID, BlindValue::Choice(name)) if name == MOUSE_ITSELF => self.leave_software(io),
            (id, _) => Err(Error::Invalid(format!("{id} is not a setting of this mouse, or not of this kind"))),
        }
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        // For the test report, at every pass.
        let _ = io.report_descriptor();
        if self.params.read_only {
            io.forbid_changes();
        }
        match self.read_all(io) {
            Ok(reading) => Ok(reading),
            // One that answered before and stops is gone: the manager opens it again when it is back.
            Err(Error::Timeout) if self.ident.is_some() => Err(Error::Timeout),
            // One that never answered: the page and its test report show it, and it is read again every few seconds.
            Err(Error::Timeout) => {
                io.forbid_changes();
                let status = if self.params.ident_only {
                    "no answer to the identification, as a feature report or on the control interface: if the mouse is plugged in, please send a test report"
                } else if io.has_second() {
                    "no answer to the identification, on the control interface or on the first one: if the mouse is plugged in, please send a test report"
                } else {
                    "no answer to the identification: this mouse answers on its first interface (0), which PeriHub could not open (on Linux, 70-perihub.rules opens it). If the mouse is plugged in, please send a test report"
                };
                let mut details = vec![("Status".into(), status.into())];
                if let Some(why) = self.ident_feature_error.take() {
                    details.push(("Feature report error".into(), why));
                }
                Ok(Reading { details, ..Default::default() })
            }
            Err(e) => Err(e),
        }
    }

    /// Only the DPI of stages 1 to 5 differs, and each goes out as the mouse's own profile holds it, with the colour
    /// of its DPI light read a moment ago.
    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        if self.params.read_only {
            return Err(Error::Invalid("this mouse is read-only".into()));
        }
        if to.polling_hz != from.polling_hz || to.options != from.options || to.leds != from.leds {
            return Err(Error::Invalid("only the DPI of this mouse can be changed".into()));
        }
        let profile = self.profile.clone().ok_or_else(|| Error::Invalid("DPI".into()))?;
        if to.dpi_levels.len() != STAGES || from.dpi_levels.len() != STAGES || profile.separate_axes() {
            return Err(Error::Invalid("DPI".into()));
        }
        let mut writes = Vec::new();
        for (i, (&was, &dpi)) in from.dpi_levels.iter().zip(&to.dpi_levels).enumerate() {
            if dpi == was {
                continue;
            }
            if !(DPI_MIN..=DPI_MAX).contains(&dpi) || !(dpi - DPI_MIN).is_multiple_of(DPI_STEP) {
                return Err(Error::Invalid(format!("{dpi} DPI")));
            }
            let stage = Stage { x: dpi, y: dpi, ..profile.stages[i + 1] };
            writes.push((i + 1, stage));
        }
        for (n, stage) in writes {
            let bytes = stage_packet(n, &stage);
            self.send(io, &format!("DPI stage {n}: {} DPI", stage.x), &bytes[..12])?;
        }
        Ok(())
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("this mouse stores the DPI by itself, and PeriHub stores nothing else in it".into()))
    }
}

#[cfg(test)]
mod tests;
