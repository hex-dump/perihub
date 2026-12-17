//! Finding a unit's serial number inside bytes, so that it can be left out of a report.
//!
//! A device's string descriptors are never written into a report (see [`super`]), but the same serial
//! number can come back inside a vendor-defined report or a feature report, where nothing says what
//! the bytes are. The recording and the report of the devices PeriHub does not know both read the
//! serial number from the device itself and write it as `xx` wherever it shows up.

use std::ops::Range;

/// A serial number shorter than this, or made of one repeated character ("000000", which some
/// devices have), or with no digit at all (a name such as "Receiver" or the product's own, which some
/// devices give as their serial number), tells no unit from another: hiding it would only damage the
/// bytes around it, or the device's name.
const MIN_LEN: usize = 6;

/// Whether `serial` is one that tells units apart.
pub fn tells_units_apart(serial: &str) -> bool {
    let serial = serial.trim();
    let first = serial.chars().next();
    serial.chars().count() >= MIN_LEN
        && serial.chars().any(|c| Some(c) != first)
        && serial.chars().any(|c| c.is_ascii_digit())
}

/// The text of a string descriptor (`data`: its length byte, its type 3, then UTF-16LE), when it
/// is one that tells units apart.
pub fn from_string_descriptor(data: &[u8]) -> Option<String> {
    if data.len() < 4 || data[1] != 3 {
        return None;
    }
    let end = usize::from(data[0]).clamp(2, data.len());
    let units: Vec<u16> = data[2..end].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    String::from_utf16(&units)
        .ok()
        .map(|s| s.trim_end_matches('\0').trim().to_string())
        .filter(|s| tells_units_apart(s))
}

/// Where `serial` is in `data`, as text (upper or lower case alike) or as the UTF-16 of a string
/// descriptor, merged and in order. Nothing for a serial number that does not tell units apart.
pub fn find(data: &[u8], serial: &str) -> Vec<Range<usize>> {
    if !tells_units_apart(serial) {
        return Vec::new();
    }
    let serial = serial.trim();
    let wide: Vec<u8> = serial.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut found: Vec<Range<usize>> = Vec::new();
    for pattern in [serial.as_bytes(), wide.as_slice()] {
        if pattern.len() > data.len() {
            continue;
        }
        for at in 0..=data.len() - pattern.len() {
            if data[at..at + pattern.len()].eq_ignore_ascii_case(pattern) {
                found.push(at..at + pattern.len());
            }
        }
    }
    found.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in found {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// Where any of `serials` is in `data`, merged and in order.
pub fn find_any(data: &[u8], serials: &[String]) -> Vec<Range<usize>> {
    let mut all: Vec<Range<usize>> = serials.iter().flat_map(|s| find(data, s)).collect();
    all.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in all {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// The bytes in hex without spaces, each one in `hidden` written as `xx`.
pub fn hex_hiding(data: &[u8], hidden: &[Range<usize>]) -> String {
    data.iter()
        .enumerate()
        .map(|(i, b)| if hidden.iter().any(|r| r.contains(&i)) { "xx".to_string() } else { format!("{b:02x}") })
        .collect()
}
