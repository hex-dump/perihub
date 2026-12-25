//! Corsair keyboards of the older protocol, which the Bragi models in [`crate::corsair`] replaced: the K55 RGB and the
//! K70 RGB MK.2. The protocol is in `docs/protocols/corsair-legacy.md`, written from facts in ckb-next's protocol notes
//! and daemon and in OpenRGB (GPL: no code was copied). Reading the K70 RGB MK.2 was verified in issue #503; lighting on
//! both keyboards has not been tried with PeriHub yet.
//!
//! The keyboards have one control interface (1, usage page `ffc2`) with 64-byte reports without a report id, and
//! nothing typed arrives there. PeriHub reads the identification (`0e 01`: firmware, bootloader, polling interval, kind,
//! and on the K70 RGB MK.2 the physical layout) and keeps the page read-only, with the reason, if it does not describe
//! the keyboard of that USB id.
//!
//! Neither keyboard reports its software lighting back, so settings are sent one at a time, as blind settings, for the
//! session only (never saved to the keyboard's memory). The first colour takes the keyboard over: its special functions
//! and its lighting go to PeriHub (which turns its lights off). On its own that switch can stop the keys from typing, so
//! the key input table (`07 40`, all 152 entries with `c0`) goes with it, keeping normal typing keys, media keys and the
//! volume wheel active. The K55 RGB sets its three zones in one `07 25` packet; the K70 RGB MK.2 sets all 144 LEDs
//! (including every key and both Corsair logo LEDs) at 8 bits per channel via three `7f` stream packets and a `07 28`
//! commit packet per colour channel. The choice "The keyboard itself" gives the keyboard back its own lighting and keys,
//! and so does [`super::task::PeripheralTask`] on a failed packet, without the user's confirmation, when iCUE starts,
//! and before PeriHub lets go of the keyboard.
//!
//! What is left out, and why, is in the protocol page: per-key lighting on the K70 RGB MK.2 (until whole-keyboard
//! lighting is confirmed), the sidelight packet (`07 05 08`), the Windows-lock light (`07 05 09`), the polling rate
//! (`07 0a`), hardware profiles (`07 14`, `07 17`), the G keys and macros (events arrive on the typing interface), and
//! every other legacy Corsair keyboard.

use std::time::Duration;

use super::task::Driver;
use super::{BlindKind, BlindSetting, BlindValue, Command, Effect, Io, Kind, Model, Protocol, Reading, Settings, hex};
use crate::color::Rgb;
use crate::error::{Error, Result};
use crate::kblayout;

pub const VENDOR: u16 = crate::corsair::CORSAIR;
/// The keyboards' control interface: the same number as the Bragi devices' (see [`crate::corsair::CONTROL_INTERFACE`]).
const INTERFACE: i32 = crate::corsair::CONTROL_INTERFACE;
const USAGE_PAGE: u16 = 0xFFC2;
pub const K55_RGB: u16 = 0x1B3D;
pub const K70_RGB_MK2: u16 = 0x1B49;

/// How a legacy Corsair keyboard takes software lighting, if at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lighting {
    /// Only the identification is sent: no change is possible, whatever the connection allows.
    ReadOnly,
    /// Three lighting zones in one `07 25` packet (K55 RGB).
    Zones,
    /// 144 LEDs at 8 bits per channel via `7f` stream packets and `07 28` channel commits (K70 RGB MK.2).
    FullRange,
}

/// What the driver needs to know about each keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub product_id: u16,
    pub name: &'static str,
    pub lighting: Lighting,
    /// The identification holds the physical layout (ckb-next: the K55 RGB cannot report it).
    pub layout: bool,
}

impl Params {
    pub const fn read_only(self) -> bool {
        matches!(self.lighting, Lighting::ReadOnly)
    }
}

/// Every report is 64 bytes, sent as output report 0.
pub(super) const PACKET: usize = 64;
/// How long the keyboard has to answer a read on the interrupt endpoint, before the feature report is tried.
const TIMEOUT: Duration = Duration::from_millis(1000);
/// How long to wait before reading the feature report that follows a request sent as one.
const FEATURE_WAIT: Duration = Duration::from_millis(30);
/// ckb-next waits this long after switching the special functions.
pub(super) const SETTLE: Duration = Duration::from_millis(30);

/// Commands (the first byte of a packet).
pub(super) const SET: u8 = 0x07;
pub(super) const GET: u8 = 0x0E;
const STREAM: u8 = 0x7F;
/// Fields (the second byte).
pub(super) const IDENT: u8 = 0x01;
const SPECIAL: u8 = 0x04;
pub(super) const LIGHTING: u8 = 0x05;
const ZONES: u8 = 0x25;
/// Commit one 8-bit colour channel sent via `7f` stream packets (K70 RGB MK.2).
const SUBMIT_24BIT: u8 = 0x28;
/// The key input table: which kind of event each key sends.
const KEY_INPUT: u8 = 0x40;
/// Values of the special-function and lighting fields.
pub(super) const HARDWARE: u8 = 0x01;
pub(super) const SOFTWARE: u8 = 0x02;
/// The last argument of the software lighting packet: 3 on keyboards (ckb-next, OpenRGB).
const KEYBOARD: u8 = 0x03;

/// Per-channel `7f` stream layout for the K70 RGB MK.2: 144 LEDs (0x00..=0x8f) in 60 + 60 + 24 bytes.
const STREAM_MAX: usize = 60;
const FULL_RANGE_LEDS: usize = 144;
const STREAM_LAST: usize = FULL_RANGE_LEDS - 2 * STREAM_MAX;
const FULL_RANGE_PACKETS: u8 = 3;
/// Channel numbers and finish markers of `07 28 <channel> 03 <finish>`: 01 more channels follow, 02 final channel.
const CHANNEL_MORE: u8 = 0x01;
const CHANNEL_DONE: u8 = 0x02;
const CHANNELS: [(u8, u8); 3] = [(0x01, CHANNEL_MORE), (0x02, CHANNEL_MORE), (0x03, CHANNEL_DONE)];

/// The key input table holds this many keys, by ckb-next's numbering (not the LED ids), at most this many in a packet.
const KEYS: u8 = 152;
const KEYS_IN_PACKET: usize = 30;
/// A key sends its normal HID event and Corsair's own: what ckb-next and OpenRGB ask of every key. A key missing from
/// the table stops typing in software mode, so all of them are in it.
const BOTH_EVENTS: u8 = 0xC0;
/// Between two packets of a sequence: OpenRGB found that a K70 RGB can lock up when they come without a pause.
const PACE: Duration = Duration::from_millis(5);

/// What the identification says the device is: 0xC0 is a keyboard, 0xC1 a mouse, 0xC2 a mousepad.
const KIND_KEYBOARD: u8 = 0xC0;
/// Where the identification holds what (the bytes of the packet, report number not counted).
pub(super) const AT_FIRMWARE: usize = 8;
pub(super) const AT_BOOTLOADER: usize = 10;
pub(super) const AT_VENDOR: usize = 12;
pub(super) const AT_PRODUCT: usize = 14;
pub(super) const AT_POLL: usize = 16;
pub(super) const AT_KIND: usize = 20;
/// The physical layout, on a keyboard that reports it.
const AT_LAYOUT: usize = 23;
/// Bytes of the answer shown in the test report: up to the kind and the layout byte.
const SHOWN: usize = 24;

