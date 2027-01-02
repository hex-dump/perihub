//! Corsair mice and keyboards that speak the protocol described in `docs/protocols/corsair-bragi.md`,
//! written from that page only. PeriHub reads them by default; lighting, DPI and polling rate changes
//! are experimental and gated behind the command allowlist below.

pub mod device;
pub mod models;

use std::time::{Duration, Instant};

use crate::color::Rgb;
use crate::error::{Error, Result};
use crate::hidpp::Transport;

pub const CORSAIR: u16 = 0x1B1C;
/// HID interface the mice take requests on.
pub const CONTROL_INTERFACE: i32 = 1;
/// Packet size of most mice; a few use 128 bytes (see the model table).
pub const PACKET: usize = 64;
const MARKER: u8 = 0x08;
const TIMEOUT: Duration = Duration::from_millis(1000);

mod command {
    pub const SET: u8 = 0x01;
    pub const GET: u8 = 0x02;
    pub const CLOSE: u8 = 0x05;
    pub const WRITE: u8 = 0x06;
    pub const CONTINUE: u8 = 0x07;
    pub const OPEN: u8 = 0x0D;
    pub const KEEP_ALIVE: u8 = 0x12;
}

pub mod property {
    pub const POLLING: u8 = 0x01;
    /// Battery level in tenths of a percent (0–1000).
    pub const BATTERY: u8 = 0x0F;
    pub const PRODUCT_ID: u8 = 0x12;
    /// On a receiver: bit n set while the device on channel n is connected.
    pub const CHANNELS: u8 = 0x36;
    pub const MODE: u8 = 0x03;
    pub const FIRMWARE: u8 = 0x13;
    pub const DPI_X: u8 = 0x21;
    pub const DPI_Y: u8 = 0x22;
    /// DPI on both axes, on mice that have no separate X and Y (OpenLinkHub writes it there on the
    /// KATAR PRO WIRELESS and some other wireless mice).
    pub const DPI: u8 = 0x20;
    /// On a keyboard: its physical layout (see [`crate::kblayout::corsair`]).
    pub const PHYSICAL_LAYOUT: u8 = 0x41;
}

pub const MODE_HARDWARE: u8 = 1;
pub const MODE_SOFTWARE: u8 = 2;
/// Observed on the K70 RGB TKL (`1b1c:1b73`, issue #618) while the physical Tournament Switch is on:
/// firmware (`0x13`), polling rate (`0x01`) and physical layout (`0x41`) reads all return status
/// `0x03`. PeriHub never writes this value and keeps the connection read-only.
pub const MODE_TOURNAMENT: u8 = 7;

/// Decodes a Bragi polling rate property value (`0x01`) into Hz.
pub const fn polling_hz(value: u32) -> Option<u16> {
    match value {
        1 => Some(125),
        2 => Some(250),
        3 => Some(500),
        4 => Some(1000),
        5 => Some(2000),
        6 => Some(4000),
        7 => Some(8000),
        _ => None,
    }
}

/// Encodes a polling rate in Hz into the Bragi property `0x01` value.
pub const fn polling_code(hz: u16) -> Option<u8> {
    match hz {
        125 => Some(1),
        250 => Some(2),
        500 => Some(3),
        1000 => Some(4),
        2000 => Some(5),
        4000 => Some(6),
        8000 => Some(7),
        _ => None,
    }
}

/// Which Bragi DPI property a mouse uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiProperty {
    /// Combined both-axes DPI (`0x20`).
    Combined,
    /// Separate X (`0x21`) and Y (`0x22`) DPI properties.
    Xy,
}

/// Scope of an allowed DPI write: only the property the mouse answered on open, within its bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiWrite {
    pub property: DpiProperty,
    pub min: u16,
    pub max: u16,
}

/// Which write commands may currently reach the device. Everything else is refused by [`allowed`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WritePolicy {
    /// While experimental lighting is on: the model's lighting format.
    pub lighting: Option<LightingFormat>,
    /// While a DPI write or undo is in progress: the property and inclusive DPI range allowed.
    pub dpi: Option<DpiWrite>,
    /// While a USB-cable polling rate write or undo is in progress: the highest code (`1..=7`) allowed.
    pub max_polling_code: Option<u8>,
}

