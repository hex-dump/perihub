//! The G keys, M keys and MR key of a Logitech keyboard such as the G915 (0x8010, 0x8020, 0x8030), used
//! by PeriHub without G HUB: the keyboard tells PeriHub when they are pressed, and PeriHub runs the
//! software macro the user gave the key (see [`crate::softmacro`]). The M keys pick one of up to three
//! sets of G keys and light up; the MR key runs a macro of its own. What each call means and where it
//! comes from is in docs/protocols/logitech-keyboard-lighting.md ("G keys, M keys and MR").
//!
//! Everything here stays in the keyboard's RAM: the keys go back to what they did when PeriHub stops,
//! and after a power cycle the keyboard has forgotten it.
//!
//! Also here: what a keyboard keeps in its onboard profiles (0x8100), read only, for the test report
//! ([`KeyboardMemory`]). Which bytes hold which key and which light is not confirmed on a keyboard
//! yet, so PeriHub writes nothing there.

use serde::{Deserialize, Serialize};

use super::lighting::Lighting;
use super::{Event, HidppDevice, OnboardInfo, ROM_SECTOR_BASE, feature, profile};
use crate::error::{Error, Result};

/// The 0x8081 key ids of the G keys (G1 = 180 … G9 = 188): the keys with a light of their own tell how
/// many G keys the keyboard has (Solaar names them so; the G915 lists 180–184, the G915 X LS 180–188).
pub const G_KEY_IDS: std::ops::RangeInclusive<u8> = 180..=188;
/// 0x8010 function 2: the G and M keys tell PeriHub (1), or do what they did before (0).
const DIVERT: u8 = 1;
const UNDIVERT: u8 = 0;

/// What a keyboard has of G, M and MR keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GKeysInfo {
    pub g_keys: u8,
    pub m_keys: u8,
    pub mr: bool,
}

impl GKeysInfo {
    /// Reads how many M keys the keyboard has (0x8020 function 0, a read); the G keys come from the keys
    /// with a light of their own. `None` without 0x8010, or when no G key is known.
    pub fn read(dev: &mut HidppDevice, features: &[u16], lighting: Option<&Lighting>) -> Result<Option<Self>> {
        if !features.contains(&feature::GKEY) {
            return Ok(None);
        }
        let g_keys = lighting.map(|l| l.keys.iter().filter(|k| G_KEY_IDS.contains(k)).count()).unwrap_or(0) as u8;
        if g_keys == 0 {
            return Ok(None);
        }
        let m_keys = if features.contains(&feature::MKEYS) { dev.call(feature::MKEYS, 0, &[])?[0].min(8) } else { 0 };
        Ok(Some(Self { g_keys, m_keys, mr: features.contains(&feature::MR) }))
    }

    /// One set of G keys for each M key, or one without M keys.
    pub fn banks(&self) -> usize {
        (self.m_keys as usize).max(1)
    }
}

/// What the user gave the G keys, saved in PeriHub's settings by keyboard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GKeySettings {
    /// PeriHub gets the G, M and MR keys while it runs.
    pub enabled: bool,
    /// For each M key (one set without M keys), the software macro each G key runs, by the macro's
    /// trigger key ([`crate::softmacro::TRIGGER_KEYS`]); 0 runs nothing.
    #[serde(default)]
    pub banks: Vec<Vec<u8>>,
    /// The software macro the MR key runs; 0 nothing.
    #[serde(default)]
    pub mr: u8,
}

impl GKeySettings {
    /// The macro of G key `g` (from 0) in set `bank` (from 0), 0 for none.
    pub fn macro_for(&self, bank: usize, g: usize) -> u8 {
        self.banks.get(bank).and_then(|keys| keys.get(g)).copied().unwrap_or(0)
    }

    pub fn validate(&self, info: &GKeysInfo) -> Result<()> {
        if self.banks.len() > info.banks() || self.banks.iter().any(|keys| keys.len() > info.g_keys as usize) {
            return Err(Error::Invalid("the keyboard has fewer G or M keys".into()));
        }
        let all = self.banks.iter().flatten().chain(std::iter::once(&self.mr));
        if let Some(key) = all.copied().find(|k| *k != 0 && !crate::softmacro::TRIGGER_KEYS.contains(k)) {
            return Err(Error::Invalid(format!("key {key:#04x} does not start a software macro")));
        }
        Ok(())
    }
}