/// The three zones, in the order of the packet, with OpenRGB's names.
pub const ZONE_IDS: [&str; 3] = ["zone-1", "zone-2", "zone-3"];
const ZONE_LABELS: [&str; 3] = ["Left zone", "Middle zone", "Right zone"];
pub const ALL_ID: &str = "colour";
pub const CONTROL_ID: &str = "control";
const PERIHUB: &str = "PeriHub, with the colours above";
const KEYBOARD_ITSELF: &str = "The keyboard itself";

const fn read(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Read, name }
}

const fn change(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Change, name }
}

/// Everything PeriHub may send to a keyboard that is only read.
pub const READ_ONLY_COMMANDS: &[Command] = &[read(&[GET, IDENT], "read identification")];

/// Everything PeriHub may send to the K55 RGB: the identification, the two switches (special functions and lighting) in both
/// directions, the key input table that keeps the keys typing, and the colours of the three zones. Every other field is
/// left out: the sidelight and Windows-lock lights (07 05 08, 07 05 09), the poll rate (07 0a), the resets (07 02), the
/// firmware update (07 0c, 07 0d) and the hardware colour (07 14).
pub const COMMANDS: &[Command] = &[
    read(&[GET, IDENT], "read identification"),
    change(&[SET, SPECIAL, SOFTWARE], "special functions to software"),
    change(&[SET, SPECIAL, HARDWARE], "special functions to hardware"),
    change(&[SET, LIGHTING, SOFTWARE, 0x00, KEYBOARD], "lighting to software"),
    change(&[SET, LIGHTING, HARDWARE], "lighting to hardware"),
    change(&[SET, KEY_INPUT, 30, 0x00], "key input table"),
    change(&[SET, KEY_INPUT, 2, 0x00], "key input table, the last keys"),
    change(&[SET, ZONES, 0x00, 0x00], "colours of the three zones"),
];

/// Everything PeriHub may send to the K70 RGB MK.2: the identification, the switches in both directions, the key input
/// table, the three 7f stream packets (60 + 60 + 24 = 144 LEDs) and the three 07 28 channel commits. Every other field
/// is left out: K55 zones (07 25), 9-bit colour (07 27), sidelight/winlock (07 05 08/09), poll rate (07 0a), resets
/// (07 02), firmware update (07 0c, 07 0d) and hardware profiles/colours (07 14, 07 17).
pub const FULL_RANGE_COMMANDS: &[Command] = &[
    read(&[GET, IDENT], "read identification"),
    change(&[SET, SPECIAL, SOFTWARE], "special functions to software"),
    change(&[SET, SPECIAL, HARDWARE], "special functions to hardware"),
    change(&[SET, LIGHTING, SOFTWARE, 0x00, KEYBOARD], "lighting to software"),
    change(&[SET, LIGHTING, HARDWARE], "lighting to hardware"),
    change(&[SET, KEY_INPUT, 30, 0x00], "key input table"),
    change(&[SET, KEY_INPUT, 2, 0x00], "key input table, the last keys"),
    change(&[STREAM, 0x01, STREAM_MAX as u8, 0x00], "colour stream, packet 1"),
    change(&[STREAM, 0x02, STREAM_MAX as u8, 0x00], "colour stream, packet 2"),
    change(&[STREAM, 0x03, STREAM_LAST as u8, 0x00], "colour stream, packet 3"),
    change(&[SET, SUBMIT_24BIT, 0x01, FULL_RANGE_PACKETS, CHANNEL_MORE], "submit red channel"),
    change(&[SET, SUBMIT_24BIT, 0x02, FULL_RANGE_PACKETS, CHANNEL_MORE], "submit green channel"),
    change(&[SET, SUBMIT_24BIT, 0x03, FULL_RANGE_PACKETS, CHANNEL_DONE], "submit blue channel"),
];

const K55: Params = Params { product_id: K55_RGB, name: "K55 RGB", lighting: Lighting::Zones, layout: false };
const K70_MK2: Params =
    Params { product_id: K70_RGB_MK2, name: "K70 RGB MK.2", lighting: Lighting::FullRange, layout: true };

const fn model(product_ids: &'static [u16], params: Params) -> Model {
    Model {
        vendor_id: VENDOR,
        product_ids,
        brand: "Corsair",
        name: params.name,
        kind: Kind::Keyboard,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::CorsairLegacy(params),
    }
}

pub const MODELS: &[Model] = &[model(&[K55_RGB], K55), model(&[K70_RGB_MK2], K70_MK2)];

pub(super) fn packet(bytes: &[u8]) -> [u8; PACKET] {
    let mut p = [0u8; PACKET];
    p[..bytes.len()].copy_from_slice(bytes);
    p
}

/// `07 25 00 00`, then red, green and blue of the left, middle and right zone.
fn zones_packet(zones: &[Rgb; 3]) -> [u8; PACKET] {
    let mut p = packet(&[SET, ZONES]);
    for (i, zone) in zones.iter().enumerate() {
        p[4 + 3 * i..7 + 3 * i].copy_from_slice(&zone.to_bytes());
    }
    p
}

/// Twelve packets for one 24-bit colour across all 144 LEDs (three `7f` stream packets plus one `07 28` commit per
/// colour channel, red then green then blue).
fn full_range_packets(color: Rgb) -> Vec<[u8; PACKET]> {
    let values = color.to_bytes();
    let lengths = [STREAM_MAX, STREAM_MAX, STREAM_LAST];
    let mut packets = Vec::with_capacity(12);
    for (&(channel, finish), value) in CHANNELS.iter().zip(values) {
        for (i, &len) in lengths.iter().enumerate() {
            let mut p = packet(&[STREAM, (i + 1) as u8, len as u8, 0x00]);
            p[4..4 + len].fill(value);
            packets.push(p);
        }
        packets.push(packet(&[SET, SUBMIT_24BIT, channel, FULL_RANGE_PACKETS, finish]));
    }
    packets
}

/// The key input table: `07 40 N 00`, then a key id and its action, N times, for every key.
fn key_table() -> Vec<[u8; PACKET]> {
    let keys: Vec<u8> = (0..KEYS).collect();
    keys.chunks(KEYS_IN_PACKET)
        .map(|keys| {
            let mut p = packet(&[SET, KEY_INPUT, keys.len() as u8, 0x00]);
            for (i, &key) in keys.iter().enumerate() {
                p[4 + 2 * i..6 + 2 * i].copy_from_slice(&[key, BOTH_EVENTS]);
            }
            p
        })
        .collect()
}

/// What the identification says, as the sources lay it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ident {
    pub(super) firmware: u16,
    pub(super) bootloader: u16,
    pub(super) vendor: u16,
    /// Little endian (ckb-next); OpenRGB reads the two bytes the other way round for keyboards, so both are kept.
    pub(super) product: u16,
    pub(super) product_swapped: u16,
    pub(super) poll_ms: u8,
    pub(super) kind: u8,
    layout: u8,
    /// The first bytes of the answer, for the test report.
    pub(super) head: Vec<u8>,
}

impl Ident {
    pub(super) fn parse(a: &[u8; PACKET]) -> Self {
        let word = |at: usize| u16::from_le_bytes([a[at], a[at + 1]]);
        Self {
            firmware: word(AT_FIRMWARE),
            bootloader: word(AT_BOOTLOADER),
            vendor: word(AT_VENDOR),
            product: word(AT_PRODUCT),
            product_swapped: u16::from_be_bytes([a[AT_PRODUCT], a[AT_PRODUCT + 1]]),
            poll_ms: a[AT_POLL],
            kind: a[AT_KIND],
            layout: a[AT_LAYOUT],
            head: a[..SHOWN].to_vec(),
        }
    }