const LIGHTING_HANDLE: u8 = 0;

/// How a model takes its lighting: the resource it is written to and the order of the colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightingFormat {
    /// Resource `0x01`: all red values, then all green, then all blue.
    Planar,
    /// Resource `0x22`: `12 00`, then red, green and blue of each LED.
    Interleaved,
}

impl LightingFormat {
    pub const ALL: [Self; 2] = [Self::Planar, Self::Interleaved];

    const fn resource(self) -> u8 {
        match self {
            Self::Planar => 0x01,
            Self::Interleaved => 0x22,
        }
    }

    /// The bytes written to the lighting handle for these colours, one per LED.
    pub fn data(self, colors: &[Rgb]) -> Vec<u8> {
        match self {
            Self::Planar => {
                let mut data: Vec<u8> = colors.iter().map(|c| c.r).collect();
                data.extend(colors.iter().map(|c| c.g));
                data.extend(colors.iter().map(|c| c.b));
                data
            }
            Self::Interleaved => {
                let mut data = vec![0x12, 0x00];
                data.extend(colors.iter().flat_map(|c| [c.r, c.g, c.b]));
                data
            }
        }
    }
}

/// Argument of the close command before the handle.
const CLOSE_ONE: u8 = 0x01;

const STATUS_OK: u8 = 0x00;
const STATUS_ALREADY_OPEN: u8 = 0x03;
const STATUS_UNSUPPORTED: u8 = 0x05;

/// Where the data starts in the first packet of a write, and in the packets that continue it.
const WRITE_DATA_AT: usize = 7;
const CONTINUE_DATA_AT: usize = 3;

/// Whether a packet may reach the device. Reading a property is always allowed. Anything that
/// changes the device must match `policy`:
/// - experimental lighting: mode (hardware or software), handle 0 on the model's lighting resource,
///   lighting writes/continuations on handle 0, and keep-alive;
/// - scoped DPI write/undo: `SET` on `0x20` (for [`DpiProperty::Combined`]) or `0x21`/`0x22` (for
///   [`DpiProperty::Xy`]) with a 16-bit value inside `[min, max]`;
/// - scoped polling rate write/undo: `SET` on `0x01` with channel 0 only (USB cable, never behind a
///   receiver) and code in `1..=max_polling_code` (`<= 7`).
///
/// Every other command, property, value or resource is refused before it reaches HID.
pub fn allowed(packet: &[u8], policy: WritePolicy) -> bool {
    // The marker, with the channel of a device behind a receiver in its low bits.
    if packet.len() < 6 || packet[0] & !0x07 != MARKER {
        return false;
    }
    match packet[1] {
        command::GET => true,
        command::SET => {
            if packet[3] != 0 {
                return false;
            }
            match packet[2] {
                property::MODE => {
                    policy.lighting.is_some() && matches!(packet[4], MODE_HARDWARE | MODE_SOFTWARE) && packet[5] == 0
                }
                property::POLLING => {
                    // Never send polling rate writes behind a wireless receiver (channel != 0).
                    packet[0] == MARKER
                        && packet[5] == 0
                        && policy.max_polling_code.is_some_and(|max| max <= 7 && packet[4] >= 1 && packet[4] <= max)
                }
                property::DPI => {
                    let value = u16::from_le_bytes([packet[4], packet[5]]);
                    value > 0
                        && policy.dpi.is_some_and(|d| {
                            d.property == DpiProperty::Combined && d.min >= 1 && (d.min..=d.max).contains(&value)
                        })
                }
                property::DPI_X | property::DPI_Y => {
                    let value = u16::from_le_bytes([packet[4], packet[5]]);
                    value > 0
                        && policy.dpi.is_some_and(|d| {
                            d.property == DpiProperty::Xy && d.min >= 1 && (d.min..=d.max).contains(&value)
                        })
                }
                _ => false,
            }
        }
        command::OPEN => policy
            .lighting
            .is_some_and(|format| packet[2] == LIGHTING_HANDLE && packet[3] == format.resource() && packet[4] == 0),
        command::CLOSE => policy.lighting.is_some() && packet[2] == CLOSE_ONE && packet[3] == LIGHTING_HANDLE,
        command::WRITE | command::CONTINUE => policy.lighting.is_some() && packet[2] == LIGHTING_HANDLE,
        command::KEEP_ALIVE => policy.lighting.is_some(),
        _ => false,
    }
}

