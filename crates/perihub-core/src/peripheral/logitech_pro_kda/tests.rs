//! A PRO K/DA as docs/protocols/logitech-pro-kda.md describes it: its feature table as it reported it in issue #40,
//! its two lighting zones, and the per-key lighting of OpenRGB's G PRO (no numpad, no media keys).

use std::sync::{Arc, Mutex};

use super::super::fake::FakeHid;
use super::super::task::{PeripheralTask, start_for_replay, start_for_test};
use super::super::{find, opened_on_linux};
use super::*;

const COMMANDS: &[Command] = PRO_KDA_COMMANDS;
const RATE: u8 = PRO_KDA.rate;
const PER_KEY: u8 = PRO_KDA.per_key;
const LEDS: u8 = PRO_KDA.leds;

/// The feature table, by index, as the keyboard reported it (issue #40).
const TABLE: [(u16, u8, u8); 18] = [
    (0x0000, 0, 0),
    (0x0001, 0x00, 1),
    (0x0003, 0x00, 2),
    (0x4522, 0x00, 0),
    (0x0005, 0x00, 0),
    (0x1E00, 0x40, 0),
    (0x4540, 0x00, 0),
    (0x1EB0, 0x60, 0),
    (0x8060, 0x00, 0),
    (0x00C2, 0x00, 0),
    (0x1801, 0x60, 0),
    (0x1802, 0x60, 0),
    (0x8080, 0x00, 2),
    (0x8070, 0x00, 5),
    (0x1821, 0x00, 0),
    (0x1BC0, 0x00, 0),
    (0x1806, 0x60, 0),
    (0x40A2, 0x00, 0),
];

/// Zone 0, the keys: off, fixed colour, breathing, colour cycle, wave, starlight. Zone 1, the logo: the first four.
const KEYS_EFFECTS: [u16; 6] = [0x00, 0x01, 0x0A, 0x03, 0x04, 0x05];
const LOGO_EFFECTS: [u16; 4] = [0x00, 0x01, 0x0A, 0x03];

struct State {
    /// Where each feature is: the table above, unless a test moves one.
    table: Vec<(u16, u8, u8)>,
    ext_caps: u16,
    /// Per zone, in RAM and in the memory: effect index and ten parameters.
    ram: [(u8, [u8; 10]); 2],
    saved: [(u8, [u8; 10]); 2],
    startup: u8,
    rate: u8,
    fn_swap: u8,
    /// The colours per key, by key type and id.
    colors: Vec<(u16, u8, Rgb)>,
    commits: u32,
    keys_off: Vec<u8>,
    /// Reads the keyboard answers with HW_ERROR (4), as feature id and function: 0x8070 function 14 on a K/DA is
    /// one for persistence 1 (see `fail_saved`).
    fail: Vec<(u16, u8)>,
    /// 0x8070 function 14 with persistence 1 (the saved effect) answers HW_ERROR, as on the K/DA of issue #40.
    fail_saved: bool,
    /// Every request, whole.
    sent: Vec<Vec<u8>>,
}

type Shared = Arc<Mutex<State>>;

fn keys() -> Vec<(u16, u8, Rgb)> {
    let mut keys: Vec<(u16, u8, Rgb)> = (0x04..=0x1D).map(|u| (0x0001, u, Rgb::new(u, 0, 0))).collect();
    keys.extend([0xE0, 0xE1].map(|u| (0x0001, u, Rgb::WHITE)));
    keys.push((0x0010, 1, Rgb::WHITE));
    keys.extend((1..=4).map(|i| (0x0040, i, Rgb::WHITE)));
    keys
}

fn state() -> Shared {
    let mut fixed_red = [0u8; 10];
    fixed_red[0] = 0xFF;
    // Breathing, green, 4000 ms.
    let mut breathing = [0u8; 10];
    breathing[1] = 0xFF;
    breathing[3..5].copy_from_slice(&4000u16.to_be_bytes());
    Arc::new(Mutex::new(State {
        table: TABLE.to_vec(),
        ext_caps: 0x0001,
        ram: [(1, fixed_red), (2, breathing)],
        saved: [(1, fixed_red), (2, breathing)],
        startup: 1,
        rate: 1,
        fn_swap: 0,
        colors: keys(),
        commits: 0,
        keys_off: Vec::new(),
        fail: Vec::new(),
        fail_saved: false,
        sent: Vec::new(),
    }))
}

fn long(request: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; REPORT];
    r[..4].copy_from_slice(&[LONG, DEVICE, request[2], request[3]]);
    r[4..4 + payload.len()].copy_from_slice(payload);
    r
}

fn error(request: &[u8], code: u8) -> Vec<u8> {
    let mut r = vec![0u8; REPORT];
    r[..6].copy_from_slice(&[LONG, DEVICE, ERROR, request[2], request[3], code]);
    r
}