    /// What is wrong with the answer, if that makes it unsafe to send the lighting commands.
    fn problem(&self, params: Params) -> Option<String> {
        if self.vendor != VENDOR {
            return Some(format!(
                "the identification names the vendor {:04x}, not Corsair ({VENDOR:04x})",
                self.vendor
            ));
        }
        if self.product != params.product_id && self.product_swapped != params.product_id {
            return Some(format!(
                "the identification names the product {:04x}, not the {} ({:04x})",
                self.product, params.name, params.product_id
            ));
        }
        if self.kind != KIND_KEYBOARD {
            return Some(format!(
                "the identification says the device is of kind {:02x}, not a keyboard ({KIND_KEYBOARD:02x})",
                self.kind
            ));
        }
        None
    }

    /// "30.08" for 0x3008: Corsair names a firmware by the hexadecimal digits of its two bytes (its K55 RGB
    /// update file is K55_App_v3008, and the keyboard's own release number reads 0x3009).
    pub(super) fn version(word: u16) -> String {
        format!("{:x}.{:02x}", word >> 8, word & 0xFF)
    }

    pub(super) fn details(&self) -> Vec<(String, String)> {
        let poll = match self.poll_ms {
            0 => "not reported".to_string(),
            ms => format!("{ms} ms ({} Hz)", 1000 / u32::from(ms)),
        };
        vec![
            ("Bootloader".into(), Self::version(self.bootloader)),
            ("Polling interval".into(), poll),
            ("Identification".into(), hex(&self.head)),
        ]
    }
}

/// The identification: asked on the interrupt endpoint, and, if nothing comes, as a feature report (OpenRGB does the
/// same). Only an answer that echoes the request counts. A keyboard that refuses the feature report, or has none, gave
/// no answer either.
fn identify(io: &mut Io) -> Result<Ident> {
    let request = packet(&[GET, IDENT]);
    let mut answer = [0u8; PACKET];
    let echoes = |a: &[u8]| a.len() >= 2 && a[0] == GET && a[1] == IDENT;
    match io.output_exchange(&request, &mut answer, TIMEOUT, echoes) {
        Ok(()) => {}
        Err(Error::Timeout) => match io.feature_query(&request, FEATURE_WAIT, |a| echoes(a)) {
            Ok(a) => answer = a,
            Err(Error::Hid(why)) => {
                io.note_line(format!("identification as a feature report: {why}"));
                return Err(Error::Timeout);
            }
            Err(e) => return Err(e),
        },
        Err(e) => return Err(e),
    }
    Ok(Ident::parse(&answer))
}

pub(super) fn refused(problem: String, details: Vec<(String, String)>) -> Reading {
    Reading { details, problem: Some(problem), ..Default::default() }
}

pub struct CorsairLegacy {
    params: Params,
    ident: Option<Ident>,
    /// PeriHub has taken the special functions and the lighting over and not given them back: from the first packet of
    /// the switch on, whatever happened to the next ones.
    software: bool,
    /// What PeriHub last sent to each zone on a zoned keyboard (the switch turns every light off).
    zones: [Rgb; 3],
    /// What PeriHub last sent to a full-range keyboard (whole keyboard, one colour).
    color: Rgb,
    sent: Vec<String>,
}

impl CorsairLegacy {
    pub fn new(params: Params) -> Self {
        Self { params, ident: None, software: false, zones: [Rgb::BLACK; 3], color: Rgb::BLACK, sent: Vec::new() }
    }

    fn note(&mut self, what: &str) {
        if self.sent.len() >= 32 {
            self.sent.remove(0);
        }
        self.sent.push(what.to_string());
    }

    /// Sends one packet and keeps it in the list of what was sent.
    fn send(&mut self, io: &mut Io, what: &str, bytes: &[u8]) -> Result<()> {
        self.send_all(io, what, &[packet(bytes)])
    }

    /// Sends the packets of one step, up to the first that fails, and keeps the step in the list of what was sent.
    fn send_all(&mut self, io: &mut Io, what: &str, packets: &[[u8; PACKET]]) -> Result<()> {
        let result = packets.iter().try_for_each(|p| {
            let sent = io.send(p, false);
            std::thread::sleep(PACE);
            sent
        });
        match &result {
            Ok(()) => self.note(&format!("{what}: sent")),
            Err(e) => self.note(&format!("{what}: {e}")),
        }
        result
    }

    /// Software lighting, in ckb-next's order: the special functions, at once the key input table, without which the keys
    /// may stop typing (see the protocol page), then the lighting, which turns the lights off.
    fn enter_software(&mut self, io: &mut Io) -> Result<()> {
        if self.software {
            return Ok(());
        }
        self.software = true;
        self.send(io, "special functions to software", &[SET, SPECIAL, SOFTWARE])?;
        std::thread::sleep(SETTLE);
        self.send_all(io, &format!("key input table, {KEYS} keys"), &key_table())?;
        self.send(io, "lighting to software", &[SET, LIGHTING, SOFTWARE, 0x00, KEYBOARD])?;
        std::thread::sleep(SETTLE);
        self.zones = [Rgb::BLACK; 3];
        self.color = Rgb::BLACK;
        Ok(())
    }

    fn show(&mut self, io: &mut Io) -> Result<()> {
        match self.params.lighting {
            Lighting::ReadOnly => Err(Error::Invalid("this keyboard is only read for now".into())),
            Lighting::Zones => {
                let colours: Vec<String> = self.zones.iter().map(|z| z.to_hex()).collect();
                let what = format!("zones {}", colours.join(" "));
                let bytes = zones_packet(&self.zones);
                self.send(io, &what, &bytes)
            }
            Lighting::FullRange => {
                let what = format!("colour {}", self.color.to_hex());
                self.send_all(io, &what, &full_range_packets(self.color))
            }
        }
    }

    /// Gives the keyboard its own lighting and keys back. Every packet is tried whatever happened to the one before; the
    /// keyboard is back once one of the two that give the keys back went out (ckb-next sends it twice).
    fn leave_software(&mut self, io: &mut Io) -> Result<()> {
        let lighting = self.send(io, "lighting to hardware", &[SET, LIGHTING, HARDWARE]);
        std::thread::sleep(SETTLE);
        let first = self.send(io, "special functions to hardware", &[SET, SPECIAL, HARDWARE]);
        std::thread::sleep(SETTLE);
        let second = self.send(io, "special functions to hardware, again", &[SET, SPECIAL, HARDWARE]);
        first.or(second)?;
        self.software = false;
        self.zones = [Rgb::BLACK; 3];
        self.color = Rgb::BLACK;
        lighting
    }

    /// The page, from the identification.
    fn reading(&self, ident: &Ident) -> Reading {
        let mut settings = Settings::default();
        if (self.params.read_only() || self.params.layout) && matches!(ident.poll_ms, 1 | 2 | 4 | 8) {
            settings.polling_hz = Some(1000 / u16::from(ident.poll_ms));
        }
        Reading {
            firmware: Some(Ident::version(ident.firmware)),
            details: ident.details(),
            layout: self.params.layout.then(|| kblayout::corsair_legacy(ident.layout)),
            settings,
            ..Default::default()
        }
    }
}

impl Driver for CorsairLegacy {
    fn commands(&self) -> Vec<Command> {
        match self.params.lighting {
            Lighting::ReadOnly => READ_ONLY_COMMANDS,
            Lighting::Zones => COMMANDS,
            Lighting::FullRange => FULL_RANGE_COMMANDS,
        }
        .to_vec()
    }

    fn source(&self) -> &'static str {
        "ckb-next and OpenRGB"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    /// No source reads software lighting back: see the module's documentation. A keyboard that is only read has a page
    /// with what was read, and no settings to send.
    fn readable(&self) -> bool {
        self.params.read_only()
    }