/// The packets of `size` bytes that write `data` to the lighting handle: the first one carries the
/// length, the others continue it.
fn write_packets(data: &[u8], size: usize, marker: u8) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut first = vec![0u8; size];
    first[0] = marker;
    first[1] = command::WRITE;
    first[2] = LIGHTING_HANDLE;
    first[3..7].copy_from_slice(&(data.len() as u32).to_le_bytes());
    let (head, mut rest) = data.split_at(data.len().min(size - WRITE_DATA_AT));
    first[WRITE_DATA_AT..WRITE_DATA_AT + head.len()].copy_from_slice(head);
    packets.push(first);
    while !rest.is_empty() {
        let mut next = vec![0u8; size];
        next[0] = marker;
        next[1] = command::CONTINUE;
        next[2] = LIGHTING_HANDLE;
        let (chunk, left) = rest.split_at(rest.len().min(size - CONTINUE_DATA_AT));
        next[CONTINUE_DATA_AT..CONTINUE_DATA_AT + chunk.len()].copy_from_slice(chunk);
        packets.push(next);
        rest = left;
    }
    packets
}

/// A Corsair mouse or keyboard on its control interface.
pub struct BragiDevice {
    dev: Box<dyn Transport>,
    /// Packet size of this device.
    size: usize,
    /// Channel of the device behind a receiver (1 to 7), or 0 for the device on the cable or the
    /// receiver itself.
    channel: u8,
    /// Which write commands are currently allowed to reach the device (see [`allowed`]).
    policy: WritePolicy,
    /// The device's name in the write log.
    label: String,
    /// Every request and answer, for the transcript of a test report (`crate::replay`).
    tape: crate::replay::Recording,
}

/// What a command that changes the device does, for the write log.
fn command_name(packet: &[u8]) -> &'static str {
    match packet[1] {
        command::SET => match packet.get(2).copied() {
            Some(property::MODE) => "set mode",
            Some(property::POLLING) => "set polling rate",
            Some(property::DPI | property::DPI_X | property::DPI_Y) => "set DPI",
            _ => "set property",
        },
        command::OPEN => "open lighting",
        command::CLOSE => "close lighting",
        command::WRITE | command::CONTINUE => "write lighting",
        command::KEEP_ALIVE => "keep-alive",
        _ => "other",
    }
}

impl BragiDevice {
    /// `size`: the packet size of the model, 64 or 128 bytes.
    pub fn new(dev: impl Transport + 'static, size: usize) -> Self {
        // Recording only writes down what goes through: it sends nothing of its own.
        let tape = crate::replay::Recording::default();
        let dev = tape.transport(Box::new(dev), crate::replay::MAIN);
        Self { dev, size, channel: 0, policy: WritePolicy::default(), label: "Corsair device".into(), tape }
    }

    /// Every request and answer since the device was opened or since the last call, as a
    /// transcript (`docs/replay.md`), with the receiver channel. Trailing bytes after byte 13 of a
    /// receiver's `0x36` channel answer carry a per-unit identifier on SLIPSTREAM receivers (issue
    /// #519) and are masked as `xx`.
    pub fn transcript(&mut self, device: crate::replay::Device) -> crate::replay::Transcript {
        let mut events = self.tape.take();
        let private =
            [crate::replay::Private { request: &[MARKER, command::GET, property::CHANNELS], at: 0, answer: 14..64 }];
        crate::replay::anonymize(&mut events, &private);
        let family = crate::replay::Family::CorsairBragi;
        let mut transcript =
            crate::replay::Transcript::recorded(device, family, events, &crate::replay::Classifier::Bragi);
        transcript.slot = (self.channel != 0).then_some(self.channel);
        transcript
    }