fn answer(s: &mut State, r: &[u8]) -> Vec<Vec<u8>> {
    s.sent.push(r.to_vec());
    if r[1] != DEVICE || !matches!(r[0], LONG | VERY_LONG) {
        return Vec::new();
    }
    let feature = s.table.get(r[2] as usize).map(|t| t.0);
    let (function, p) = (r[3] >> 4, &r[4..]);
    if feature.is_some_and(|id| s.fail.contains(&(id, function)))
        || (s.fail_saved && feature == Some(0x8070) && function == 14 && p[1] == 1)
    {
        return vec![error(r, 4)];
    }
    let reply = match (feature, function) {
        (Some(0x0000), 0) => {
            let id = u16::from_be_bytes([p[0], p[1]]);
            match s.table.iter().position(|t| t.0 == id) {
                Some(i) => vec![i as u8, s.table[i].1, s.table[i].2],
                None => vec![0, 0, 0],
            }
        }
        (Some(0x0000), 1) => vec![4, 2, p[2]],
        (Some(0x0001), 0) => vec![s.table.len() as u8 - 1],
        (Some(0x0001), 1) => {
            let (id, flags, version) = s.table[p[0] as usize];
            vec![(id >> 8) as u8, id as u8, flags, version]
        }
        (Some(0x0003), 1) => match p[0] {
            0 => vec![0, b'U', b'1', b' ', 0x13, 0x04, 0x00, 0x19],
            1 => vec![1, b'B', b'O', b'T', 0x14, 0x00, 0xC4, 0xB1],
            _ => return vec![error(r, 2)],
        },
        (Some(0x0005), 0) => vec![8],
        (Some(0x0005), 1) => b"PRO K/DA"[p[0] as usize..].to_vec(),
        (Some(0x4522), 0) => vec![16],
        (Some(0x4522), 1) => {
            s.keys_off.extend(p.iter().take_while(|&&u| u != 0));
            vec![]
        }
        (Some(0x4522), 2) => {
            s.keys_off.retain(|u| !p.iter().take_while(|&&k| k != 0).any(|k| k == u));
            vec![]
        }
        (Some(0x4522), 3) => {
            s.keys_off.clear();
            vec![]
        }
        (Some(0x4540), 0) => vec![1],
        (Some(0x8060), 0) => vec![0x8B],
        (Some(0x8060), 1) => vec![s.rate],
        (Some(0x8060), 2) if [1, 2, 4, 8].contains(&p[0]) => {
            s.rate = p[0];
            vec![]
        }
        (Some(0x8060), 2) => return vec![error(r, 2)],
        (Some(0x8070), 0) => vec![2, 0x00, 0x01, (s.ext_caps >> 8) as u8, s.ext_caps as u8],
        (Some(0x8070), 1) => match p[0] {
            0 => vec![0, 0, 1, KEYS_EFFECTS.len() as u8, 0],
            1 => vec![1, 0, 2, LOGO_EFFECTS.len() as u8, 0],
            _ => return vec![error(r, 2)],
        },
        (Some(0x8070), 2) => {
            let list: &[u16] = if p[0] == 0 { &KEYS_EFFECTS } else { &LOGO_EFFECTS };
            let Some(&id) = list.get(p[1] as usize) else { return vec![error(r, 2)] };
            vec![p[0], p[1], 0, id as u8, 0, 0, 0x13, 0x88]
        }
        (Some(0x8070), 3) => {
            let count = if p[0] == 0 { KEYS_EFFECTS.len() } else { LOGO_EFFECTS.len() };
            if p[0] > 1 || p[1] as usize >= count || p[12] > 2 {
                return vec![error(r, 2)];
            }
            let effect = (p[1], p[2..12].try_into().unwrap());
            if p[12] < 2 {
                s.ram[p[0] as usize] = effect;
            }
            if p[12] > 0 {
                s.saved[p[0] as usize] = effect;
            }
            vec![]
        }
        (Some(0x8070), 4) if p[..2] == [0, 1] => vec![0, 1, s.startup],
        (Some(0x8070), 5) if p[..2] == [0, 1] => {
            s.startup = p[2];
            vec![]
        }
        (Some(0x8070), 14) if p[0] < 2 => {
            let (index, params) = if p[1] == 0 { s.ram[p[0] as usize] } else { s.saved[p[0] as usize] };
            [&[p[0], index][..], &params].concat()
        }
        (Some(0x8080), 0) => vec![0x00, 0x51, 0, 0, 3, 0, 33],
        (Some(0x8080), 1) => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            let n = s.colors.iter().filter(|c| c.0 == kind).count() as u16;
            n.to_be_bytes().to_vec()
        }
        (Some(0x8080), 2) => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            let start = u16::from_be_bytes([p[2], p[3]]) as usize;
            let mut reply = vec![0u8; VERY_LONG_REPORT];
            reply[..8].copy_from_slice(&[VERY_LONG, DEVICE, r[2], r[3], p[0], p[1], p[2], p[3]]);
            for (i, (_, id, c)) in s.colors.iter().filter(|c| c.0 == kind).skip(start).take(14).enumerate() {
                reply[8 + 4 * i] = *id;
                reply[9 + 4 * i..12 + 4 * i].copy_from_slice(&c.to_bytes());
            }
            return vec![reply];
        }
        (Some(0x8080), 3) if r[0] == VERY_LONG => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            let count = u16::from_be_bytes([p[2], p[3]]) as usize;
            for e in p[4..4 + 4 * count].chunks(4) {
                if let Some(c) = s.colors.iter_mut().find(|c| c.0 == kind && c.1 == e[0]) {
                    c.2 = Rgb::from_bytes(&e[1..4]);
                }
            }
            // Answered with a long report, on the long collection (OpenRGB).
            vec![]
        }
        (Some(0x8080), 5) => {
            s.commits += 1;
            vec![]
        }
        (Some(0x40A2), 0) => vec![s.fn_swap, 0],
        (Some(0x40A2), 1) if p[0] <= 1 => {
            s.fn_swap = p[0];
            vec![s.fn_swap, 0]
        }
        _ => return vec![error(r, 7)],
    };
    vec![long(r, &reply)]
}

fn fake(state: &Shared) -> FakeHid {
    let shared = state.clone();
    let hid = FakeHid::new(move |r| answer(&mut shared.lock().unwrap(), r));
    hid.0.lock().unwrap().numbered_output = true;
    hid
}

fn temp(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("perihub-test-pro-kda-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn start(state: &Shared, name: &str, changes: bool) -> PeripheralTask {
    let model = find(0x046D, 0xC339).unwrap();
    start_for_test(Box::new(fake(state)), model, 0xC339, changes, temp(name)).unwrap()
}

/// What each request is, by the list of commands; panics on one that is not in it.
fn effect_of(request: &[u8]) -> Effect {
    COMMANDS.iter().find(|c| request.starts_with(c.prefix)).map(|c| c.effect).expect("a listed command")
}

fn changes_sent(state: &Shared, from: usize) -> Vec<Vec<u8>> {
    state.lock().unwrap().sent[from..].iter().filter(|r| effect_of(r) != Effect::Read).cloned().collect()
}

fn sent_count(state: &Shared) -> usize {
    state.lock().unwrap().sent.len()
}

#[test]
fn everything_is_read_as_documented_with_reads_only() {
    let s = state();
    let task = start(&s, "read", true);
    let info = &task.info;
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Logitech", "PRO K/DA"));
    assert_eq!(info.problem, None, "{:?}", info.details);
    assert!(info.editable && info.readable && info.can_save && !info.save_partial);
    assert_eq!(info.firmware.as_deref(), Some("U1 13.04.0019, BOT 14.00.c4b1"));
    let settings = &info.settings;
    assert_eq!(settings.polling_hz, Some(1000));
    assert_eq!(info.limits.polling_hz, [1000, 500, 250, 125]);
    assert_eq!(settings.options.get(FN_SWAP_ID), Some(&0));
    assert_eq!(settings.options.get(STARTUP_ID), Some(&1));
    assert_eq!(settings.options.get("keys-period"), Some(&DEFAULT_PERIOD));
    assert_eq!(settings.options.get("logo-period"), Some(&4000));
    // The keys list starlight: its sky is a setting (black until one is read); the logo has no starlight.
    assert_eq!(settings.options.get("keys-sky"), Some(&0));
    assert!(!settings.options.contains_key("logo-sky"));
    let sky = info.limits.options.iter().find(|c| c.id == "keys-sky").unwrap();
    assert_eq!(sky.values.len(), SKIES.len());
    assert_eq!(settings.leds[0], Led { mode: FIXED, brightness: None, color: Rgb::new(0xFF, 0, 0) });
    assert_eq!(settings.leds[1], Led { mode: BREATHING, brightness: None, color: Rgb::new(0, 0xFF, 0) });
    let names: Vec<_> = info.limits.leds.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Keys", "Logo"]);
    let modes: Vec<u8> = info.limits.leds[0].modes.iter().map(|m| m.0).collect();
    // No direction bit: the "Raptor" set, horizontal, vertical, centre out.
    assert_eq!(modes, [OFF, FIXED, BREATHING, CYCLE, WAVE, WAVE + 1, WAVE + 2, WAVE + 3, STARLIGHT, PER_KEY_MODE]);
    let logo: Vec<u8> = info.limits.leds[1].modes.iter().map(|m| m.0).collect();
    assert_eq!(logo, [OFF, FIXED, BREATHING, CYCLE]);
    // 28 keys and 4 indicators; the logo has a zone of its own and is left out.
    assert_eq!(settings.key_colors.len(), 32);
    assert_eq!(settings.key_colors[0], Rgb::new(4, 0, 0));
    let limits = info.limits.key_colors.as_ref().unwrap();
    assert_eq!(limits.keys[0], Some(KeyAction::Key { usage: 0x04 }));
    assert_eq!(limits.keys[26], Some(KeyAction::Modifier { bit: 0x01 }));
    assert_eq!(limits.keys[28], None, "an indicator");
    let details = &info.details;
    let detail = |label: &str| details.iter().find(|(l, _)| l == label).map(|(_, v)| v.clone()).unwrap();
    assert_eq!(detail("Name"), "PRO K/DA");
    assert_eq!(detail("Polling interval (0x8060)"), "1 ms (1000 Hz)");
    assert!(detail("Saved in the keyboard").contains("Keys: Fixed colour, #ff0000"), "{details:?}");
    assert!(detail("Game mode").contains("up to 16 keys"));
    assert!(detail("Layout").starts_with("code 1"));
    let features = detail("Features");
    assert!(
        features.contains("1bc0 v0 report HID usage") && features.contains("1821 v0 (no public name)"),
        "{features}"
    );
    assert!(features.contains("00c2 v0 DFU control, signed"), "{features}");
    assert_eq!(info.blind.iter().map(|b| b.id).collect::<Vec<_>>(), [GAME_OFF, GAME_ON, GAME_RESET]);
    // Only reads, of listed commands, and never the features PeriHub does not use.
    let sent = s.lock().unwrap().sent.clone();
    assert!(sent.iter().all(|r| effect_of(r) == Effect::Read));
    for r in &sent {
        assert!([0x00, 0x01, 0x02, 0x03, 0x04, 0x06, 0x08, 0x0C, 0x0D, 0x11].contains(&r[2]), "{r:02x?}");
    }
}

#[test]
fn a_read_only_connection_stays_read_only() {
    let s = state();
    let mut task = start(&s, "read-only", false);
    assert!(!task.info.editable);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].color = Rgb::new(0, 0, 0xFF);
    assert!(task.change(&wanted, false, None).is_err());
    assert!(task.change(&wanted, true, None).is_err());
    assert!(task.set_blind(GAME_RESET, &BlindValue::Choice(GAME_RESET_VALUE.into())).is_err());
    assert!(changes_sent(&s, 0).is_empty());
    // Read-only mode refuses them on a connection that may change things, too.
    let mut task = start(&s, "read-only-mode", true);
    let _on = crate::writes::test::read_only_mode();
    assert!(task.change(&wanted, false, None).is_err());
    assert!(changes_sent(&s, 0).is_empty());
}

