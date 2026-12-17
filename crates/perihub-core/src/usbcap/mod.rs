//! USB recordings of what a device's official software sends it, for a device request
//! (docs/captures.md, "Let PeriHub record it").
//!
//! The capture is the system's own: USBPcap on Windows, installed only for the recording and removed
//! after it, and usbmon on Linux (see [`record`]). This module reads what they give ([`pcap`]),
//! keeps only the device asked for ([`Collector`] while recording, [`summary`] at the end), and
//! writes its transfers as short lines, step by step. Left out, always: every other device on the
//! bus, sound and video (isochronous transfers), the string descriptors that can hold the serial
//! number, and the reports a device sends that are not vendor-defined (key presses, mouse
//! movements), also when what an interface carries is not known. The serial number is also written
//! as `xx` wherever the device repeats it inside a report that is kept (see [`serial`]).

pub mod descriptors;
pub mod packet;
pub mod pcap;
pub mod record;
pub mod serial;
pub mod summary;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use packet::Kind;
pub use pcap::{Frame, Link};
pub use summary::{Step, Summary, Target, summarize};

/// The most a recording keeps in memory; beyond it the rest is dropped and the text says so.
pub const MAX_BYTES: usize = 64 << 20;

/// Another device on the same bus, as a recording saw it: never its data, only its ids (from a
/// device descriptor, when one came) and how many packets it had in each second. Enough to tell,
/// when the device is silent in a step, whether the bus was silent too or the software spoke to
/// something else (a receiver, another address).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Other {
    pub bus: u16,
    pub address: u16,
    pub ids: Option<(u16, u16)>,
    /// Packets in each second (seconds since 1970).
    pub seconds: BTreeMap<i64, u32>,
}

/// What a [`Collector`] kept.
#[derive(Debug, Default)]
pub struct Collected {
    /// The device's frames (and the control frames before it was found), in time order.
    pub frames: Vec<Frame>,
    /// Bus and address of the device: as the system said, and every address it was found at.
    pub addresses: BTreeSet<(u16, u16)>,
    /// More than [`MAX_BYTES`] came: the end is missing.
    pub cut: bool,
    pub others: Vec<Other>,
}

/// What is kept while recording, as frames arrive: the device's frames, and before the device is
/// known only control transfers (where its device descriptor comes), never another device's
/// reports. Sound and video are dropped at once. Of the other devices, only their ids and their
/// packets per second ([`Other`]).
///
/// The device is followed to a new address (it was plugged in again, or the system reset it) by a
/// device descriptor with its ids, or by a configuration descriptor identical to its own.
#[derive(Debug)]
pub struct Collector {
    link: Link,
    vendor_id: u16,
    product_id: u16,
    /// Bus and address of the device, as the system said or as found in the recording.
    pub addresses: BTreeSet<(u16, u16)>,
    pub frames: Vec<Frame>,
    bytes: usize,
    /// More than [`MAX_BYTES`] came: the end is missing.
    pub cut: bool,
    /// The device's configuration descriptor, once one came from it.
    configuration: Option<Vec<u8>>,
    others: BTreeMap<(u16, u16), Other>,
}

/// A whole configuration descriptor (type 2, as long as its total length says).
fn configuration_descriptor(data: &[u8]) -> bool {
    data.len() >= 9 && data[0] == 9 && data[1] == 2 && usize::from(u16::from_le_bytes([data[2], data[3]])) == data.len()
}

impl Collector {
    pub fn new(link: Link, vendor_id: u16, product_id: u16, addresses: impl IntoIterator<Item = (u16, u16)>) -> Self {
        Self {
            link,
            vendor_id,
            product_id,
            addresses: addresses.into_iter().collect(),
            frames: Vec::new(),
            bytes: 0,
            cut: false,
            configuration: None,
            others: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, frame: Frame) {
        let Some(p) = packet::parse(self.link, &frame) else { return };
        if p.kind == Kind::Isochronous {
            return;
        }
        let at = (p.bus, p.address);
        let answer = p.kind == Kind::Control && p.completion;
        let device = answer.then(|| descriptors::device_descriptor(p.data)).flatten();
        // A device descriptor with the device's ids, from the device (also after it was plugged in
        // again), or its own configuration descriptor at another address.
        let found = device.is_some_and(|d| (d.vendor_id, d.product_id) == (self.vendor_id, self.product_id))
            || (answer && self.configuration.as_deref().is_some_and(|c| c == p.data));
        if found && self.addresses.insert(at) {
            self.others.remove(&at);
        }
        let mine = self.addresses.contains(&at);
        if mine {
            if answer && self.configuration.is_none() && configuration_descriptor(p.data) {
                self.configuration = Some(p.data.to_vec());
            }
        } else {
            let other =
                self.others.entry(at).or_insert_with(|| Other { bus: at.0, address: at.1, ..Default::default() });
            if let Some(d) = device {
                other.ids = Some((d.vendor_id, d.product_id));
            }
            *other.seconds.entry(p.time_us.div_euclid(1_000_000)).or_default() += 1;
        }
        let keep = mine || (p.kind == Kind::Control && self.addresses.is_empty());
        if !keep {
            return;
        }
        if self.bytes + frame.data.len() > MAX_BYTES {
            self.cut = true;
            return;
        }
        self.bytes += frame.data.len();
        self.frames.push(frame);
    }

    /// The frames of the device only (and the control frames before it was found), and what was seen
    /// of the others.
    pub fn finish(mut self) -> Collected {
        self.frames.sort_by_key(|f| f.time_us);
        Collected {
            frames: self.frames,
            addresses: self.addresses,
            cut: self.cut,
            others: self.others.into_values().collect(),
        }
    }
}