    fn sent(&self) -> Vec<String> {
        self.sent.clone()
    }

    fn takes_over(&self) -> bool {
        !self.params.read_only()
    }

    fn holds(&self) -> bool {
        self.software
    }

    fn release(&mut self, io: &mut Io) -> Result<()> {
        self.leave_software(io)
    }

    fn blind_settings(&self) -> Vec<BlindSetting> {
        let color = |id, label| BlindSetting::new(id, label, BlindKind::Color);
        let control = || {
            BlindSetting::new(
                CONTROL_ID,
                "Who controls the lighting",
                BlindKind::Choice { values: vec![PERIHUB.into(), KEYBOARD_ITSELF.into()] },
            )
        };
        match self.params.lighting {
            Lighting::ReadOnly => Vec::new(),
            Lighting::Zones => {
                let mut settings = vec![color(ALL_ID, "Whole keyboard, one colour")];
                settings.extend(ZONE_IDS.iter().zip(ZONE_LABELS).map(|(&id, label)| color(id, label)));
                settings.push(control());
                settings
            }
            Lighting::FullRange => vec![color(ALL_ID, "Whole keyboard, one colour"), control()],
        }
    }

    fn send_blind(&mut self, io: &mut Io, id: &str, value: &BlindValue) -> Result<()> {
        if self.params.read_only() {
            return Err(Error::Invalid("this keyboard is only read for now".into()));
        }
        if self.ident.is_none() {
            return Err(Error::Invalid("the keyboard has not identified itself yet".into()));
        }
        log::info!("Corsair {}: {id} ← {value:?}", self.params.name);
        match (self.params.lighting, id, value) {
            (Lighting::Zones, ALL_ID, BlindValue::Color(color)) => {
                self.enter_software(io)?;
                self.zones = [*color; 3];
                self.show(io)
            }
            (Lighting::Zones, zone, BlindValue::Color(color)) if ZONE_IDS.contains(&zone) => {
                let index = ZONE_IDS.iter().position(|&z| z == zone).expect("found above");
                self.enter_software(io)?;
                self.zones[index] = *color;
                self.show(io)
            }
            (Lighting::FullRange, ALL_ID, BlindValue::Color(color)) => {
                self.enter_software(io)?;
                self.color = *color;
                self.show(io)
            }
            (_, CONTROL_ID, BlindValue::Choice(name)) if name == PERIHUB => {
                self.enter_software(io)?;
                self.show(io)
            }
            (_, CONTROL_ID, BlindValue::Choice(name)) if name == KEYBOARD_ITSELF => self.leave_software(io),
            (_, id, _) => Err(Error::Invalid(format!("{id} is not a setting of this keyboard, or not of this kind"))),
        }
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        // Nothing says how the keyboard answers while PeriHub drives it, and nothing it says changes meanwhile: it is not
        // asked again until it is given back.
        if self.software
            && let Some(ident) = &self.ident
        {
            return Ok(self.reading(ident));
        }
        // For the test report, at every pass.
        let _ = io.report_descriptor();
        if self.params.read_only() {
            io.forbid_changes();
        }
        let ident = match identify(io) {
            Ok(ident) => ident,
            // One that answered before and stops is gone: the manager opens it again when it is back.
            Err(Error::Timeout) if self.ident.is_some() => return Err(Error::Timeout),
            // One that never answered: the page and its test report show it, and it is read again every few seconds.
            // Nothing is sent to it until it has said what it is.
            Err(Error::Timeout) => {
                return Ok(Reading {
                    waiting: true,
                    details: vec![(
                        "Status".into(),
                        "no answer to the identification, on the interrupt endpoint or as a feature report: if the keyboard is plugged in, please send a test report".into(),
                    )],
                    ..Default::default()
                });
            }
            Err(e) => return Err(e),
        };
        if let Some(problem) = ident.problem(self.params) {
            return Ok(refused(problem, ident.details()));
        }
        let reading = self.reading(&ident);
        self.ident = Some(ident);
        Ok(reading)
    }