#[test]
fn an_effect_is_applied_for_the_session_read_back_and_undone() {
    let s = state();
    let mut task = start(&s, "apply", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = WAVE + 1;
    wanted.options.insert("keys-period".into(), 8000);
    let from = sent_count(&s);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings, wanted);
    let changes = changes_sent(&s, from);
    assert_eq!(changes.len(), 1, "{changes:02x?}");
    let c = &changes[0];
    // Zone 0, effect index 4 (the wave), period 8000 ms split as Logitech's table says, direction 1, intensity 100,
    // persistence 0.
    assert_eq!(&c[..6], [LONG, DEVICE, LEDS, f(3), 0, 4]);
    assert_eq!(&c[6..16], [0, 0, 0, 0, 0, 0, 0x40, 1, 100, 0x1F]);
    assert_eq!(c[16], 0);
    assert_eq!(s.lock().unwrap().saved[0].0, 1, "nothing saved");
    let info = task.undo_last_change().unwrap();
    assert_eq!(info.settings.leds[0], Led { mode: FIXED, brightness: None, color: Rgb::new(0xFF, 0, 0) });
    let (index, params) = s.lock().unwrap().ram[0];
    assert_eq!((index, params[..4].to_vec()), (1, vec![0xFF, 0, 0, 0]));
}

#[test]
fn a_save_stores_both_zones_and_reads_them_back_from_the_memory() {
    let s = state();
    let mut task = start(&s, "save", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[1] = Led { mode: FIXED, brightness: None, color: Rgb::new(0, 0, 0xFF) };
    let from = sent_count(&s);
    task.change(&wanted, true, None).unwrap();
    let changes = changes_sent(&s, from);
    let persistence: Vec<(u8, u8)> = changes.iter().map(|c| (c[4], c[16])).collect();
    // The logo in RAM, then both zones saved.
    assert_eq!(persistence, [(1, 0), (0, 1), (1, 1)]);
    assert_eq!(s.lock().unwrap().saved[1].1[..3], [0, 0, 0xFF]);
    task.keep_changes();
    // The startup effect is stored at once: only with Save to memory.
    let mut wanted = task.info.settings.clone();
    wanted.options.insert(STARTUP_ID.into(), 2);
    let from = sent_count(&s);
    let refused = task.change(&wanted, false, None).unwrap_err().to_string();
    assert!(refused.contains("Save to memory"), "{refused}");
    assert!(changes_sent(&s, from).is_empty());
    task.change(&wanted, true, None).unwrap();
    assert_eq!(s.lock().unwrap().startup, 2);
    assert!(changes_sent(&s, from).iter().any(|c| c[..7] == [LONG, DEVICE, LEDS, f(5), 0, 1, 2]));
}

#[test]
fn colours_per_key_go_out_as_very_long_reports_then_the_logo_effect() {
    let s = state();
    let mut task = start(&s, "per-key", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    wanted.key_colors[0] = Rgb::new(0, 0, 0xFF);
    let from = sent_count(&s);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.leds[0].mode, PER_KEY_MODE);
    assert_eq!(info.settings.key_colors[0], Rgb::new(0, 0, 0xFF));
    let changes = changes_sent(&s, from);
    let shape: Vec<(u8, u8, u8)> = changes.iter().map(|c| (c[0], c[2], c[3])).collect();
    // The keys' effect stopped, 28 keys in frames of 14, the 4 indicators, the commit, then the logo's effect again.
    assert_eq!(
        shape,
        [
            (LONG, LEDS, f(3)),
            (VERY_LONG, PER_KEY, f(3)),
            (VERY_LONG, PER_KEY, f(3)),
            (VERY_LONG, PER_KEY, f(3)),
            (LONG, PER_KEY, f(5)),
            (LONG, LEDS, f(3))
        ]
    );
    // Zone 0, effect index 0 (off), no parameters, for the session (persistence 0): the whole request.
    let mut stop = vec![0u8; REPORT];
    stop[..4].copy_from_slice(&[LONG, DEVICE, LEDS, f(3)]);
    assert_eq!(changes[0], stop);
    assert_eq!([changes[1][7], changes[2][7], changes[3][7]], [14, 14, 4]);
    // Zone 1, its breathing (index 2), green, 4000 ms, for the session.
    assert_eq!((changes[5][4], changes[5][5], changes[5][7], changes[5][16]), (1, 2, 0xFF, 0));
    assert!(changes[1..4].iter().all(|c| c.len() == VERY_LONG_REPORT));
    assert_eq!(&changes[1][4..12], [0x00, 0x01, 0x00, 14, 0x04, 0, 0, 0xFF]);
    assert_eq!(&changes[3][4..8], [0x00, 0x40, 0x00, 4]);
    assert_eq!(s.lock().unwrap().ram[0], (0, [0; 10]), "the keys play no effect");
    assert_eq!(s.lock().unwrap().commits, 1);
    // Not stored: a save is refused, and the change undone.
    assert!(task.change(&task.info.settings.clone(), true, None).is_err());
    // Back to an effect on the keys.
    task.keep_changes();
    let mut wanted = task.info.settings.clone();
    wanted.leds[0] = Led { mode: FIXED, brightness: None, color: Rgb::WHITE };
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.leds[0].mode, FIXED);
}