/// How the keys went this session, for the page and the test report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GKeysStatus {
    /// The set of G keys in use, from 1 (the M key lit).
    pub bank: u8,
    /// Presses PeriHub got, and the last one, such as "G2 (M1)".
    pub presses: u32,
    pub last: Option<String>,
}

/// The keys while PeriHub gets them.
pub struct GKeys {
    info: GKeysInfo,
    status: GKeysStatus,
    /// The keys held down, as the last notices said: a bit per G key, per M key, and the MR key.
    g_down: u32,
    m_down: u8,
    mr_down: bool,
}

impl GKeys {
    /// The G and M keys tell PeriHub when they are pressed (0x8010 function 2 `01`), and M1 lights up.
    pub fn start(dev: &mut HidppDevice, info: GKeysInfo) -> Result<Self> {
        dev.call(feature::GKEY, 2, &[DIVERT])?;
        let keys = Self {
            info,
            status: GKeysStatus { bank: 1, ..GKeysStatus::default() },
            g_down: 0,
            m_down: 0,
            mr_down: false,
        };
        if keys.info.mr {
            // Looked up so that its notices are told apart; nothing is sent to it.
            dev.has_feature(feature::MR);
        }
        keys.light_bank(dev)?;
        Ok(keys)
    }

    /// The keys do what they did before PeriHub (0x8010 function 2 `00`). The M keys' lights are left as
    /// they are: what the keyboard shows on them afterwards is not known.
    pub fn stop(dev: &mut HidppDevice) -> Result<()> {
        dev.call(feature::GKEY, 2, &[UNDIVERT])?;
        Ok(())
    }

    /// Lights the M key of the set in use (0x8020 function 1, a bit per key: M1 = 1, M2 = 2, M3 = 4).
    fn light_bank(&self, dev: &mut HidppDevice) -> Result<()> {
        if self.info.m_keys == 0 {
            return Ok(());
        }
        dev.call(feature::MKEYS, 1, &[1u8 << (self.status.bank - 1)])?;
        Ok(())
    }

    pub fn status(&self) -> GKeysStatus {
        self.status.clone()
    }

    /// Acts on the keyboard's notices: an M key picks its set of G keys and lights up; a G key or the MR
    /// key pressed gives the trigger key of the macro to run, if the user gave it one. Releases do nothing.
    /// The notices (Solaar's reading): 0x8010 a bitmap of the G keys held, low bit first over 4 bytes;
    /// 0x8020 a bitmap of the M keys in byte 0; 0x8030 byte 0, not 0 while MR is held.
    pub fn on_events(&mut self, dev: &mut HidppDevice, events: &[Event], settings: &GKeySettings) -> Result<Vec<u8>> {
        let mut run = Vec::new();
        for event in events {
            match event.feature {
                feature::GKEY => {
                    let down = u32::from_le_bytes([event.data[0], event.data[1], event.data[2], event.data[3]]);
                    let pressed = down & !self.g_down;
                    self.g_down = down;
                    for g in (0..self.info.g_keys as usize).filter(|g| pressed & (1 << g) != 0) {
                        let bank = self.status.bank as usize;
                        self.press(format!("G{} (M{bank})", g + 1), settings.macro_for(bank - 1, g), &mut run);
                    }
                }
                feature::MKEYS => {
                    let down = event.data[0];
                    let pressed = down & !self.m_down;
                    self.m_down = down;
                    if let Some(m) = (0..self.info.m_keys).find(|m| pressed & (1 << m) != 0) {
                        self.status.bank = m + 1;
                        self.status.presses += 1;
                        self.status.last = Some(format!("M{}", m + 1));
                        self.light_bank(dev)?;
                    }
                }
                feature::MR => {
                    let down = event.data[0] != 0;
                    if down && !self.mr_down {
                        self.press("MR".into(), settings.mr, &mut run);
                    }
                    self.mr_down = down;
                }
                _ => {}
            }
        }
        Ok(run)
    }