    /// Records nothing more: the transcript of a test report holds the first reading.
    pub fn stop_recording(&self) {
        self.tape.stop();
    }

    /// Names the device in the write log.
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    /// Lets the lighting commands of this format through, or none of them.
    pub fn set_lighting_allowed(&mut self, format: Option<LightingFormat>) {
        self.policy.lighting = format;
    }

    /// Lets scoped DPI writes through, or refuses them.
    pub fn set_dpi_allowed(&mut self, dpi: Option<DpiWrite>) {
        self.policy.dpi = dpi;
    }

    /// Lets scoped USB-cable polling rate writes through up to `max_code` (`1..=7`), or refuses them.
    pub fn set_polling_allowed(&mut self, max_code: Option<u8>) {
        self.policy.max_polling_code = max_code;
    }

    fn lighting_format(&self) -> Result<LightingFormat> {
        self.policy.lighting.ok_or_else(|| Error::Invalid("experimental lighting is off".into()))
    }

    /// Talks to the device on this channel of a receiver from now on.
    pub fn set_channel(&mut self, channel: u8) {
        self.channel = channel & 0x07;
    }

    /// On a receiver: the channels whose device is connected now.
    pub fn connected_channels(&mut self) -> Result<Vec<u8>> {
        let mut packet = self.packet(command::GET, &[property::CHANNELS]);
        packet[0] = MARKER;
        let reply = self.request(&packet)?;
        Ok((1..=7).filter(|n| reply[3] >> n & 1 == 1).collect())
    }

    /// USB product id the device reports (behind a receiver, the same as on its cable).
    pub fn product_id(&mut self) -> Result<u16> {
        let id = self.property(property::PRODUCT_ID)? as u16;
        if id == 0xFFFF { Err(Error::Unreachable) } else { Ok(id) }
    }