#[test]
fn an_invalid_interval_does_not_turn_into_a_polling_rate() {
    let s = state();
    s.lock().unwrap().rate = 0;
    let task = start(&s, "bad-rate", true);
    assert!(task.info.problem.as_deref().unwrap().contains("0 ms"));
    assert!(!task.info.editable);
    assert_eq!(task.info.settings.polling_hz, None);
    assert!(!task.info.details.iter().any(|(label, _)| label.starts_with("Polling interval")));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn polling_rate_and_fn_inversion_are_changed_and_read_back() {
    let s = state();
    let mut task = start(&s, "rate", true);
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(250);
    wanted.options.insert(FN_SWAP_ID.into(), 1);
    let from = sent_count(&s);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!((info.settings.polling_hz, info.settings.options[FN_SWAP_ID]), (Some(250), 1));
    assert!(info.details.contains(&("Polling interval (0x8060)".into(), "4 ms (250 Hz)".into())));
    let changes: Vec<Vec<u8>> = changes_sent(&s, from).iter().map(|c| c[2..5].to_vec()).collect();
    assert_eq!(changes, [vec![RATE, f(2), 4], vec![FN_SWAP, f(1), 1]]);
    // A rate the keyboard does not list is refused before anything is sent.
    let mut wanted = info.settings.clone();
    wanted.polling_hz = Some(333);
    let from = sent_count(&s);
    assert!(task.change(&wanted, false, None).is_err());
    assert!(changes_sent(&s, from).is_empty());
}

#[test]
fn game_mode_keys_are_sent_one_at_a_time() {
    let s = state();
    let mut task = start(&s, "game", true);
    task.set_blind(GAME_OFF, &BlindValue::Choice("A".into())).unwrap();
    task.set_blind(GAME_OFF, &BlindValue::Choice("Left Alt".into())).unwrap();
    assert_eq!(s.lock().unwrap().keys_off, [0x04, 0xE2]);
    task.set_blind(GAME_ON, &BlindValue::Choice("A".into())).unwrap();
    assert_eq!(s.lock().unwrap().keys_off, [0xE2]);
    task.set_blind(GAME_RESET, &BlindValue::Choice(GAME_RESET_VALUE.into())).unwrap();
    assert!(s.lock().unwrap().keys_off.is_empty());
    // The Windows key is not offered: game mode keeps it off.
    assert!(task.set_blind(GAME_ON, &BlindValue::Choice("Left Windows".into())).is_err());
    assert!(GAME_KEYS.iter().all(|(u, _)| ![0xE3, 0xE7, 0x65].contains(u)));
}

#[test]
fn a_feature_at_another_index_leaves_the_keyboard_read_only() {
    let s = state();
    {
        let mut st = s.lock().unwrap();
        let moved = st.table.remove(13);
        st.table.push(moved);
    }
    let mut task = start(&s, "moved", true);
    let problem = task.info.problem.clone().unwrap();
    assert!(problem.contains("colour LED effects (8070) at index 11"), "{problem}");
    assert!(!task.info.editable);
    assert!(task.change(&task.info.settings.clone(), true, None).is_err());
    assert!(changes_sent(&s, 0).is_empty());
}

#[test]
fn an_effect_the_zone_does_not_list_is_refused() {
    let s = state();
    s.lock().unwrap().ram[1].0 = 9;
    let task = start(&s, "bad-effect", true);
    assert!(task.info.problem.as_deref().unwrap().contains("Logo plays effect 9"), "{:?}", task.info.problem);
    assert!(!task.info.editable);
}

#[test]
fn without_a_readable_effect_nothing_of_the_lighting_is_changed() {
    let s = state();
    s.lock().unwrap().ext_caps = 0;
    let task = start(&s, "no-read", true);
    assert!(task.info.settings.leds.is_empty() && !task.info.can_save);
    assert!(task.info.limits.key_colors.is_none(), "no way to show them without the keys' effect");
}

#[test]
fn very_long_reports_go_through_the_second_collection_on_windows() {
    let s = state();
    let main = fake(&s);
    let second = fake(&s);
    let model = find(0x046D, 0xC339).unwrap();
    let mut task =
        start_for_replay(Box::new(main.clone()), Some(Box::new(second.clone())), model, 0xC339, temp("second"))
            .unwrap();
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    task.change(&wanted, false, None).unwrap();
    assert!(main.sent().iter().all(|r| r[0] == LONG));
    assert!(second.sent().iter().all(|r| r[0] == VERY_LONG) && second.sent().len() == 3);
}

#[test]
fn the_keyboard_is_not_opened_on_linux() {
    let model = find(0x046D, 0xC339).unwrap();
    assert!(!opened_on_linux(model));
    assert!(is_collection(0xFF43, 0x0602, true) && is_collection(0xFF43, 0x0604, false));
    assert!(!is_collection(0xFF43, 0x0604, true) && !is_collection(0x0001, 0x0006, true));
}

#[test]
fn looks_and_parameters_follow_logitechs_table() {
    let memory = Look { mode: OFF, color: Rgb::WHITE, sky: Rgb::BLACK, period: 1234 };
    let cycle = Look { mode: CYCLE, period: 6000, ..memory };
    let p = params_of(&cycle, None);
    assert_eq!(p, [0, 0, 0, 0, 0, 0x17, 0x70, 0, 0, 0]);
    assert_eq!(look_of(0x03, &p, memory), cycle);
    // Starlight: the sky in 1–3, the stars (the zone's colour) in 4–6, and 100 in the ninth as g810-led sends it.
    let star = Look { mode: STARLIGHT, color: Rgb::new(4, 5, 6), sky: Rgb::new(1, 2, 3), ..memory };
    assert_eq!(params_of(&star, None), [1, 2, 3, 4, 5, 6, 0, 0, 100, 0]);
    assert_eq!(look_of(0x05, &params_of(&star, None), memory), star);
    // What the keyboard reported of a starlight stays, but a ninth parameter of 0 (the frozen starlight of #40).
    assert_eq!(params_of(&star, Some(&[9, 9, 9, 9, 9, 9, 7, 8, 37, 10]))[6..], [7, 8, 37, 10]);
    assert_eq!(params_of(&star, Some(&[0; 10]))[8], 100);
    // The ramp byte of a fixed colour stays as the keyboard reported it.
    let fixed = Look { mode: FIXED, color: Rgb::new(9, 9, 9), ..memory };
    assert_eq!(params_of(&fixed, Some(&[0, 0, 0, 2, 0, 0, 0, 0, 0, 0]))[3], 2);
    // An effect PeriHub does not show keeps its id, and is no mode it offers.
    assert_eq!(look_of(0x0B, &[0; 10], memory).mode, 0x8B);
}

fn detail(info: &crate::peripheral::PeripheralInfo, label: &str) -> Option<String> {
    info.details.iter().find(|(l, _)| l == label).map(|(_, v)| v.clone())
}

/// The keyboard of issue #40 answers the read of a zone's saved effect with HW_ERROR: that read is left out, and the
/// page keeps everything else, saving apart.
#[test]
fn a_saved_effect_that_cannot_be_read_only_takes_saving_away() {
    let s = state();
    s.lock().unwrap().fail_saved = true;
    let mut task = start(&s, "saved-error", true);
    let info = &task.info;
    assert_eq!(info.problem, None);
    assert!(info.editable && info.readable && !info.can_save);
    assert_eq!(info.firmware.as_deref(), Some("U1 13.04.0019, BOT 14.00.c4b1"));
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert_eq!(info.settings.options.get(FN_SWAP_ID), Some(&0));
    assert_eq!(info.settings.leds.len(), 2);
    assert_eq!(info.settings.key_colors.len(), 32);
    assert!(info.limits.key_colors.is_some());
    assert!(!info.settings.options.contains_key(STARTUP_ID), "only Save to memory sets it");
    assert_eq!(detail(info, "Saved in the keyboard"), None);
    let unread = detail(info, "Not read").expect("what was left out is shown");
    assert!(unread.contains("saved lighting") && unread.contains("hardware error (0x04)"), "{unread}");
    // Apply still works; Save to memory does not.
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].color = Rgb::new(0, 0, 0xFF);
    task.change(&wanted, false, None).unwrap();
    assert_eq!(s.lock().unwrap().ram[0].1[..3], [0, 0, 0xFF]);
    assert!(task.change(&wanted, true, None).is_err());
    // The next reading does not ask for the saved effect again.
    let from = sent_count(&s);
    task.info().unwrap();
    assert!(s.lock().unwrap().sent[from..].iter().all(|r| !(r[2] == LEDS && r[3] == f(14) && r[5] == 1)));
}