    fn press(&mut self, name: String, key: u8, run: &mut Vec<u8>) {
        self.status.presses += 1;
        self.status.last = Some(name);
        if key != 0 {
            run.push(key);
        }
    }
}

/// What a keyboard keeps in its onboard profiles (0x8100), read only: its mode, the profile in use, the
/// profile list and the profile in use as raw blocks, for the test report. The G915 reports 3 profiles,
/// 8 buttons and 16 sectors of 255 bytes, format 4 (issue #157): the button slots and the two LED blocks
/// are where the mice's layout has them (docs/protocols/logitech-onboard-profiles.md), but which slot is
/// which G key and which block is which light is not confirmed on a keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyboardMemory {
    /// 0x8100 function 2: 1 its onboard profiles, 2 a program (host mode).
    pub mode: u8,
    /// 0x8100 function 4: the address of the profile in use, such as "01 01" (factory profile 1).
    pub active: String,
    /// The profile list is the factory one: nothing was ever saved to the keyboard.
    pub factory_list: bool,
    /// The list's entries: the sector of each profile and whether it is on, such as "0101 on".
    pub list: Vec<String>,
    /// The profile in use (or else the first one of the list), as read.
    pub profile: Option<MemoryProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoryProfile {
    pub sector: u16,
    pub crc_ok: bool,
    /// Its button slots (4 bytes each, from byte 32), as many as the keyboard reports.
    pub buttons: Vec<String>,
    /// Its two LED blocks (11 bytes each, from byte 208).
    pub leds: Vec<String>,
}

/// Bytes 32 on: the button slots; 208 on: the LED blocks (the mice's layout, formats 1 to 5).
const OFF_BUTTONS: usize = 32;
const OFF_LEDS: usize = 208;
const LED_LEN: usize = 11;
const LED_BLOCKS: usize = 2;

impl KeyboardMemory {
    /// Reads it with read calls only (0x8100 functions 2, 4 and 5).
    pub fn read(dev: &mut HidppDevice, info: &OnboardInfo) -> Result<Self> {
        let mode = dev.onboard_mode()?;
        let active = dev.call(feature::ONBOARD_PROFILES, 4, &[])?;
        let size = info.sector_size;
        let own = dev.read_sector(0, size)?;
        let factory_list = !profile::crc_is_valid(&own);
        let list = if factory_list { dev.read_sector(ROM_SECTOR_BASE, size)? } else { own };
        let entries = list_entries(&list, info.profile_count as usize);
        let wanted = u16::from_be_bytes([active[0], active[1]]);
        let sector =
            Some(wanted).filter(|s| entries.iter().any(|(e, _)| e == s)).or_else(|| entries.first().map(|(s, _)| *s));
        let profile = match sector {
            Some(sector) => {
                let data = dev.read_sector(sector, size)?;
                Some(MemoryProfile::of(sector, &data, info.button_count as usize))
            }
            None => None,
        };
        Ok(Self {
            mode,
            active: crate::peripheral::hex(&active[..2]),
            factory_list,
            list: entries.iter().map(|(s, on)| format!("{s:04x} {}", if *on { "on" } else { "off" })).collect(),
            profile,
        })
    }
}

impl MemoryProfile {
    fn of(sector: u16, data: &[u8], buttons: usize) -> Self {
        let block = |at: usize, len: usize| data.get(at..at + len).map(crate::peripheral::hex);
        Self {
            sector,
            // A factory sector carries no CRC to check.
            crc_ok: profile::crc_is_valid(data),
            buttons: (0..buttons.min(16)).filter_map(|i| block(OFF_BUTTONS + 4 * i, 4)).collect(),
            leds: (0..LED_BLOCKS).filter_map(|i| block(OFF_LEDS + LED_LEN * i, LED_LEN)).collect(),
        }
    }
}