    /// Sends a packet and returns the reply to it, whatever its status. Anything but a read is
    /// refused unless allowed by `self.policy`, and kept in the write log.
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        if !allowed(packet, self.policy) {
            return Err(Error::Invalid(format!("command {:#04x} is not allowed on this device", packet[1])));
        }
        if packet[1] == command::GET {
            return self.transfer(packet);
        }
        let kind = command_name(packet);
        crate::writes::allow(&self.label, kind, packet)?;
        let result = self.transfer(packet);
        let outcome = match &result {
            Ok(reply) if reply[2] == STATUS_OK => "ok".to_string(),
            Ok(reply) => format!("status {:#04x}", reply[2]),
            Err(error) => error.to_string(),
        };
        crate::writes::note(&self.label, kind, packet, &outcome);
        result
    }

    fn transfer(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let mut out = vec![0u8; self.size + 1];
        out[1..=packet.len()].copy_from_slice(packet);
        self.dev.write(&out)?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            let mut reply = vec![0u8; self.size];
            let n = self.dev.read_timeout(&mut reply, left.as_millis().max(1) as i32)?;
            if n == 0 {
                return Err(Error::Timeout);
            }
            // Other reports can arrive on the same interface: only the reply to this command counts.
            if n >= 7 && reply[1] == packet[1] {
                return Ok(reply);
            }
        }
    }

    /// Sends a packet and fails unless the mouse reports success.
    fn request(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let reply = self.exchange(packet)?;
        match reply[2] {
            STATUS_OK => Ok(reply),
            STATUS_UNSUPPORTED => Err(Error::Protocol(format!("command {:#04x} is not supported", packet[1]))),
            status => Err(Error::Protocol(format!("command {:#04x} failed with status {status:#04x}", packet[1]))),
        }
    }

    fn packet(&self, command: u8, args: &[u8]) -> Vec<u8> {
        let mut packet = vec![0u8; self.size];
        packet[0] = MARKER | self.channel;
        packet[1] = command;
        packet[2..2 + args.len()].copy_from_slice(args);
        packet
    }

    /// Reads a property: three bytes, little endian.
    pub fn property(&mut self, property: u8) -> Result<u32> {
        let reply = self.request(&self.packet(command::GET, &[property]))?;
        Ok(u32::from_le_bytes([reply[3], reply[4], reply[5], 0]))
    }

    /// Firmware version as "major.minor.build".
    pub fn firmware(&mut self) -> Result<String> {
        let reply = self.request(&self.packet(command::GET, &[property::FIRMWARE]))?;
        Ok(format!("{}.{}.{}", reply[3], reply[4], u16::from_le_bytes([reply[5], reply[6]])))
    }

    pub fn set_mode(&mut self, mode: u8) -> Result<()> {
        self.request(&self.packet(command::SET, &[property::MODE, 0, mode, 0])).map(|_| ())
    }

    /// Writes a 16-bit little-endian property (`0x01`, `0x20`, `0x21`, `0x22`).
    fn set_property_u16(&mut self, prop: u8, value: u16) -> Result<()> {
        let [lo, hi] = value.to_le_bytes();
        self.request(&self.packet(command::SET, &[prop, 0, lo, hi])).map(|_| ())
    }

    /// Writes combined DPI (`0x20`), when allowed by `self.policy.dpi`.
    pub fn set_dpi_combined(&mut self, dpi: u16) -> Result<()> {
        self.set_property_u16(property::DPI, dpi)
    }

    /// Writes X-axis DPI (`0x21`), when allowed by `self.policy.dpi`.
    pub fn set_dpi_x(&mut self, dpi_x: u16) -> Result<()> {
        self.set_property_u16(property::DPI_X, dpi_x)
    }

    /// Writes Y-axis DPI (`0x22`), when allowed by `self.policy.dpi`.
    pub fn set_dpi_y(&mut self, dpi_y: u16) -> Result<()> {
        self.set_property_u16(property::DPI_Y, dpi_y)
    }

    /// Writes separate X (`0x21`) and Y (`0x22`) DPI, when allowed by `self.policy.dpi`.
    pub fn set_dpi_xy(&mut self, dpi_x: u16, dpi_y: u16) -> Result<()> {
        self.set_dpi_x(dpi_x)?;
        self.set_dpi_y(dpi_y)
    }

    /// Writes the polling rate property (`0x01`), when allowed by `self.policy.max_polling_code`.
    pub fn set_polling_code(&mut self, code: u8) -> Result<()> {
        self.set_property_u16(property::POLLING, u16::from(code))
    }

    /// Opens handle 0 on the lighting resource, closing it first if it was left open.
    pub fn open_lighting(&mut self) -> Result<()> {
        let resource = self.lighting_format()?.resource();
        let open = self.packet(command::OPEN, &[LIGHTING_HANDLE, resource, 0]);
        let mut reply = self.exchange(&open)?;
        if reply[2] == STATUS_ALREADY_OPEN {
            self.close_lighting()?;
            reply = self.exchange(&open)?;
        }
        match reply[2] {
            STATUS_OK => Ok(()),
            status => Err(Error::Protocol(format!("it refused to open its lighting (status {status:#04x})"))),
        }
    }

    pub fn close_lighting(&mut self) -> Result<()> {
        self.request(&self.packet(command::CLOSE, &[CLOSE_ONE, LIGHTING_HANDLE])).map(|_| ())
    }

    pub fn write_lighting(&mut self, colors: &[Rgb]) -> Result<()> {
        for packet in write_packets(&self.lighting_format()?.data(colors), self.size, MARKER | self.channel) {
            self.request(&packet)?;
        }
        Ok(())
    }

    pub fn keep_alive(&mut self) -> Result<()> {
        self.request(&self.packet(command::KEEP_ALIVE, &[])).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(bytes: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; PACKET];
        p[..bytes.len()].copy_from_slice(bytes);
        p
    }

    fn lighting_policy(format: LightingFormat) -> WritePolicy {
        WritePolicy { lighting: Some(format), ..WritePolicy::default() }
    }

    #[test]
    fn reads_are_always_allowed_changes_only_with_experimental_lighting() {
        let get = packet(&[0x08, 0x02, 0x13]);
        assert!(allowed(&get, WritePolicy::default()));
        let software = packet(&[0x08, 0x01, 0x03, 0x00, 0x02, 0x00]);
        assert!(!allowed(&software, WritePolicy::default()));
        assert!(!allowed(&packet(&[0x08, 0x12]), WritePolicy::default()));
        for format in LightingFormat::ALL {
            assert!(allowed(&software, lighting_policy(format)));
            assert!(allowed(&packet(&[0x08, 0x12]), lighting_policy(format)));
        }
    }

    #[test]
    fn a_model_opens_only_the_resource_of_its_own_format() {
        let open = |resource| packet(&[0x08, 0x0D, 0x00, resource, 0x00]);
        for (format, own) in [(LightingFormat::Planar, 0x01), (LightingFormat::Interleaved, 0x22)] {
            for resource in 0..=0xFF {
                assert_eq!(
                    allowed(&open(resource), lighting_policy(format)),
                    resource == own,
                    "{format:?} {resource:#x}"
                );
                assert!(!allowed(&open(resource), WritePolicy::default()));
            }
        }
        // The high byte of the resource.
        assert!(!allowed(&packet(&[0x08, 0x0D, 0x00, 0x22, 0x01]), lighting_policy(LightingFormat::Interleaved)));
    }

    #[test]
    fn only_the_lighting_commands_get_through() {
        for format in LightingFormat::ALL {
            only_lighting_commands(lighting_policy(format));
        }
    }

    fn only_lighting_commands(on: WritePolicy) {
        // Other properties: polling rate, brightness, DPI.
        for property in [0x01, 0x02, 0x1E, 0x20, 0x21, 0x22, 0xC9] {
            assert!(!allowed(&packet(&[0x08, 0x01, property, 0x00, 0x01, 0x00]), on), "{property:#x}");
        }
        // Another value for the mode.
        assert!(!allowed(&packet(&[0x08, 0x01, 0x03, 0x00, 0x03, 0x00]), on));
        // Another handle or resource, such as the wireless pairing id (5) and key (6).
        assert!(!allowed(&packet(&[0x08, 0x0D, 0x01, 0x01, 0x00]), on));
        assert!(!allowed(&packet(&[0x08, 0x0D, 0x00, 0x05, 0x00]), on));
        assert!(!allowed(&packet(&[0x08, 0x0D, 0x00, 0x06, 0x00]), on));
        assert!(!allowed(&packet(&[0x08, 0x06, 0x01]), on));
        assert!(!allowed(&packet(&[0x08, 0x05, 0x01, 0x01]), on));
        // Commands PeriHub never uses, and packets without the marker.
        for command in [0x00, 0x03, 0x04, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0E, 0x13, 0xFF] {
            assert!(!allowed(&packet(&[0x08, command]), on), "{command:#x}");
        }
        assert!(!allowed(&packet(&[0x07, 0x02, 0x13]), on));
        assert!(!allowed(&packet(&[0x18, 0x02, 0x13]), on));
        // A device behind a receiver: the channel in the marker.
        assert!(allowed(&packet(&[0x09, 0x02, 0x13]), WritePolicy::default()));
        assert!(!allowed(&packet(&[0x09, 0x01, 0x01, 0x00, 0x01, 0x00]), on));
    }

    #[test]
    fn dpi_writes_require_matching_property_and_bounds() {
        let xy = WritePolicy {
            dpi: Some(DpiWrite { property: DpiProperty::Xy, min: 100, max: 18000 }),
            ..WritePolicy::default()
        };
        let combined = WritePolicy {
            dpi: Some(DpiWrite { property: DpiProperty::Combined, min: 200, max: 12400 }),
            ..WritePolicy::default()
        };
        let set = |marker: u8, prop: u8, val: u16| {
            let [lo, hi] = val.to_le_bytes();
            packet(&[marker, 0x01, prop, 0x00, lo, hi])
        };
        assert!(allowed(&set(0x08, 0x21, 800), xy));
        assert!(allowed(&set(0x08, 0x22, 800), xy));
        assert!(allowed(&set(0x09, 0x21, 800), xy), "receiver channel allowed for DPI");
        assert!(!allowed(&set(0x08, 0x20, 800), xy), "wrong DPI property");
        assert!(!allowed(&set(0x08, 0x21, 50), xy), "below min");
        assert!(!allowed(&set(0x08, 0x21, 18100), xy), "above max");
        assert!(!allowed(&set(0x08, 0x21, 800), WritePolicy::default()));

        assert!(allowed(&set(0x08, 0x20, 1600), combined));
        assert!(allowed(&set(0x09, 0x20, 1600), combined));
        assert!(!allowed(&set(0x08, 0x21, 1600), combined));
        assert!(!allowed(&set(0x08, 0x22, 1600), combined));
        assert!(!allowed(&set(0x08, 0x20, 100), combined));
        assert!(!allowed(&set(0x08, 0x20, 12500), combined));
        // Non-zero reserved byte 3 is refused.
        assert!(!allowed(&packet(&[0x08, 0x01, 0x20, 0x01, 0x20, 0x03]), combined));
        // Zero DPI and a zero lower bound are always refused, even if the policy range allows 0.
        let zero_xy = WritePolicy {
            dpi: Some(DpiWrite { property: DpiProperty::Xy, min: 0, max: 18000 }),
            ..WritePolicy::default()
        };
        let zero_combined = WritePolicy {
            dpi: Some(DpiWrite { property: DpiProperty::Combined, min: 0, max: 12400 }),
            ..WritePolicy::default()
        };
        assert!(!allowed(&set(0x08, 0x21, 0), zero_xy));
        assert!(!allowed(&set(0x08, 0x22, 0), zero_xy));
        assert!(!allowed(&set(0x08, 0x21, 800), zero_xy), "min == 0 policy must be rejected");
        assert!(!allowed(&set(0x08, 0x20, 0), zero_combined));
        assert!(!allowed(&set(0x08, 0x20, 800), zero_combined), "min == 0 policy must be rejected");
    }

    #[test]
    fn polling_writes_enforce_max_code_and_usb_cable_only() {
        let p1000 = WritePolicy { max_polling_code: Some(4), ..WritePolicy::default() };
        let p8000 = WritePolicy { max_polling_code: Some(7), ..WritePolicy::default() };
        let set = |marker: u8, code: u8| packet(&[marker, 0x01, 0x01, 0x00, code, 0x00]);
        for code in 1..=4 {
            assert!(allowed(&set(0x08, code), p1000));
            assert!(!allowed(&set(0x09, code), p1000), "receiver channel must never write polling");
        }
        assert!(!allowed(&set(0x08, 0), p1000));
        assert!(!allowed(&set(0x08, 5), p1000), "1000 Hz mouse refuses 2000 Hz");
        assert!(!allowed(&set(0x08, 7), p1000), "1000 Hz mouse refuses 8000 Hz");
        for code in 1..=7 {
            assert!(allowed(&set(0x08, code), p8000));
            assert!(!allowed(&set(0x09, code), p8000));
        }
        assert!(!allowed(&set(0x08, 8), p8000));
        assert!(!allowed(&packet(&[0x08, 0x01, 0x01, 0x00, 0x04, 0x01]), p1000), "high byte must be 0");
    }

    #[test]
    fn polling_hz_and_code_roundtrip() {
        for (code, hz) in [(1, 125), (2, 250), (3, 500), (4, 1000), (5, 2000), (6, 4000), (7, 8000)] {
            assert_eq!(polling_hz(u32::from(code)), Some(hz));
            assert_eq!(polling_code(hz), Some(code));
        }
        assert_eq!(polling_hz(0), None);
        assert_eq!(polling_hz(8), None);
        assert_eq!(polling_code(100), None);
    }

    #[test]
    fn lighting_is_all_red_then_green_then_blue() {
        let colors = [Rgb { r: 1, g: 2, b: 3 }, Rgb { r: 4, g: 5, b: 6 }];
        assert_eq!(LightingFormat::Planar.data(&colors), [1, 4, 2, 5, 3, 6]);
    }

    #[test]
    fn interleaved_lighting_is_a_header_then_each_led() {
        let colors = [Rgb { r: 1, g: 2, b: 3 }, Rgb { r: 4, g: 5, b: 6 }];
        assert_eq!(LightingFormat::Interleaved.data(&colors), [0x12, 0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_short_write_is_one_packet_with_the_length() {
        let packets = write_packets(&[9; 15], PACKET, MARKER);
        assert_eq!(packets.len(), 1);
        assert_eq!(&packets[0][..7], &[0x08, 0x06, 0x00, 15, 0, 0, 0]);
        assert_eq!(&packets[0][7..22], &[9; 15]);
        assert!(packets[0][22..].iter().all(|&b| b == 0));
    }

    #[test]
    fn a_long_write_continues_in_more_packets() {
        let data: Vec<u8> = (0..130).map(|i| i as u8).collect();
        let packets = write_packets(&data, PACKET, MARKER);
        // 57 bytes in the first packet, 61 in each of the others.
        assert_eq!(packets.len(), 3);
        // With 128-byte packets: 121, then 125.
        let big = write_packets(&data, 128, MARKER);
        assert_eq!(big.len(), 2);
        assert!(big.iter().all(|p| p.len() == 128));
        assert_eq!(big[1][3], 121);
        assert_eq!(&packets[1][..3], &[0x08, 0x07, 0x00]);
        assert_eq!(packets[1][3], 57);
        assert_eq!(packets[2][3], 118);
        assert!(packets.iter().all(|p| allowed(p, lighting_policy(LightingFormat::Planar))));
    }

    /// A simulated mouse that answers every packet with the same command and a fixed status.
    struct Echo {
        sent: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
        status: u8,
    }

    impl Transport for Echo {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.sent.lock().unwrap().push(data.to_vec());
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], _millis: i32) -> Result<usize> {
            let sent = self.sent.lock().unwrap();
            let last = sent.last().unwrap();
            buf[0] = 0;
            buf[1] = last[2];
            buf[2] = self.status;
            buf[3] = 4;
            buf[4] = 2;
            buf[5] = 7;
            Ok(PACKET)
        }
    }

    #[test]
    fn a_refused_command_never_reaches_the_mouse() {
        let sent = Default::default();
        let mut dev = BragiDevice::new(Echo { sent: std::sync::Arc::clone(&sent), status: 0 }, PACKET);
        assert!(dev.set_mode(MODE_SOFTWARE).is_err());
        assert!(dev.set_dpi_combined(800).is_err());
        assert!(dev.set_dpi_xy(800, 800).is_err());
        assert!(dev.set_polling_code(4).is_err());
        assert!(dev.keep_alive().is_err());
        assert!(sent.lock().unwrap().is_empty());
        assert_eq!(dev.firmware().unwrap(), "4.2.7");
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        // Report id 0, then the packet.
        assert_eq!(&sent[0][..4], &[0x00, 0x08, 0x02, 0x13]);
        assert_eq!(sent[0].len(), PACKET + 1);
    }

    #[test]
    fn a_device_behind_a_receiver_gets_its_channel_in_every_packet() {
        let sent = Default::default();
        let mut dev = BragiDevice::new(Echo { sent: std::sync::Arc::clone(&sent), status: 0 }, PACKET);
        // The receiver answers 4, 2, 7 to every read: bits 2 (0b100) for property 0x36.
        assert_eq!(dev.connected_channels().unwrap(), [2]);
        dev.set_channel(2);
        dev.firmware().unwrap();
        dev.set_lighting_allowed(Some(LightingFormat::Planar));
        dev.write_lighting(&[Rgb { r: 1, g: 2, b: 3 }]).unwrap();
        let sent = sent.lock().unwrap();
        assert_eq!(sent[0][1], 0x08, "the receiver itself");
        assert_eq!(sent[1][1], 0x0A, "channel 2");
        assert_eq!(sent[2][1], 0x0A);
    }

    #[test]
    fn an_error_status_is_an_error() {
        let mut dev = BragiDevice::new(Echo { sent: Default::default(), status: STATUS_UNSUPPORTED }, PACKET);
        assert!(dev.property(property::POLLING).is_err());
    }
}