/// Any other read of an optional part that is answered with an error is that part's loss only.
#[test]
fn an_optional_read_answered_with_an_error_leaves_the_rest_of_the_page() {
    for (name, fail) in [
        ("effects", vec![(0x8070, 14)]),
        ("startup", vec![(0x8070, 4)]),
        ("fn", vec![(0x40A2, 0)]),
        ("rate", vec![(0x8060, 1)]),
        ("rates", vec![(0x8060, 0)]),
        ("layout", vec![(0x4540, 0)]),
        ("name", vec![(0x0005, 0)]),
        ("game", vec![(0x4522, 0)]),
        ("table", vec![(0x0001, 1)]),
        ("zone", vec![(0x8070, 2)]),
        ("keys", vec![(0x8080, 2)]),
    ] {
        let s = state();
        s.lock().unwrap().fail = fail;
        let task = start(&s, &format!("optional-{name}"), true);
        let info = &task.info;
        assert_eq!(info.problem, None, "{name}");
        assert!(info.editable, "{name}");
        assert_eq!(info.firmware.as_deref(), Some("U1 13.04.0019, BOT 14.00.c4b1"), "{name}");
        assert!(detail(info, "Not read").is_some() || name == "keys", "{name}: {:?}", info.details);
    }
    // The effects unread: no lighting to change, no colours per key without their effect, the rest stays.
    let s = state();
    s.lock().unwrap().fail = vec![(0x8070, 14)];
    let task = start(&s, "effects-gone", true);
    let info = &task.info;
    assert!(info.settings.leds.is_empty() && info.limits.key_colors.is_none() && !info.can_save);
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert_eq!(info.settings.options.get(FN_SWAP_ID), Some(&0));
    assert_eq!(info.blind.len(), 3);
    // A rate that is not read is not offered, the other settings are.
    let s = state();
    s.lock().unwrap().fail = vec![(0x8060, 1)];
    let task = start(&s, "no-rate", true);
    assert_eq!(task.info.settings.polling_hz, None);
    assert_eq!(task.info.settings.leds.len(), 2);
}

/// The test report of issue #40 (`fixtures/transcripts/logitech-pro-kda.json`): the keyboard answers the saved effect of
/// zone 0 with HW_ERROR. Everything else it read shows, and changes are on.
#[test]
fn the_pro_kda_of_issue_40_reads_everything_and_allows_changes() {
    let path = format!("{}/tests/fixtures/transcripts/logitech-pro-kda.json", env!("CARGO_MANIFEST_DIR"));
    let transcript = crate::replay::Transcript::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (read, _) = crate::replay::tests::replay(&transcript, "pro-kda-issue-40");
    assert_eq!(read["problem"], serde_json::Value::Null);
    assert_eq!((&read["editable"], &read["readable"], &read["can_save"]), (&true.into(), &true.into(), &false.into()));
    assert_eq!(read["firmware"], "U1 13.04.0019, BOT 14.00.c4b1");
    assert_eq!(read["settings"]["polling_hz"], 1000);
    assert_eq!(read["limits"]["polling_hz"], serde_json::json!([1000, 500, 250, 125]));
    assert_eq!(read["settings"]["options"][FN_SWAP_ID], 0);
    let zones: Vec<&str> =
        read["limits"]["leds"].as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap()).collect();
    assert_eq!(zones, ["Keys", "Logo"]);
    assert_eq!(read["settings"]["leds"][0]["mode"], OFF);
    assert!(read["limits"]["key_colors"].is_object() && !read["settings"]["key_colors"].as_array().unwrap().is_empty());
    let blind: Vec<&str> = read["blind"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(blind, [GAME_OFF, GAME_ON, GAME_RESET]);
    let detail = |label: &str| {
        read["details"].as_array().unwrap().iter().find(|d| d[0] == label).map(|d| d[1].as_str().unwrap().to_string())
    };
    assert_eq!(detail("Name").as_deref(), Some("PRO K/DA"));
    assert!(detail("Layout").is_some_and(|l| l.starts_with("code 1")));
    let unread = detail("Not read").expect("the saved effect is listed as not read");
    assert!(unread.contains("saved lighting") && unread.contains("hardware error (0x04)"), "{unread}");
}

/// Starlight (issue #40): the sky and the stars as Logitech's table places them, the ninth parameter as g810-led sends
/// it, for the session. The sky is a setting of its own; the zone's colour is the stars'.
#[test]
fn starlight_sends_its_sky_and_stars_byte_for_byte() {
    let s = state();
    let mut task = start(&s, "starlight", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0] = Led { mode: STARLIGHT, brightness: None, color: Rgb::new(0x10, 0x20, 0x30) };
    wanted.options.insert("keys-sky".into(), 7);
    let from = sent_count(&s);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings, wanted);
    let changes = changes_sent(&s, from);
    // 0x8070 set zone effect; the keys, effect index 5 (starlight); the sky (blue); the stars; parameters 7 to 10;
    // persistence 0 (for the session); the rest of the report.
    let parts: [&[u8]; 7] = [
        &[LONG, DEVICE, LEDS, f(3)],
        &[0, 5],
        &[0x00, 0x00, 0xFF],
        &[0x10, 0x20, 0x30],
        &[0, 0, 100, 0],
        &[0],
        &[0; 3],
    ];
    assert_eq!(changes, [parts.concat()]);
    assert!(detail(&info, "Saved in the keyboard").is_some_and(|d| d.contains("Keys: Fixed colour")));
    task.keep_changes();
    // The sky alone: the effect is sent again, with the same stars.
    let mut wanted = task.info.settings.clone();
    wanted.options.insert("keys-sky".into(), 9);
    let from = sent_count(&s);
    task.change(&wanted, false, None).unwrap();
    let changes = changes_sent(&s, from);
    assert_eq!(changes.len(), 1);
    assert_eq!(&changes[0][4..17], [0, 5, 0xFF, 0x00, 0x80, 0x10, 0x20, 0x30, 0, 0, 100, 0, 0]);
    // A sky that is not in the palette is refused before anything is sent.
    let mut wanted = task.info.settings.clone();
    wanted.options.insert("keys-sky".into(), 42);
    let from = sent_count(&s);
    assert!(task.change(&wanted, false, None).is_err());
    assert!(changes_sent(&s, from).is_empty());
}

/// A starlight set by something else: its sky is offered as read, and what PeriHub does not show stays.
#[test]
fn a_starlight_set_elsewhere_keeps_its_sky_and_parameters() {
    let s = state();
    s.lock().unwrap().ram[0] = (5, [0x12, 0x34, 0x56, 0xFF, 0xFF, 0xFF, 0, 0, 0x20, 0]);
    let mut task = start(&s, "starlight-read", true);
    let info = &task.info;
    assert_eq!(info.settings.leds[0], Led { mode: STARLIGHT, brightness: None, color: Rgb::WHITE });
    assert_eq!(info.settings.options.get("keys-sky"), Some(&SKY_AS_READ));
    let sky = info.limits.options.iter().find(|c| c.id == "keys-sky").unwrap();
    assert_eq!(sky.values.last().unwrap(), &(SKY_AS_READ, "#123456 (as the keyboard has it)".to_string()));
    let mut wanted = info.settings.clone();
    wanted.leds[0].color = Rgb::new(0xFF, 0, 0);
    let from = sent_count(&s);
    task.change(&wanted, false, None).unwrap();
    let changes = changes_sent(&s, from);
    assert_eq!(&changes[0][4..17], [0, 5, 0x12, 0x34, 0x56, 0xFF, 0, 0, 0, 0, 0x20, 0, 0]);
}