/// The entries of a profile list: 4 bytes each (sector, on, 0), up to `FF FF`.
fn list_entries(list: &[u8], max: usize) -> Vec<(u16, bool)> {
    list.chunks(4)
        .take_while(|e| e.len() == 4 && e[..2] != [0xFF, 0xFF])
        .take(max.max(1))
        .map(|e| (u16::from_be_bytes([e[0], e[1]]), e[2] != 0))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::hidpp::Access;
    use crate::hidpp::tests::{FakeDevice, reply};

    const FEATURES: &[u16] = &[feature::ROOT, feature::GKEY, feature::MKEYS, feature::MR, feature::ONBOARD_PROFILES];

    /// A G915 in slot 1 with three M keys and MR; its onboard memory holds a factory list of three
    /// profiles, and factory profile 1 has button slots `80 01 00 0n` and two LED blocks.
    /// What the fake keyboard got: feature, function, parameters.
    type Calls = Arc<Mutex<Vec<(u16, u8, Vec<u8>)>>>;

    fn g915() -> (HidppDevice, Calls) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let log = calls.clone();
        let fake = FakeDevice::new(move |request| {
            let (index, function, p) = (request[2] as usize, request[3] >> 4, &request[4..]);
            let id = FEATURES.get(index).copied().unwrap();
            if id == feature::ROOT && function == 1 {
                return vec![reply(request, &[4, 2, request[6]])];
            }
            if id == feature::ROOT {
                let wanted = u16::from_be_bytes([p[0], p[1]]);
                return vec![reply(request, &[FEATURES.iter().position(|&f| f == wanted).unwrap_or(0) as u8])];
            }
            let used = p.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
            log.lock().unwrap().push((id, function, p[..used].to_vec()));
            let payload: Vec<u8> = match (id, function) {
                (feature::MKEYS, 0) => vec![3],
                (feature::ONBOARD_PROFILES, 2) => vec![1],
                (feature::ONBOARD_PROFILES, 4) => vec![1, 1],
                (feature::ONBOARD_PROFILES, 5) => {
                    let sector = u16::from_be_bytes([p[0], p[1]]);
                    let offset = u16::from_be_bytes([p[2], p[3]]) as usize;
                    let mut data = vec![0xFFu8; 255];
                    match sector {
                        // Never written: blank.
                        0 => {}
                        0x0100 => {
                            data[..16].copy_from_slice(&[1, 1, 1, 0xFF, 1, 2, 1, 0xFF, 1, 3, 1, 0xFF, 0xFF, 0xFF, 0, 0])
                        }
                        _ => {
                            for i in 0..8 {
                                data[32 + 4 * i..36 + 4 * i].copy_from_slice(&[0x80, 0x01, 0x00, i as u8 + 1]);
                            }
                            data[208..219].copy_from_slice(&[0x03, 0, 0, 0, 0, 0x13, 0x60, 0x64, 0, 0, 0]);
                            data[219..230].copy_from_slice(&[0x04, 0, 0, 0, 0, 0, 0, 0x92, 1, 0x64, 0x13]);
                        }
                    }
                    data[offset..offset + 16].to_vec()
                }
                _ => vec![],
            };
            vec![reply(request, &payload)]
        });
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        (dev, calls)
    }

    fn info() -> GKeysInfo {
        GKeysInfo { g_keys: 5, m_keys: 3, mr: true }
    }

    fn event(feature: u16, bytes: &[u8]) -> Event {
        let mut data = [0u8; 16];
        data[..bytes.len()].copy_from_slice(bytes);
        Event { feature, event: 0, data }
    }

    #[test]
    fn the_g_keys_count_comes_from_their_lights_and_the_m_keys_from_0x8020() {
        let (mut dev, _) = g915();
        let lighting = Lighting { keys: vec![1, 2, 180, 181, 182, 183, 184, 210], ..Lighting::default() };
        let features = [feature::GKEY, feature::MKEYS, feature::MR];
        assert_eq!(GKeysInfo::read(&mut dev, &features, Some(&lighting)).unwrap(), Some(info()));
        assert_eq!(GKeysInfo::read(&mut dev, &[feature::MKEYS], Some(&lighting)).unwrap(), None);
        assert_eq!(GKeysInfo::read(&mut dev, &features, None).unwrap(), None);
    }

    #[test]
    fn g_keys_run_the_macros_of_the_set_the_m_keys_pick() {
        let (mut dev, calls) = g915();
        dev.grant(Access::Host);
        let mut keys = GKeys::start(&mut dev, info()).unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            vec![(feature::GKEY, 2, vec![1]), (feature::MKEYS, 1, vec![1])],
            "the keys tell PeriHub, M1 lights up"
        );
        let settings = GKeySettings { enabled: true, banks: vec![vec![0x6E, 0, 0x73], vec![0x68]], mr: 0x69 };
        // G1 pressed, held while G3 is pressed, both released: two macros, one press each.
        let run = keys
            .on_events(
                &mut dev,
                &[event(feature::GKEY, &[0x01]), event(feature::GKEY, &[0x05]), event(feature::GKEY, &[0])],
                &settings,
            )
            .unwrap();
        assert_eq!(run, vec![0x6E, 0x73]);
        // G2 has no macro: counted, nothing runs.
        assert!(keys.on_events(&mut dev, &[event(feature::GKEY, &[0x02])], &settings).unwrap().is_empty());
        assert_eq!(keys.status().last.as_deref(), Some("G2 (M1)"));
        // M2 picks the second set and lights up; G1 then runs its macro there.
        calls.lock().unwrap().clear();
        let run = keys
            .on_events(
                &mut dev,
                &[event(feature::MKEYS, &[0x02]), event(feature::MKEYS, &[0]), event(feature::GKEY, &[0x01])],
                &settings,
            )
            .unwrap();
        assert_eq!(run, vec![0x68]);
        assert_eq!(*calls.lock().unwrap(), vec![(feature::MKEYS, 1, vec![2])]);
        assert_eq!(keys.status().bank, 2);
        // MR runs its own macro, once per press.
        let mr = [event(feature::MR, &[1]), event(feature::MR, &[1]), event(feature::MR, &[0])];
        assert_eq!(keys.on_events(&mut dev, &mr, &settings).unwrap(), vec![0x69]);
        assert_eq!(keys.status().presses, 6);
        // Stopped: the keys do what they did before.
        calls.lock().unwrap().clear();
        GKeys::stop(&mut dev).unwrap();
        assert_eq!(*calls.lock().unwrap(), vec![(feature::GKEY, 2, Vec::<u8>::new())]);
    }

    #[test]
    fn a_read_only_keyboard_gets_none_of_it() {
        let (mut dev, calls) = g915();
        assert!(GKeys::start(&mut dev, info()).is_err());
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn settings_only_name_software_macros_and_keys_the_keyboard_has() {
        let ok = GKeySettings { enabled: true, banks: vec![vec![0x6E; 5]; 3], mr: 0 };
        assert!(ok.validate(&info()).is_ok());
        let too_many = GKeySettings { banks: vec![vec![0; 6]], ..ok.clone() };
        assert!(too_many.validate(&info()).is_err());
        let not_a_macro = GKeySettings { mr: 0x04, ..ok };
        assert!(not_a_macro.validate(&info()).is_err());
    }

    #[test]
    fn the_keyboard_memory_is_read_with_reads_only() {
        let (mut dev, calls) = g915();
        let info = OnboardInfo {
            memory_model: 1,
            profile_format: 4,
            macro_format: 1,
            profile_count: 3,
            rom_profile_count: 3,
            button_count: 8,
            sector_count: 16,
            sector_size: 255,
            has_gshift: true,
            has_dpi_shift: false,
        };
        let memory = KeyboardMemory::read(&mut dev, &info).unwrap();
        assert_eq!(memory.mode, 1);
        assert_eq!(memory.active, "01 01");
        assert!(memory.factory_list);
        assert_eq!(memory.list, vec!["0101 on", "0102 on", "0103 on"]);
        let profile = memory.profile.unwrap();
        assert_eq!(profile.sector, 0x0101);
        assert_eq!(profile.buttons.len(), 8);
        assert_eq!(profile.buttons[4], "80 01 00 05");
        assert_eq!(profile.leds[1], "04 00 00 00 00 00 00 92 01 64 13");
        let sent = calls.lock().unwrap();
        assert!(sent.iter().all(|(f, function, p)| crate::hidpp::is_read_call(*f, *function, p)), "{sent:?}");
    }
}