    fn apply(&mut self, _io: &mut Io, _from: &Settings, _to: &Settings) -> Result<()> {
        Err(Error::Invalid("this keyboard cannot be read back: its lighting is sent one setting at a time".into()))
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("PeriHub does not store anything in the memory of this keyboard".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeHid;
    use super::super::task::{PeripheralTask, start_for_test};
    use super::super::{Hid, find, opened_on_linux};
    use super::*;
    use crate::worker::DeviceTask;

    /// A K55 RGB as the sources describe it: firmware 30.08, bootloader 4, Corsair, 1 ms, a keyboard, ANSI.
    fn identification(product: [u8; 2], kind: u8) -> Vec<u8> {
        let mut a = vec![0u8; PACKET];
        a[..2].copy_from_slice(&[GET, IDENT]);
        a[4..8].copy_from_slice(&[1, 1, 0, 1]);
        a[AT_FIRMWARE..AT_FIRMWARE + 2].copy_from_slice(&[0x08, 0x30]);
        a[AT_BOOTLOADER..AT_BOOTLOADER + 2].copy_from_slice(&[0x04, 0x00]);
        a[AT_VENDOR..AT_VENDOR + 2].copy_from_slice(&[0x1C, 0x1B]);
        a[AT_PRODUCT..AT_PRODUCT + 2].copy_from_slice(&product);
        a[AT_POLL] = 1;
        a[17..20].copy_from_slice(&[1, 1, 1]);
        a[AT_KIND..AT_KIND + 4].copy_from_slice(&[kind, 0xFF, 0x40, 0x00]);
        a
    }

    /// Answers the identification on the interrupt endpoint and nothing else, like the 07 commands.
    fn keyboard(product: [u8; 2], kind: u8) -> FakeHid {
        FakeHid::new(move |req| if req[..2] == [GET, IDENT] { vec![identification(product, kind)] } else { Vec::new() })
    }

    fn start_with(hid: &FakeHid, name: &str, changes: bool) -> PeripheralTask {
        let model = find(VENDOR, K55_RGB).unwrap();
        let backups = std::env::temp_dir().join(format!("perihub-test-corsair-legacy-{name}-{}", std::process::id()));
        start_for_test(Box::new(hid.clone()), model, K55_RGB, changes, backups).unwrap()
    }

    fn start(hid: &FakeHid, name: &str) -> PeripheralTask {
        start_with(hid, name, true)
    }

    fn color(hex: &str) -> BlindValue {
        BlindValue::Color(Rgb::from_hex(hex).unwrap())
    }

    /// Everything sent that is not the identification.
    fn changes(hid: &FakeHid) -> Vec<Vec<u8>> {
        hid.sent().into_iter().filter(|r| r[0] == SET || r[0] == STREAM).collect()
    }

    #[test]
    fn the_keyboard_is_read_and_its_lighting_is_sent_one_setting_at_a_time() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let task = start(&hid, "read");
        let info = &task.info;
        assert_eq!((info.brand.as_str(), info.model.as_str()), ("Corsair", "K55 RGB"));
        assert_eq!(info.problem, None);
        assert_eq!(info.firmware.as_deref(), Some("30.08"));
        assert!(info.editable && !info.readable && !info.can_save);
        let d = &info.details;
        assert!(d.contains(&("Bootloader".into(), "0.04".into())), "{d:?}");
        assert!(d.contains(&("Polling interval".into(), "1 ms (1000 Hz)".into())), "{d:?}");
        let ids: Vec<_> = info.blind.iter().map(|b| b.id).collect();
        assert_eq!(ids, ["colour", "zone-1", "zone-2", "zone-3", "control"]);
        // Reading only reads: one request, the identification.
        assert!(hid.sent().iter().all(|r| r[..2] == [GET, IDENT]), "{:02x?}", hid.sent());
        assert!(changes(&hid).is_empty());
    }

    #[test]
    fn the_product_id_is_accepted_in_either_byte_order() {
        // ckb-next reads it little endian, OpenRGB big endian for keyboards: the test report will tell which.
        for product in [[0x3D, 0x1B], [0x1B, 0x3D]] {
            let task = start(&keyboard(product, KIND_KEYBOARD), "order");
            assert_eq!(task.info.problem, None, "{product:02x?}");
        }
    }

    #[test]
    fn an_answer_that_does_not_describe_a_k55_leaves_the_page_read_only_with_the_reason() {
        for (product, kind, wanted) in
            [([0x2E, 0x1B], KIND_KEYBOARD, "not the K55 RGB"), ([0x3D, 0x1B], 0xC1, "not a keyboard")]
        {
            let hid = keyboard(product, kind);
            let mut task = start(&hid, "refused");
            let problem = task.info.problem.clone().unwrap();
            assert!(problem.contains(wanted), "{problem}");
            assert!(!task.info.editable);
            assert!(task.set_blind("colour", &color("#ff0000")).is_err());
            assert!(changes(&hid).is_empty());
        }
    }

    #[test]
    fn the_identification_is_asked_as_a_feature_report_when_the_endpoint_stays_silent() {
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|req| {
            if req[..2] == [GET, IDENT] { identification([0x3D, 0x1B], KIND_KEYBOARD) } else { Vec::new() }
        }));
        let task = start(&hid, "feature");
        assert_eq!(task.info.problem, None);
        assert_eq!(task.info.firmware.as_deref(), Some("30.08"));
    }

    #[test]
    fn a_keyboard_that_never_answers_is_read_only_and_says_so() {
        let hid = FakeHid::new(|_| Vec::new());
        let mut task = start(&hid, "silent");
        assert!(!task.info.editable);
        assert!(task.info.details.iter().any(|(label, text)| label == "Status" && text.contains("no answer")));
        assert!(task.set_blind("colour", &color("#ff0000")).is_err());
        assert!(task.give_back());
        assert!(changes(&hid).is_empty());
        // Even calling the driver directly refuses to write before identification succeeded.
        let mut driver = CorsairLegacy::new(K55);
        let mut io = Io::new(Box::new(hid.clone()), driver.commands(), true);
        assert!(driver.send_blind(&mut io, "colour", &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());
        drop(task);
        assert!(changes(&hid).is_empty());
    }

    #[test]
    fn a_late_answering_keyboard_becomes_editable_only_after_valid_identification_and_never_on_read_only_or_bad_ident()
    {
        // Writable connection: silent at first, then valid identification unlocks lighting.
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| vec![0u8; PACKET]));
        let mut task = start(&hid, "late-ok");
        assert!(!task.info.editable);
        assert!(task.set_blind("colour", &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| identification([0x3D, 0x1B], KIND_KEYBOARD)));
        let info = task.info().unwrap();
        assert!(info.editable && info.firmware.as_deref() == Some("30.08"));
        task.set_blind("colour", &color("#112233")).unwrap();
        task.give_back();

        // Read-only connection: silent at first, then valid identification stays read-only.
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| vec![0u8; PACKET]));
        let mut task = start_with(&hid, "late-ro", false);
        assert!(!task.info.editable);
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| identification([0x3D, 0x1B], KIND_KEYBOARD)));
        let info = task.info().unwrap();
        assert!(!info.editable && info.firmware.as_deref() == Some("30.08"));
        assert!(task.set_blind("colour", &color("#112233")).is_err());
        assert!(changes(&hid).is_empty());

        // Bad identification forbids changes for good, even if a later answer looks valid.
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| identification([0x2E, 0x1B], KIND_KEYBOARD)));
        let mut task = start(&hid, "late-bad");
        assert!(!task.info.editable && task.info.problem.is_some());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| identification([0x3D, 0x1B], KIND_KEYBOARD)));
        let info = task.info().unwrap();
        assert!(!info.editable && info.problem.is_some());
        assert!(task.set_blind("colour", &color("#112233")).is_err());
        assert!(changes(&hid).is_empty());
    }

    #[test]
    fn colours_go_out_in_the_order_the_sources_document() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "colours");
        task.set_blind("zone-2", &color("#102030")).unwrap();
        let sent = changes(&hid);
        // The switches first (ckb-next, OpenRGB) with the key input table between them, then the zones: only the middle
        // one lit.
        assert_eq!(sent[0][..3], [0x07, 0x04, 0x02]);
        assert!(sent[1..7].iter().all(|r| r[..2] == [0x07, 0x40]));
        assert_eq!(sent[7][..5], [0x07, 0x05, 0x02, 0x00, 0x03]);
        assert_eq!(sent[8][..13], [0x07, 0x25, 0x00, 0x00, 0, 0, 0, 0x10, 0x20, 0x30, 0, 0, 0]);
        assert_eq!(sent.len(), 9);
        // The next zone keeps the middle one and does not switch again.
        task.set_blind("zone-3", &color("#ff0000")).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent.len(), 10);
        assert_eq!(sent[9][4..13], [0, 0, 0, 0x10, 0x20, 0x30, 0xFF, 0, 0]);
        assert!(sent.iter().all(|r| r.len() == PACKET));
        // The whole keyboard is the same colour on every zone.
        task.set_blind("colour", &color("#010203")).unwrap();
        assert_eq!(changes(&hid)[10][4..13], [1, 2, 3, 1, 2, 3, 1, 2, 3]);
        let sent = &task.info.sent;
        assert!(sent.iter().any(|line| line.contains("zones #010203 #010203 #010203")), "{sent:?}");
    }

    #[test]
    fn the_keyboard_is_given_back_with_the_hardware_switches() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "back");
        task.set_blind("colour", &color("#ffffff")).unwrap();
        task.set_blind("control", &BlindValue::Choice(KEYBOARD_ITSELF.into())).unwrap();
        assert!(!task.info.taken_over && !task.info.on_trial);
        let sent = changes(&hid);
        assert_eq!(sent.len(), 12);
        assert_eq!(sent[9][..3], [0x07, 0x05, 0x01]);
        // Twice, as ckb-next does.
        assert_eq!(sent[10][..3], [0x07, 0x04, 0x01]);
        assert_eq!(sent[11][..3], [0x07, 0x04, 0x01]);
        // Choosing PeriHub again switches to software and shows the zones, all dark after the switch.
        task.set_blind("control", &BlindValue::Choice(PERIHUB.into())).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent[12][..3], [0x07, 0x04, 0x02]);
        assert_eq!(sent[20][..13], [0x07, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    /// The packets that give a keyboard its keys back.
    fn gives_back(hid: &FakeHid) -> usize {
        changes(hid).iter().filter(|r| r[..3] == [0x07, 0x04, 0x01]).count()
    }

    /// Without it, or with a key missing from it, that key stops typing (the protocol page has the evidence).
    #[test]
    fn every_key_is_asked_for_its_normal_event_right_after_the_switch() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "keys");
        task.set_blind("colour", &color("#ffffff")).unwrap();
        let sent = changes(&hid);
        let table = &sent[1..7];
        let mut keys = Vec::new();
        for packet in table {
            assert_eq!((packet[0], packet[1], packet[3], packet.len()), (0x07, 0x40, 0x00, 64));
            for pair in packet[4..4 + 2 * usize::from(packet[2])].chunks(2) {
                // 80 is the normal HID event: the key types.
                assert_eq!(pair[1] & 0x80, 0x80);
                keys.push(pair[0]);
            }
        }
        assert_eq!(table.iter().map(|p| p[2]).collect::<Vec<_>>(), [30, 30, 30, 30, 30, 2]);
        assert_eq!(keys, (0..=151).collect::<Vec<u8>>());
    }

    #[test]
    fn a_keyboard_nobody_confirms_is_given_back() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "unconfirmed");
        assert!(task.info.takes_over && !task.info.taken_over && !task.info.on_trial);
        let info = task.set_blind("colour", &color("#ffffff")).unwrap();
        assert!(info.taken_over && info.on_trial);
        assert!(task.tick().unwrap() <= Duration::from_secs(5));
        assert_eq!(gives_back(&hid), 0);
        task.expire_trial();
        task.tick().unwrap();
        assert_eq!(gives_back(&hid), 2);
        assert!(!task.info.taken_over && !task.info.on_trial);
        // The page no longer shows a colour the keyboard does not have, and it is too late to keep it.
        assert!(task.info.blind.iter().all(|b| b.last.is_none()) && task.info.blind_order.is_empty());
        assert!(!task.keep_changes());
    }

    #[test]
    fn a_keyboard_the_user_keeps_stays_until_it_is_given_back() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "kept");
        task.set_blind("colour", &color("#ffffff")).unwrap();
        assert!(task.keep_changes());
        task.expire_trial();
        task.tick().unwrap();
        // Another colour does not ask again.
        assert!(!task.set_blind("colour", &color("#ff0000")).unwrap().on_trial);
        assert_eq!(gives_back(&hid), 0);
        assert!(!task.undo_last_change().unwrap().taken_over);
        assert_eq!(gives_back(&hid), 2);
        // Nothing left to give back.
        assert!(task.give_back());
        drop(task);
        assert_eq!(gives_back(&hid), 2);
    }

    #[test]
    fn a_keyboard_is_given_back_when_perihub_lets_go_of_it() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "drop");
        task.set_blind("colour", &color("#ffffff")).unwrap();
        task.keep_changes();
        drop(task);
        assert_eq!(gives_back(&hid), 2);
        // One PeriHub never took over is sent nothing.
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        drop(start(&hid, "drop-idle"));
        assert!(changes(&hid).is_empty());
    }

    /// A keyboard whose writes fail from the `n`th packet that is not a request on, but for those that give it back.
    struct Fails(FakeHid, usize);
    impl Hid for Fails {
        fn write(&self, data: &[u8]) -> Result<usize> {
            let is_release = data[1] == SET && matches!(data[2], SPECIAL | LIGHTING) && data[3] == HARDWARE;
            if data[1] != GET && !is_release && changes(&self.0).len() >= self.1 {
                return Err(Error::Hid(hidapi::HidError::HidApiError { message: "stalled".into() }));
            }
            self.0.write(data)
        }
        fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
            self.0.read_timeout(buf, timeout_ms)
        }
        fn send_feature(&self, data: &[u8]) -> Result<()> {
            self.0.send_feature(data)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.0.get_feature(buf)
        }
    }

    #[test]
    fn a_keyboard_is_given_back_when_a_packet_fails() {
        // In the middle of the key input table, and at the colours.
        for at in [3, 8] {
            let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
            let model = find(VENDOR, K55_RGB).unwrap();
            let backups = std::env::temp_dir().join(format!("perihub-test-corsair-fails-{at}-{}", std::process::id()));
            let mut task = start_for_test(Box::new(Fails(hid.clone(), at)), model, K55_RGB, true, backups).unwrap();
            let error = task.set_blind("colour", &color("#ffffff")).unwrap_err().to_string();
            assert!(error.contains("stalled") && error.contains("given back"), "{error}");
            assert_eq!((changes(&hid).len(), gives_back(&hid)), (at + 3, 2));
            assert!(!task.info.taken_over && !task.info.on_trial);
            assert!(task.info.blind.iter().all(|b| b.last.is_none()));
        }
    }

    #[test]
    fn nothing_is_taken_over_while_icue_runs_and_a_keyboard_is_given_back_when_it_starts() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "icue");
        task.set_programs(|| vec!["iCUE"]);
        for (id, value) in [("colour", color("#ffffff")), ("control", BlindValue::Choice(KEYBOARD_ITSELF.into()))] {
            assert!(task.set_blind(id, &value).unwrap_err().to_string().contains("quit iCUE first"));
        }
        assert!(changes(&hid).is_empty());
        task.set_programs(Vec::new);
        task.set_blind("colour", &color("#ffffff")).unwrap();
        task.keep_changes();
        task.set_programs(|| vec!["iCUE"]);
        task.tick().unwrap();
        assert_eq!(gives_back(&hid), 2);
        assert!(!task.info.taken_over);
    }

    /// The identification is not asked while PeriHub drives the keyboard, and its page stays.
    #[test]
    fn a_keyboard_taken_over_is_not_asked_again() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "asked");
        task.set_blind("colour", &color("#ffffff")).unwrap();
        let asked = |hid: &FakeHid| hid.sent().iter().filter(|r| r[0] == GET).count();
        let before = asked(&hid);
        let info = task.info().unwrap();
        assert_eq!((asked(&hid), info.firmware.as_deref()), (before, Some("30.08")));
        assert!(!info.raw.is_empty() && info.taken_over);
        assert!(info.transcript.contains("07 04 02"), "the test report shows what was sent");
        task.give_back();
        task.info().unwrap();
        assert_eq!(asked(&hid), before + 1);
    }

    #[test]
    fn nothing_goes_out_on_a_connection_that_may_not_change_anything() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start_with(&hid, "read-only", false);
        assert!(task.set_blind("colour", &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());
    }

    #[test]
    fn a_wrong_setting_or_value_is_refused_before_anything_is_sent() {
        let hid = keyboard([0x3D, 0x1B], KIND_KEYBOARD);
        let mut task = start(&hid, "wrong");
        assert!(task.set_blind("zone-4", &color("#ff0000")).is_err());
        assert!(task.set_blind("colour", &BlindValue::Number(3)).is_err());
        assert!(task.set_blind("control", &BlindValue::Choice("Both".into())).is_err());
        assert!(changes(&hid).is_empty());
    }

    #[test]
    fn only_the_listed_commands_may_be_sent() {
        let io = Io::new(Box::new(keyboard([0x3D, 0x1B], KIND_KEYBOARD)), COMMANDS.to_vec(), true)
            .with_device("corsair legacy test".into());
        // The ones PeriHub leaves out: a key input table of another size, the sidelight and Windows-lock lights, the poll rate, the
        // resets, the firmware update, the hardware colour; and the switches with a value it does not use.
        for bytes in [
            [0x07, 0x40, 0x1F, 0x00],
            [0x07, 0x05, 0x08, 0x00],
            [0x07, 0x05, 0x09, 0x00],
            [0x07, 0x0A, 0x01, 0x00],
            [0x07, 0x02, 0xAA, 0x00],
            [0x07, 0x02, 0x00, 0x00],
            [0x07, 0x0C, 0x00, 0x00],
            [0x07, 0x0D, 0x00, 0x00],
            [0x07, 0x14, 0x00, 0x00],
            [0x07, 0x05, 0x02, 0x00],
            [0x07, 0x04, 0x03, 0x00],
            [0x7F, 0x01, 0x3C, 0x00],
            [0x0E, 0x02, 0x00, 0x00],
        ] {
            assert!(io.check(&packet(&bytes)).is_err(), "{bytes:02x?}");
        }
        assert_eq!(io.check(&packet(&[GET, IDENT])).unwrap(), Effect::Read);
        assert_eq!(io.check(&packet(&[SET, ZONES, 0, 0, 9])).unwrap(), Effect::Change);
    }

    #[test]
    fn the_model_is_opened_on_linux_on_its_control_interface_only() {
        let model = find(VENDOR, K55_RGB).unwrap();
        // Interface 1 carries no typing: the report descriptor of the request has only the vendor collection there.
        assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC2)));
        assert!(opened_on_linux(model));
    }

    /// A K70 RGB MK.2 as issue #503 answered: firmware 3.24, bootloader 3.03, 1000 Hz, product 49 1b, layout byte.
    fn mk2_identification(layout: u8) -> Vec<u8> {
        // Written out, not placed with the driver's own offsets: a wrong offset must fail the tests.
        let head = [
            0x0E, 0x01, 0, 0, 1, 1, 0, 1, 0x24, 0x03, 0x03, 0x03, 0x1C, 0x1B, 0x49, 0x1B, 1, 1, 0, 1, 0xC0, 0xFF, 0x40,
            layout, 1,
        ];
        let mut a = vec![0u8; PACKET];
        a[..head.len()].copy_from_slice(&head);
        a
    }

    fn mk2(layout: u8) -> FakeHid {
        FakeHid::new(move |req| if req[..2] == [GET, IDENT] { vec![mk2_identification(layout)] } else { Vec::new() })
    }

    fn start_mk2_with(hid: &FakeHid, name: &str, allow_changes: bool) -> PeripheralTask {
        let model = find(VENDOR, K70_RGB_MK2).unwrap();
        let backups = std::env::temp_dir().join(format!("perihub-test-corsair-mk2-{name}-{}", std::process::id()));
        start_for_test(Box::new(hid.clone()), model, K70_RGB_MK2, allow_changes, backups).unwrap()
    }

    fn start_mk2(hid: &FakeHid, name: &str) -> PeripheralTask {
        start_mk2_with(hid, name, true)
    }

    #[test]
    fn the_k70_mk2_reads_identification_and_offers_session_lighting() {
        let hid = mk2(1);
        let mut task = start_mk2(&hid, "read");
        let info = task.info.clone();
        assert_eq!((info.brand.as_str(), info.model.as_str()), ("Corsair", "K70 RGB MK.2"));
        assert_eq!(info.problem, None);
        assert_eq!(info.firmware.as_deref(), Some("3.24"));
        assert_eq!(info.settings.polling_hz, Some(1000));
        assert_eq!(info.layout.as_ref().unwrap().physical, Some(kblayout::Physical::Iso));
        assert!(info.limits.polling_hz.is_empty());
        assert!(!info.readable && info.editable && !info.can_save && info.takes_over && !info.taken_over);
        let ids: Vec<_> = info.blind.iter().map(|b| b.id).collect();
        assert_eq!(ids, [ALL_ID, CONTROL_ID]);
        // Reading sends nothing but the identification.
        assert!(
            !hid.sent().is_empty() && hid.sent().iter().all(|r| r[..] == packet(&[GET, IDENT])),
            "{:02x?}",
            hid.sent()
        );
        // Zone settings belong to the K55 only and are refused before anything is sent.
        assert!(task.set_blind("zone-1", &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());
        assert!(crate::game_lighting::allow::sink_for(&info, true).is_none());
    }

    #[test]
    fn the_k70_mk2_sends_24bit_channel_streams_and_always_gives_hardware_control_back() {
        let hid = mk2(0);
        let mut task = start_mk2(&hid, "lighting");
        let info = task.set_blind(ALL_ID, &color("#123456")).unwrap();
        assert!(info.taken_over && info.on_trial);
        let sent = changes(&hid);
        // 1 special-func + 6 key table + 1 lighting-sw + 3*(3 stream + 1 commit) = 20 packets.
        assert_eq!(sent.len(), 20);
        assert_eq!(sent[0][..3], [0x07, 0x04, 0x02]);
        assert!(sent[1..7].iter().all(|r| r[..2] == [0x07, 0x40]));
        assert_eq!(sent[7][..5], [0x07, 0x05, 0x02, 0x00, 0x03]);
        for (c_idx, &(ch, finish, val)) in
            [(0x01u8, 0x01u8, 0x12u8), (0x02, 0x01, 0x34), (0x03, 0x02, 0x56)].iter().enumerate()
        {
            let base = 8 + c_idx * 4;
            // Packet 1: 60 LEDs (includes logo LEDs 0x2f and 0x3b).
            assert_eq!(sent[base][..4], [0x7F, 0x01, 60, 0x00]);
            assert!(sent[base][4..64].iter().all(|&b| b == val));
            // Packet 2: 60 LEDs.
            assert_eq!(sent[base + 1][..4], [0x7F, 0x02, 60, 0x00]);
            assert!(sent[base + 1][4..64].iter().all(|&b| b == val));
            // Packet 3: 24 LEDs (120..144), zero-padded after offset 28.
            assert_eq!(sent[base + 2][..4], [0x7F, 0x03, 24, 0x00]);
            assert!(sent[base + 2][4..28].iter().all(|&b| b == val));
            assert!(sent[base + 2][28..64].iter().all(|&b| b == 0));
            // Commit packet.
            assert_eq!(sent[base + 3][..5], [0x07, 0x28, ch, 0x03, finish]);
            assert!(sent[base + 3][5..64].iter().all(|&b| b == 0));
        }
        assert!(sent.iter().all(|r| r.len() == PACKET));

        // Keeping and sending a second colour sends only the 12 colour packets (no re-entry).
        assert!(task.keep_changes());
        assert!(!task.set_blind(ALL_ID, &color("#aabbcc")).unwrap().on_trial);
        assert_eq!(changes(&hid).len(), 32);

        // Choosing "The keyboard itself" restores hardware control (07 05 01 + 07 04 01 twice) and clears the colour.
        let back = task.set_blind(CONTROL_ID, &BlindValue::Choice(KEYBOARD_ITSELF.into())).unwrap();
        assert!(!back.taken_over && !back.on_trial && back.blind_order.is_empty());
        assert!(back.blind.iter().find(|b| b.id == ALL_ID).unwrap().last.is_none());
        let sent = changes(&hid);
        assert_eq!(sent.len(), 35);
        assert_eq!(sent[32][..3], [0x07, 0x05, 0x01]);
        assert_eq!(sent[33][..3], [0x07, 0x04, 0x01]);
        assert_eq!(sent[34][..3], [0x07, 0x04, 0x01]);
    }

    #[test]
    fn the_k70_mk2_gives_hardware_control_back_on_error_timeout_icue_and_drop() {
        // Packet failure mid-stream gives the keyboard back immediately.
        for at in [3, 14] {
            let hid = mk2(0);
            let model = find(VENDOR, K70_RGB_MK2).unwrap();
            let backups = std::env::temp_dir().join(format!("perihub-test-mk2-fails-{at}-{}", std::process::id()));
            let mut task = start_for_test(Box::new(Fails(hid.clone(), at)), model, K70_RGB_MK2, true, backups).unwrap();
            let err = task.set_blind(ALL_ID, &color("#ff0000")).unwrap_err().to_string();
            assert!(err.contains("stalled") && err.contains("given back"), "{err}");
            assert_eq!(gives_back(&hid), 2);
            assert!(!task.info.taken_over && !task.info.on_trial);
        }

        // Unconfirmed trial expires and gives back.
        let hid = mk2(0);
        let mut task = start_mk2(&hid, "trial");
        task.set_blind(ALL_ID, &color("#0000ff")).unwrap();
        task.expire_trial();
        task.tick().unwrap();
        assert_eq!(gives_back(&hid), 2);
        assert!(!task.info.taken_over && !task.info.on_trial);

        // Refuses while iCUE runs, and gives back if iCUE starts later.
        let hid = mk2(0);
        let mut task = start_mk2(&hid, "icue");
        task.set_programs(|| vec!["iCUE"]);
        assert!(task.set_blind(ALL_ID, &color("#00ff00")).unwrap_err().to_string().contains("quit iCUE first"));
        assert!(changes(&hid).is_empty());
        task.set_programs(Vec::new);
        task.set_blind(ALL_ID, &color("#00ff00")).unwrap();
        task.keep_changes();
        task.set_programs(|| vec!["iCUE"]);
        task.tick().unwrap();
        assert_eq!(gives_back(&hid), 2);
        assert!(!task.info.taken_over);

        // Dropping the task restores hardware control.
        let hid = mk2(0);
        let mut task = start_mk2(&hid, "drop");
        task.set_blind(ALL_ID, &color("#ffffff")).unwrap();
        task.keep_changes();
        drop(task);
        assert_eq!(gives_back(&hid), 2);
    }

    #[test]
    fn the_k70_mk2_accepts_only_its_listed_commands_and_stays_read_only_when_disallowed() {
        let driver = CorsairLegacy::new(K70_MK2);
        let hid = mk2(0);
        let io = Io::new(Box::new(hid.clone()), driver.commands(), true);
        assert_eq!(io.check(&packet(&[GET, IDENT])).unwrap(), Effect::Read);
        assert_eq!(io.check(&packet(&[0x7F, 0x01, 60, 0x00])).unwrap(), Effect::Change);
        assert_eq!(io.check(&packet(&[0x7F, 0x03, 24, 0x00])).unwrap(), Effect::Change);
        assert_eq!(io.check(&packet(&[0x07, 0x28, 0x03, 0x03, 0x02])).unwrap(), Effect::Change);
        // Forbidden commands: K55 zones, 9-bit colour, sidelight, winlock, poll rate, hardware profiles/colours,
        // resets, firmware updates, wrong stream lengths/sequences and wrong commit flags.
        for bytes in [
            [0x07, 0x25, 0x00, 0x00, 0x00],
            [0x07, 0x27, 0x00, 0x00, 0xD8],
            [0x07, 0x05, 0x08, 0x00, 0x01],
            [0x07, 0x05, 0x09, 0x00, 0x01],
            [0x07, 0x0A, 0x00, 0x00, 0x01],
            [0x07, 0x14, 0x03, 0x01, 0x01],
            [0x07, 0x17, 0x05, 0x00, 0x00],
            [0x07, 0x02, 0xAA, 0x00, 0x00],
            [0x07, 0x02, 0x00, 0x00, 0x00],
            [0x07, 0x0C, 0xF0, 0x01, 0x00],
            [0x07, 0x0D, 0x00, 0x00, 0x00],
            [0x07, 0x40, 0x1F, 0x00, 0x00],
            [0x7F, 0x03, 48, 0x00, 0x00],
            [0x7F, 0x04, 36, 0x00, 0x00],
            [0x07, 0x28, 0x01, 0x03, 0x02],
            [0x07, 0x28, 0x04, 0x03, 0x02],
        ] {
            assert!(io.check(&packet(&bytes)).is_err(), "{bytes:02x?}");
        }

        // Read-only connection sends nothing.
        let mut ro = start_mk2_with(&hid, "ro", false);
        assert!(!ro.info.editable);
        assert!(ro.set_blind(ALL_ID, &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());

        // A read-only Params variant accepts only the identification.
        let ro_params = Params { lighting: Lighting::ReadOnly, ..K70_MK2 };
        let mut ro_driver = CorsairLegacy::new(ro_params);
        assert!(ro_driver.commands().iter().all(|c| c.effect == Effect::Read));
        assert!(ro_driver.blind_settings().is_empty() && !ro_driver.takes_over() && ro_driver.readable());
        let mut ro_io = Io::new(Box::new(mk2(0)), ro_driver.commands(), true);
        assert!(ro_driver.send_blind(&mut ro_io, ALL_ID, &color("#ff0000")).is_err());
    }

    #[test]
    fn each_keyboard_takes_only_its_own_identification() {
        for (hid, name) in [(keyboard([0x3D, 0x1B], KIND_KEYBOARD), "k55"), (keyboard([0x49, 0x1B], 0xC1), "kind")] {
            let mut task = start_mk2(&hid, name);
            let problem = task.info.problem.clone().unwrap();
            assert!(problem.contains("not the K70 RGB MK.2 (1b49)") || problem.contains("not a keyboard"), "{problem}");
            assert!(task.info.layout.is_none() && task.info.firmware.is_none() && !task.info.editable);
            assert!(task.set_blind(ALL_ID, &color("#ff0000")).is_err());
            assert!(changes(&hid).is_empty());
        }
        assert!(start(&mk2(0), "mk2-as-k55").info.problem.is_some());
    }

    /// OpenRGB saw this keyboard give zeros to the first question after it was plugged in, and answer a later one.
    #[test]
    fn a_k70_mk2_that_answers_later_and_as_a_feature_report_fills_its_page_in() {
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| vec![0u8; PACKET]));
        let mut task = start_mk2(&hid, "late");
        assert!(task.info.details.iter().any(|(label, text)| label == "Status" && text.contains("no answer")));
        assert_eq!((task.info.problem.clone(), task.info.firmware.clone()), (None, None));
        assert!(!task.info.editable);
        assert!(task.set_blind(ALL_ID, &color("#ff0000")).is_err());
        assert!(changes(&hid).is_empty());
        hid.0.lock().unwrap().on_feature = Some(Box::new(|_| mk2_identification(0)));
        let info = task.info().unwrap();
        assert_eq!(info.firmware.as_deref(), Some("3.24"));
        assert_eq!(info.layout.unwrap().physical, Some(kblayout::Physical::Ansi));
        assert!(info.editable);
        task.set_blind(ALL_ID, &color("#0000ff")).unwrap();
        task.give_back();
    }

    #[test]
    fn a_keyboard_without_the_feature_report_still_gets_a_page() {
        struct NoFeature(FakeHid);
        impl Hid for NoFeature {
            fn write(&self, data: &[u8]) -> Result<usize> {
                self.0.write(data)
            }
            fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
                self.0.read_timeout(buf, timeout_ms)
            }
            fn send_feature(&self, _data: &[u8]) -> Result<()> {
                Err(Error::Hid(hidapi::HidError::HidApiError { message: "refused".into() }))
            }
            fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
                self.0.get_feature(buf)
            }
        }
        let hid = NoFeature(FakeHid::new(|_| Vec::new()));
        let model = find(VENDOR, K70_RGB_MK2).unwrap();
        let backups = std::env::temp_dir().join(format!("perihub-test-corsair-mk2-refused-{}", std::process::id()));
        let task = start_for_test(Box::new(hid), model, K70_RGB_MK2, true, backups).unwrap();
        assert!(task.info.details.iter().any(|(label, text)| label == "Status" && text.contains("no answer")));
        assert!(task.info.raw.iter().any(|line| line.contains("refused")), "{:?}", task.info.raw);
        assert!(!task.info.editable);
    }

    #[test]
    fn the_k70_mk2_is_opened_on_its_control_interface_only() {
        let model = find(VENDOR, K70_RGB_MK2).unwrap();
        assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC2)));
        assert!(opened_on_linux(model));
    }
}