/// Colours per key (issue #40): the keys' effect is stopped once, when they start showing colours per key; another
/// frame does not stop it again; an effect set by something else ends them, and the next frame stops it again.
#[test]
fn the_keys_effect_is_stopped_once_before_the_colours_per_key() {
    let s = state();
    let mut task = start(&s, "per-key-stop", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    task.change(&wanted, false, None).unwrap();
    task.keep_changes();
    // Another colour: frames and the commit only, then the logo's effect again.
    let mut wanted = task.info.settings.clone();
    wanted.key_colors[1] = Rgb::new(0, 0xFF, 0);
    let from = sent_count(&s);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.leds[0].mode, PER_KEY_MODE);
    let changes = changes_sent(&s, from);
    assert!(!changes.iter().any(|c| c[2] == LEDS && c[3] == f(3) && c[4] == 0), "{changes:02x?}");
    task.keep_changes();
    // Something else sets a wave on the keys: the page shows it, not the colours per key.
    s.lock().unwrap().ram[0] = (4, [0, 0, 0, 0, 0, 0, 0x88, 0, 100, 0x13]);
    let info = task.info().unwrap();
    assert_eq!(info.settings.leds[0].mode, WAVE);
    let mut wanted = info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    let from = sent_count(&s);
    task.change(&wanted, false, None).unwrap();
    let changes = changes_sent(&s, from);
    assert_eq!(&changes[0][2..6], [LEDS, f(3), 0, 0]);
    assert_eq!(s.lock().unwrap().ram[0].0, 0);
}

/// The second test report of issue #40 (`fixtures/transcripts/logitech-pro-kda-effects.json`), made after the tester
/// tried every effect: its first reading (both zones off) and its latest (a colour cycle on the keys, a red breathing
/// on the logo) read as the keyboard answered, with no request the transcript does not have.
#[test]
fn the_second_report_of_issue_40_reads_both_of_its_readings() {
    let path = format!("{}/tests/fixtures/transcripts/logitech-pro-kda-effects.json", env!("CARGO_MANIFEST_DIR"));
    let transcript = crate::replay::Transcript::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let replay =
        crate::replay::Replay::new(&transcript, crate::replay::Classifier::Commands(COMMANDS.to_vec())).unwrap();
    let model = find(0x046D, 0xC339).unwrap();
    let short: Box<dyn super::super::Hid> = Box::new(replay.collection("short"));
    let mut task = start_for_replay(
        Box::new(replay.collection(crate::replay::MAIN)),
        Some(short),
        model,
        0xC339,
        temp("replay-effects"),
    )
    .unwrap();
    let info = task.info.clone();
    assert_eq!(info.problem, None);
    assert!(info.editable && info.readable && !info.can_save);
    assert_eq!(info.settings.leds[0].mode, OFF);
    assert_eq!(info.settings.leds[1].mode, OFF);
    assert_eq!(info.settings.key_colors.len(), 98, "as the report says: the logo has a zone of its own");
    assert_eq!(info.settings.options.get("keys-sky"), Some(&0));
    // The latest reading.
    let info = task.info().unwrap();
    assert_eq!(info.problem, None);
    assert_eq!(info.settings.leds[0], Led { mode: CYCLE, brightness: None, color: Rgb::WHITE });
    assert_eq!(info.settings.options.get("keys-period"), Some(&2000));
    assert_eq!(info.settings.leds[1], Led { mode: BREATHING, brightness: None, color: Rgb::new(0xFF, 0, 0) });
    assert_eq!(info.settings.options.get("logo-period"), Some(&992));
    assert!(replay.sent().iter().all(|(_, r)| effect_of(r) == Effect::Read));
}

#[test]
fn pro_kda_normalizes_startup_zero_to_one_so_undo_succeeds() {
    let s = state();
    s.lock().unwrap().startup = 0;
    let mut task = start(&s, "startup-zero", true);
    assert_eq!(task.info.settings.options.get(STARTUP_ID), Some(&1));
    let choice = task.info.limits.options.iter().find(|c| c.id == STARTUP_ID).unwrap();
    assert_eq!(choice.values.iter().map(|(v, _)| *v).collect::<Vec<_>>(), [1, 2]);
    let mut wanted = task.info.settings.clone();
    wanted.options.insert(STARTUP_ID.into(), 2);
    task.change(&wanted, true, None).unwrap();
    assert_eq!(s.lock().unwrap().startup, 2);
    let undone = task.undo_last_change().unwrap();
    assert_eq!(undone.settings.options.get(STARTUP_ID), Some(&1));
    assert_eq!(s.lock().unwrap().startup, 1);
}

/// The feature table of the G910 Orion Spectrum (046d:c335), by index, from issue #374.
/// Note index 0x0c is 0x00c1 (unsigned DFU control), NOT indicators.
const G910_TABLE: [(u16, u8, u8); 18] = [
    (0x0000, 0, 0),
    (0x0001, 0x00, 1),
    (0x0003, 0x00, 1),
    (0x4522, 0x00, 0),
    (0x0005, 0x00, 0),
    (0x1E00, 0x40, 0),
    (0x4540, 0x00, 0),
    (0x1EB0, 0x60, 0),
    (0x8010, 0x00, 0),
    (0x8020, 0x00, 0),
    (0x8030, 0x00, 0),
    (0x8060, 0x00, 0),
    (0x00C1, 0x00, 0),
    (0x1801, 0x60, 0),
    (0x1802, 0x60, 0),
    (0x8080, 0x00, 0),
    (0x8070, 0x00, 3),
    (0x1821, 0x00, 0),
];

struct G910State {
    table: Vec<(u16, u8, u8)>,
    ext_caps: u16,
    nv_caps: u16,
    ram: [(u8, [u8; 10]); 2],
    saved: [(u8, [u8; 10]); 2],
    startup: u8,
    rate: u8,
    colors: Vec<(u16, u8, Rgb)>,
    commits: u32,
    keys_off: Vec<u8>,
    fail_saved: bool,
    fail_playing: bool,
    sent: Vec<Vec<u8>>,
}

type G910Shared = Arc<Mutex<G910State>>;

fn g910_keys() -> Vec<(u16, u8, Rgb)> {
    let mut keys: Vec<(u16, u8, Rgb)> = (0x04..=0x13).map(|u| (0x0001, u, Rgb::new(u, 0, 0))).collect();
    // Media (0x0002), logo/badge (0x0010) and indicators (0x0040) are advertised by firmware or g810-led;
    // PeriHub must never read or write them on G910.
    keys.push((0x0002, 1, Rgb::new(0, 0, 0xFF)));
    keys.extend((1..=9).map(|g| (0x0004, g, Rgb::new(0, g, 0))));
    keys.extend([(0x0010, 1, Rgb::WHITE), (0x0010, 2, Rgb::WHITE)]);
    keys.extend((1..=5).map(|i| (0x0040, i, Rgb::WHITE)));
    keys
}

fn g910_state() -> G910Shared {
    let mut wave = [0u8; 10];
    wave[6] = 0x88;
    wave[7] = 1;
    wave[8] = 100;
    wave[9] = 0x13;
    let mut red = [0u8; 10];
    red[0] = 0xFF;
    Arc::new(Mutex::new(G910State {
        table: G910_TABLE.to_vec(),
        ext_caps: 0x0001,
        nv_caps: 0x0001,
        ram: [(4, wave), (1, red)],
        saved: [(4, wave), (1, red)],
        startup: 0,
        rate: 1,
        colors: g910_keys(),
        commits: 0,
        keys_off: Vec::new(),
        fail_saved: false,
        fail_playing: false,
        sent: Vec::new(),
    }))
}

fn g910_answer(s: &mut G910State, r: &[u8]) -> Vec<Vec<u8>> {
    s.sent.push(r.to_vec());
    if r[1] != DEVICE || !matches!(r[0], LONG | VERY_LONG) {
        return Vec::new();
    }
    let feature = s.table.get(r[2] as usize).map(|t| t.0);
    let (function, p) = (r[3] >> 4, &r[4..]);
    if feature == Some(0x8070) && function == 14 && ((s.fail_saved && p[1] == 1) || (s.fail_playing && p[1] == 0)) {
        return vec![error(r, 4)];
    }
    let reply = match (feature, function) {
        (Some(0x0000), 0) => {
            let id = u16::from_be_bytes([p[0], p[1]]);
            match s.table.iter().position(|t| t.0 == id) {
                Some(i) => vec![i as u8, s.table[i].1, s.table[i].2],
                None => vec![0, 0, 0],
            }
        }
        (Some(0x0000), 1) => vec![4, 2, p[2]],
        (Some(0x0001), 0) => vec![s.table.len() as u8 - 1],
        (Some(0x0001), 1) => {
            let (id, flags, version) = s.table[p[0] as usize];
            vec![(id >> 8) as u8, id as u8, flags, version]
        }
        (Some(0x0003), 1) => match p[0] {
            0 => vec![0, b'U', b'1', b' ', 0x06, 0x02, 0x00, 0x07],
            1 => vec![1, b'B', b'O', b'T', 0x14, 0x00, 0x00, 0x07],
            _ => return vec![error(r, 2)],
        },
        (Some(0x0005), 0) => vec![19],
        (Some(0x0005), 1) => {
            b"G910 Orion Spectrum".get(p[0] as usize..).unwrap_or(&[]).iter().copied().take(16).collect()
        }
        (Some(0x4522), 0) => vec![16],
        (Some(0x4522), 1) => {
            s.keys_off.extend(p.iter().take_while(|&&u| u != 0));
            vec![]
        }
        (Some(0x4522), 2) => {
            s.keys_off.retain(|u| !p.iter().take_while(|&&k| k != 0).any(|k| k == u));
            vec![]
        }
        (Some(0x4522), 3) => {
            s.keys_off.clear();
            vec![]
        }
        (Some(0x4540), 0) => vec![4],
        (Some(0x8060), 0) => vec![0x8B],
        (Some(0x8060), 1) => vec![s.rate],
        (Some(0x8060), 2) if [1, 2, 4, 8].contains(&p[0]) => {
            s.rate = p[0];
            vec![]
        }
        (Some(0x8070), 0) => {
            vec![2, (s.nv_caps >> 8) as u8, s.nv_caps as u8, (s.ext_caps >> 8) as u8, s.ext_caps as u8]
        }
        (Some(0x8070), 1) => match p[0] {
            0 => vec![0, 0, 1, KEYS_EFFECTS.len() as u8, 0],
            1 => vec![1, 0, 2, LOGO_EFFECTS.len() as u8, 0],
            _ => return vec![error(r, 2)],
        },
        (Some(0x8070), 2) => {
            let list: &[u16] = if p[0] == 0 { &KEYS_EFFECTS } else { &LOGO_EFFECTS };
            let Some(&id) = list.get(p[1] as usize) else { return vec![error(r, 2)] };
            vec![p[0], p[1], 0, id as u8, 0, 0, 0x13, 0x88]
        }
        (Some(0x8070), 3) => {
            let count = if p[0] == 0 { KEYS_EFFECTS.len() } else { LOGO_EFFECTS.len() };
            if p[0] > 1 || p[1] as usize >= count || p[12] > 2 {
                return vec![error(r, 2)];
            }
            let effect = (p[1], p[2..12].try_into().unwrap());
            if p[12] < 2 {
                s.ram[p[0] as usize] = effect;
            }
            if p[12] > 0 {
                s.saved[p[0] as usize] = effect;
            }
            vec![]
        }
        (Some(0x8070), 4) if p[..2] == [0, 1] => vec![0, 1, s.startup],
        (Some(0x8070), 5) if p[..2] == [0, 1] => {
            s.startup = p[2];
            vec![]
        }
        (Some(0x8070), 14) if p[0] < 2 => {
            let (index, params) = if p[1] == 0 { s.ram[p[0] as usize] } else { s.saved[p[0] as usize] };
            [&[p[0], index][..], &params].concat()
        }
        (Some(0x8080), 0) => vec![0x00, 0x57, 0, 0, 5, 0, 33],
        (Some(0x8080), 1) => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            assert!(
                matches!(kind, 0x0001 | 0x0004),
                "G910 must only query keys (0001) and G keys (0004), never {kind:04x}"
            );
            let n = s.colors.iter().filter(|c| c.0 == kind).count() as u16;
            n.to_be_bytes().to_vec()
        }
        (Some(0x8080), 2) => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            assert!(matches!(kind, 0x0001 | 0x0004), "unexpected 0x8080 read type {kind:04x}");
            let start = u16::from_be_bytes([p[2], p[3]]) as usize;
            let mut reply = vec![0u8; VERY_LONG_REPORT];
            reply[..8].copy_from_slice(&[VERY_LONG, DEVICE, r[2], r[3], p[0], p[1], p[2], p[3]]);
            for (i, (_, id, c)) in s.colors.iter().filter(|c| c.0 == kind).skip(start).take(14).enumerate() {
                reply[8 + 4 * i] = *id;
                reply[9 + 4 * i..12 + 4 * i].copy_from_slice(&c.to_bytes());
            }
            return vec![reply];
        }
        (Some(0x8080), 3) if r[0] == VERY_LONG => {
            let kind = u16::from_be_bytes([p[0], p[1]]);
            assert!(matches!(kind, 0x0001 | 0x0004), "unexpected 0x8080 write type {kind:04x}");
            let count = u16::from_be_bytes([p[2], p[3]]) as usize;
            for e in p[4..4 + 4 * count].chunks(4) {
                if let Some(c) = s.colors.iter_mut().find(|c| c.0 == kind && c.1 == e[0]) {
                    c.2 = Rgb::from_bytes(&e[1..4]);
                }
            }
            vec![]
        }
        (Some(0x8080), 5) => {
            s.commits += 1;
            vec![]
        }
        _ => return vec![error(r, 7)],
    };
    vec![long(r, &reply)]
}

fn g910_fake(state: &G910Shared) -> FakeHid {
    let shared = state.clone();
    let hid = FakeHid::new(move |r| g910_answer(&mut shared.lock().unwrap(), r));
    hid.0.lock().unwrap().numbered_output = true;
    hid
}

fn g910_start(state: &G910Shared, name: &str, changes: bool) -> PeripheralTask {
    let model = find(0x046D, 0xC335).unwrap();
    start_for_test(Box::new(g910_fake(state)), model, 0xC335, changes, temp(&format!("g910-{name}"))).unwrap()
}

fn g910_effect_of(request: &[u8]) -> Effect {
    G910_COMMANDS.iter().find(|c| request.starts_with(c.prefix)).map(|c| c.effect).expect("a listed G910 command")
}

fn g910_changes_sent(state: &G910Shared, from: usize) -> Vec<Vec<u8>> {
    state.lock().unwrap().sent[from..].iter().filter(|r| g910_effect_of(r) != Effect::Read).cloned().collect()
}

#[test]
fn g910_reads_issue_374_layout_and_never_touches_dfu_or_non_rgb_blocks() {
    let s = g910_state();
    let task = g910_start(&s, "read", true);
    let info = &task.info;
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Logitech", "G910 Orion Spectrum"));
    assert_eq!(info.problem, None);
    assert!(info.editable && info.readable && info.can_save && !info.save_partial);
    assert_eq!(info.firmware.as_deref(), Some("U1 06.02.0007, BOT 14.00.0007"));
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert_eq!(info.limits.polling_hz, [1000, 500, 250, 125]);
    assert!(!info.settings.options.contains_key(FN_SWAP_ID), "G910 has no 0x40a2");
    assert_eq!(info.settings.options.get(STARTUP_ID), Some(&1), "0 normalized to 1");
    assert_eq!(info.settings.leds[0].mode, WAVE + 1);
    assert_eq!(info.settings.leds[1], Led { mode: FIXED, brightness: None, color: Rgb::new(0xFF, 0, 0) });
    assert_eq!(info.settings.key_colors.len(), 16 + 9, "16 keys + 9 G keys only");
    assert!(detail(info, "Layout").is_some_and(|l| l.starts_with("code 4")));
    let features = detail(info, "Features").unwrap();
    assert!(features.contains("00c1 v0 DFU control, unsigned"), "{features}");
    assert!(features.contains("8010 v0 G keys"), "{features}");
    let sent = s.lock().unwrap().sent.clone();
    assert!(sent.iter().all(|r| g910_effect_of(r) == Effect::Read));
    // Feature indexes allowed on G910: never 0x0c (DFU), 0x0d, 0x0e (reset), 0x08..=0x0a, 0x11.
    for r in &sent {
        assert!([0x00, 0x01, 0x02, 0x03, 0x04, 0x06, 0x0B, 0x0F, 0x10].contains(&r[2]), "{r:02x?}");
    }
}

#[test]
fn g910_applies_fixed_colour_and_per_key_without_stopping_zone_effect() {
    let s = g910_state();
    let mut task = g910_start(&s, "apply", true);
    let mut wanted = task.info.settings.clone();
    wanted.leds[0] = Led { mode: FIXED, brightness: None, color: Rgb::new(0x10, 0x20, 0x30) };
    let from = s.lock().unwrap().sent.len();
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.leds[0], wanted.leds[0]);
    let changes = g910_changes_sent(&s, from);
    assert_eq!(changes.len(), 1);
    assert_eq!(&changes[0][..17], [LONG, DEVICE, 0x10, f(3), 0, 1, 0x10, 0x20, 0x30, 0, 0, 0, 0, 0, 0, 0, 0]);
    task.keep_changes();

    // Per-key colours go directly to 0x0f (keys + G keys + commit) without stopping zone 0 or resending zone 1.
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    wanted.key_colors[0] = Rgb::new(0, 0xFF, 0);
    let from = s.lock().unwrap().sent.len();
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.leds[0].mode, PER_KEY_MODE);
    let changes = g910_changes_sent(&s, from);
    let shape: Vec<(u8, u8, u8)> = changes.iter().map(|c| (c[0], c[2], c[3])).collect();
    assert_eq!(shape, [(VERY_LONG, 0x0F, f(3)), (VERY_LONG, 0x0F, f(3)), (VERY_LONG, 0x0F, f(3)), (LONG, 0x0F, f(5))]);
    assert_eq!(&changes[0][4..12], [0x00, 0x01, 0x00, 14, 0x04, 0, 0xFF, 0]);
    assert_eq!(&changes[2][4..8], [0x00, 0x04, 0x00, 9]);
    assert_eq!(s.lock().unwrap().commits, 1);
    // Read-back stays PER_KEY_MODE while zone 0 keeps reporting the same fixed colour.
    let info = task.info().unwrap();
    assert_eq!(info.settings.leds[0].mode, PER_KEY_MODE);
    // If something else changes zone 0, PER_KEY_MODE clears.
    s.lock().unwrap().ram[0].0 = 2;
    let info = task.info().unwrap();
    assert_eq!(info.settings.leds[0].mode, BREATHING);
}

#[test]
fn g910_saves_only_startup_when_saved_zone_effects_fail() {
    let s = g910_state();
    s.lock().unwrap().fail_saved = true;
    let mut task = g910_start(&s, "startup-alone", true);
    let info = task.info.clone();
    assert!(info.editable && info.can_save && info.save_partial);
    assert!(detail(&info, "Save to memory").unwrap().contains("saves only the startup effect"));
    // Saving a zone effect alongside or alone is refused by cannot_save.
    let mut bad = info.settings.clone();
    bad.leds[0] = Led { mode: FIXED, brightness: None, color: Rgb::WHITE };
    let err = task.change(&bad, true, None).unwrap_err().to_string();
    assert!(err.contains("only the startup effect"), "{err}");
    // Saving startup effect alone (normalized 0 -> 1, changed to 2) succeeds and undoes back to 1.
    let mut wanted = info.settings.clone();
    wanted.options.insert(STARTUP_ID.into(), 2);
    task.change(&wanted, true, None).unwrap();
    assert_eq!(s.lock().unwrap().startup, 2);
    let undone = task.undo_last_change().unwrap();
    assert_eq!(undone.settings.options.get(STARTUP_ID), Some(&1));
    assert_eq!(s.lock().unwrap().startup, 1);
}

#[test]
fn g910_falls_back_to_blind_zone_lighting_when_effects_are_unreadable() {
    let s = g910_state();
    s.lock().unwrap().ext_caps = 0;
    let mut task = g910_start(&s, "blind", true);
    let blind_ids: Vec<&str> = task.info.blind.iter().map(|b| b.id).collect();
    assert_eq!(blind_ids, ["keys-color", "keys-effect", "logo-color", "logo-effect", GAME_OFF, GAME_ON, GAME_RESET]);
    assert!(task.info.settings.leds.is_empty());
    assert!(task.info.limits.key_colors.is_none());
    let from = s.lock().unwrap().sent.len();
    task.set_blind("keys-color", &BlindValue::Color(Rgb::new(0x11, 0x22, 0x33))).unwrap();
    task.set_blind("keys-effect", &BlindValue::Choice("Off".into())).unwrap();
    let changes = g910_changes_sent(&s, from);
    assert_eq!(changes.len(), 2);
    assert_eq!(&changes[0][..17], [LONG, DEVICE, 0x10, f(3), 0, 1, 0x11, 0x22, 0x33, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&changes[1][..17], [LONG, DEVICE, 0x10, f(3), 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn g910_is_closed_on_linux_and_sends_very_long_reports_on_second_collection() {
    let model = find(0x046D, 0xC335).unwrap();
    assert!(!opened_on_linux(model));
    let s = g910_state();
    let main = g910_fake(&s);
    let second = g910_fake(&s);
    let mut task =
        start_for_replay(Box::new(main.clone()), Some(Box::new(second.clone())), model, 0xC335, temp("g910-second"))
            .unwrap();
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = PER_KEY_MODE;
    task.change(&wanted, false, None).unwrap();
    assert!(main.sent().iter().all(|r| r[0] == LONG));
    assert!(second.sent().iter().all(|r| r[0] == VERY_LONG) && second.sent().len() == 3);
}

/// The test report of issue #660 (`fixtures/transcripts/logitech-g910-orion-spectrum.json`): real-hardware
/// 0x8070 reports nv_caps=0001 and ext_caps=0000, so only the startup effect can be saved (`save_partial` is true).
#[test]
fn the_g910_of_issue_660_reads_startup_alone_and_marks_save_partial() {
    let path = format!("{}/tests/fixtures/transcripts/logitech-g910-orion-spectrum.json", env!("CARGO_MANIFEST_DIR"));
    let transcript = crate::replay::Transcript::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (read, _) = crate::replay::tests::replay(&transcript, "g910-issue-660");
    assert_eq!(read["problem"], serde_json::Value::Null);
    assert_eq!(read["model"], "G910 Orion Spectrum");
    assert_eq!(read["firmware"], "U1 06.02.0007, BOT 14.00.0007");
    assert_eq!(
        (&read["editable"], &read["readable"], &read["can_save"], &read["save_partial"]),
        (&true.into(), &true.into(), &true.into(), &true.into())
    );
    assert_eq!(read["settings"]["polling_hz"], 1000);
    assert_eq!(read["limits"]["polling_hz"], serde_json::json!([1000, 500, 250, 125]));
    assert_eq!(read["settings"]["options"][STARTUP_ID], 1);
    assert_eq!(read["settings"]["leds"], serde_json::json!([]));
    assert_eq!(read["layout"]["physical"], "ansi");
    let blind: Vec<&str> = read["blind"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(blind, ["keys-color", "keys-effect", "logo-color", "logo-effect", GAME_OFF, GAME_ON, GAME_RESET]);
    let detail = |label: &str| {
        read["details"].as_array().unwrap().iter().find(|d| d[0] == label).map(|d| d[1].as_str().unwrap().to_string())
    };
    assert!(detail("Save to memory").is_some_and(|d| d.contains("saves only the startup effect")));
}
