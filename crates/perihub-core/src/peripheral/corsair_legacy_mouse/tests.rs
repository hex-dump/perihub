//! The SCIMITAR RGB, from a simulated mouse that answers the way the recording of issue #298 shows: on the first
//! interface, in report 0e, to requests sent on the control interface.

use std::sync::{Arc, Mutex};

use super::super::fake::FakeHid;
use super::super::task::{PeripheralTask, start_for_replay};
use super::super::{BlindValue, Hid, Io, find};
use super::*;

/// The identification the mouse of the recording sent (firmware 3.04, bootloader 2, 1 ms, a mouse), with its 13 zero bytes.
const IDENTIFICATION: &str =
    "0e01000001010001040302001c1b1e1b01010130c1ff40035e00010000000000000000000000000100000101000100006cdc02";

fn template() -> Vec<u8> {
    let mut a: Vec<u8> = (0..IDENTIFICATION.len() / 2)
        .map(|i| u8::from_str_radix(&IDENTIFICATION[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    a.resize(PACKET, 0);
    a
}

/// The mouse's own profile as the recording read it before iCUE changed anything.
struct Mouse {
    ident: Vec<u8>,
    in_use: u8,
    mask: u8,
    /// d0 to d5: X, Y and the colour of the light.
    stages: [(u16, u16, [u8; 3]); SETTINGS],
    /// Every request that was sent, whole.
    requests: Vec<Vec<u8>>,
    /// Where the answers go: the first interface (the recording), or the control interface (older firmware).
    on_control: bool,
    /// A byte of an answer to put right after the echo of a read of a DPI setting, other than 0.
    flag: u8,
    silent: bool,
    /// How many of the next reads get no answer (a report lost, or the mouse busy with another program).
    lose: usize,
}

type Shared = Arc<Mutex<Mouse>>;

fn mouse() -> Shared {
    Arc::new(Mutex::new(Mouse {
        ident: template(),
        in_use: 3,
        mask: 0x0F,
        stages: [
            (800, 800, [0xFF, 0, 0]),
            (400, 400, [0xFF, 0, 0]),
            (800, 800, [0xFF, 0xFF, 0xFF]),
            (1500, 1500, [0, 0xFF, 0]),
            (3000, 3000, [0xFF, 0xFF, 0]),
            (6000, 6000, [0, 0xFF, 0xFF]),
        ],
        requests: Vec::new(),
        on_control: false,
        flag: 0,
        silent: false,
        lose: 0,
    }))
}

impl Mouse {
    /// What the mouse sends back: the identification, with the bytes of the field asked for written over it.
    fn answer(&mut self, request: &[u8]) -> Option<Vec<u8>> {
        self.requests.push(request.to_vec());
        if self.silent {
            return None;
        }
        if self.lose > 0 && request[0] == GET {
            self.lose -= 1;
            return None;
        }
        match request {
            [GET, IDENT, ..] => Some(self.ident.clone()),
            [GET, MOUSE, field, PROFILE, ..] => {
                let mut a = self.ident.clone();
                a[..4].copy_from_slice(&request[..4]);
                match *field {
                    IN_USE => a[4] = self.in_use,
                    MASK => a[4] = self.mask,
                    n @ 0xD0..=0xD5 => {
                        let (x, y, [r, g, b]) = self.stages[(n - 0xD0) as usize];
                        a[4] = self.flag;
                        a[5..9].copy_from_slice(&[x.to_le_bytes(), y.to_le_bytes()].concat());
                        a[9..12].copy_from_slice(&[r, g, b]);
                    }
                    _ => return None,
                }
                Some(a)
            }
            [SET, MOUSE, n @ 0xD1..=0xD5, PROFILE, 0, xl, xh, yl, yh, r, g, b, ..] => {
                self.stages[(n - 0xD0) as usize] =
                    (u16::from_le_bytes([*xl, *xh]), u16::from_le_bytes([*yl, *yh]), [*r, *g, *b]);
                None
            }
            _ => None,
        }
    }
}

/// The control interface and the first one, wired like the recording: what is asked on the first is answered on the second.
fn wire(state: &Shared) -> (FakeHid, FakeHid) {
    let first = FakeHid::new(|_| Vec::new());
    let (to_first, state) = (first.clone(), state.clone());
    let control = FakeHid::new(move |request| {
        let (answer, on_control) = {
            let mut m = state.lock().unwrap();
            (m.answer(request), m.on_control)
        };
        match answer {
            Some(a) if on_control => vec![a],
            Some(a) => {
                to_first.0.lock().unwrap().pending.push_back(a);
                Vec::new()
            }
            None => Vec::new(),
        }
    });
    (control, first)
}

fn model() -> &'static Model {
    find(VENDOR, SCIMITAR_RGB).unwrap()
}

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("perihub-test-scimitar-{name}-{}", std::process::id()))
}

fn start(state: &Shared, name: &str) -> PeripheralTask {
    let (control, first) = wire(state);
    start_for_replay(Box::new(control), Some(Box::new(first) as Box<dyn Hid>), model(), SCIMITAR_RGB, temp(name))
        .unwrap()
}

fn writes(state: &Shared) -> Vec<Vec<u8>> {
    state.lock().unwrap().requests.iter().filter(|r| r[0] == SET).cloned().collect()
}

fn color(hex: &str) -> BlindValue {
    BlindValue::Color(Rgb::from_hex(hex).unwrap())
}

#[test]
fn the_recordings_identification_is_what_the_driver_expects() {
    let t = template();
    assert_eq!(t.len(), PACKET);
    // Firmware 3.04 is the release number of the USB device (0x0304) of the recording, 1b1c:1b1e.
    assert_eq!(Ident::parse(&t.clone().try_into().unwrap()).firmware, 0x0304);
}

#[test]
fn the_mouse_is_read_through_its_first_interface_as_the_recording_shows() {
    let state = mouse();
    let task = start(&state, "read");
    let info = &task.info;
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Corsair", "SCIMITAR RGB"));
    assert_eq!(info.problem, None);
    assert_eq!(info.firmware.as_deref(), Some("3.04"));
    assert_eq!(info.settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert_eq!(info.active_dpi, Some(3));
    assert_eq!(info.limits.dpi, Some(DpiLimits { min: 100, max: 12000, step: 100 }));
    assert!(info.limits.polling_hz.is_empty(), "the polling rate is shown, not changed");
    assert!(info.editable && info.readable && info.changes_stay && !info.can_save);
    let d = &info.details;
    assert!(d.contains(&("Bootloader".into(), "0.02".into())), "{d:?}");
    assert!(d.contains(&("Polling interval".into(), "1 ms (1000 Hz)".into())), "{d:?}");
    assert!(d.contains(&("DPI stages that are on".into(), "0, 1, 2, 3".into())), "{d:?}");
    // The rows are the mouse's own memory, which is not what iCUE shows (issue #318): the page says so.
    let (_, onboard) = d.iter().find(|(label, _)| label == "DPI settings read from").unwrap();
    assert!(onboard.starts_with("the mouse's own memory"), "{onboard}");
    assert!(d.contains(&("DPI stage 3".into(), "1500 DPI, light #00ff00, on".into())), "{d:?}");
    assert!(d.contains(&("DPI stage 5".into(), "6000 DPI, light #00ffff, off".into())), "{d:?}");
    assert!(d.contains(&("Sniper DPI".into(), "800 DPI, light #ff0000, on".into())), "{d:?}");
    // Reading only reads.
    assert!(writes(&state).is_empty());
    let kinds: Vec<_> = state.lock().unwrap().requests.iter().map(|r| r[..4].to_vec()).collect();
    assert_eq!(kinds[0][..2], [GET, IDENT]);
    assert_eq!(kinds.len(), 9, "the identification, the stage in use, the mask and six DPI settings");
}

#[test]
fn firmware_that_answers_on_the_control_interface_is_read_too() {
    let state = mouse();
    state.lock().unwrap().on_control = true;
    let task = start(&state, "control");
    assert_eq!(task.info.problem, None);
    assert_eq!(task.info.settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
}

#[test]
fn a_mouse_that_never_answers_is_read_only_and_says_where_it_listens() {
    let state = mouse();
    state.lock().unwrap().silent = true;
    let task = start(&state, "silent");
    assert!(!task.info.editable);
    let status = task.info.details.iter().find(|(label, _)| label == "Status").unwrap();
    assert!(status.1.contains("no answer to the identification"), "{status:?}");
    // Without the first interface the page says it could not open it.
    let control = FakeHid::new(|_| Vec::new());
    let task = start_for_replay(Box::new(control), None, model(), SCIMITAR_RGB, temp("silent-alone")).unwrap();
    let status = task.info.details.iter().find(|(label, _)| label == "Status").unwrap();
    assert!(status.1.contains("first interface (0)"), "{status:?}");
}

#[test]
fn answers_that_do_not_describe_a_scimitar_leave_the_page_read_only_with_the_reason() {
    for (name, damage, wanted) in [
        ("product", (14usize, 0x2Eu8), "not the SCIMITAR RGB"),
        ("kind", (20, 0xC0), "not a mouse"),
        ("vendor", (12, 0x1D), "not Corsair"),
    ] {
        let state = mouse();
        state.lock().unwrap().ident[damage.0] = damage.1;
        let mut task = start(&state, &format!("refused-{name}"));
        let problem = task.info.problem.clone().unwrap();
        assert!(problem.contains(wanted), "{problem}");
        assert!(!task.info.editable);
        assert!(task.set_blind("colour", &color("#ff0000")).is_err());
        assert!(writes(&state).is_empty());
    }
}

#[test]
fn a_dpi_setting_that_does_not_look_as_documented_leaves_the_mouse_read_only() {
    type Damage = fn(&mut Mouse);
    let cases: [(&str, Damage); 4] = [
        ("an unknown byte in a setting", |m| m.flag = 1),
        ("a stage of 0 DPI", |m| m.stages[2].0 = 0),
        ("a mask with a seventh bit", |m| m.mask = 0x4F),
        ("stage 9 in use", |m| m.in_use = 9),
    ];
    for (name, damage) in cases {
        let state = mouse();
        damage(&mut state.lock().unwrap());
        let mut task = start(&state, "damaged");
        assert!(task.info.problem.is_some(), "{name}");
        assert!(!task.info.editable, "{name}");
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels = vec![400, 900, 1500, 3000, 6000];
        assert!(task.change(&wanted, false, None).is_err(), "{name}");
        assert!(writes(&state).is_empty(), "{name}");
    }
}

#[test]
fn a_change_writes_only_the_stage_that_changed_and_is_undone_unless_kept() {
    let state = mouse();
    let mut task = start(&state, "change");
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels = vec![400, 1000, 1500, 3000, 6000];
    task.change(&wanted, false, None).unwrap();
    // The way the recording writes a stage: 07 13 d2 01 00, X, Y and the colour of the DPI light, read a moment ago.
    let sent = writes(&state);
    assert_eq!(sent.len(), 1, "{sent:02x?}");
    assert_eq!(sent[0][..12], [0x07, 0x13, 0xD2, 0x01, 0x00, 0xE8, 0x03, 0xE8, 0x03, 0xFF, 0xFF, 0xFF]);
    assert_eq!(sent[0].len(), PACKET);
    assert_eq!(task.info.settings.dpi_levels, [400, 1000, 1500, 3000, 6000]);
    // The stage in use, the stages that are on and the first setting stay as they were.
    {
        let m = state.lock().unwrap();
        assert_eq!((m.in_use, m.mask, m.stages[0].0), (3, 0x0F, 800));
    }
    task.expire_undo();
    crate::worker::DeviceTask::tick(&mut task).unwrap();
    let m = state.lock().unwrap();
    assert_eq!(m.stages[2], (800, 800, [0xFF, 0xFF, 0xFF]));
    drop(m);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn values_the_mouse_does_not_take_are_refused_before_anything_is_sent() {
    let state = mouse();
    let mut task = start(&state, "refuse");
    for dpi in [50, 12100, 850] {
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = dpi;
        assert!(task.change(&wanted, false, None).is_err(), "{dpi}");
    }
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(500);
    assert!(task.change(&wanted, false, None).is_err());
    assert!(writes(&state).is_empty());
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn separate_x_and_y_dpi_are_shown_but_not_changed() {
    let state = mouse();
    state.lock().unwrap().stages[2].1 = 900;
    let mut task = start(&state, "xy");
    assert!(task.info.limits.dpi.is_none());
    assert_eq!(task.info.settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[0] = 500;
    assert!(task.change(&wanted, false, None).is_err());
    assert!(writes(&state).is_empty());
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn colours_go_out_the_way_the_recording_sends_them() {
    let state = mouse();
    let mut task = start(&state, "colours");
    task.set_blind("zone-2", &color("#102030")).unwrap();
    let sent = writes(&state);
    // Software lighting first, then the five zones: only the second one lit, each with its number from 1.
    assert_eq!(sent[0][..5], [0x07, 0x05, 0x02, 0x00, 0x01]);
    assert_eq!(sent[1][..4], [0x07, 0x22, 0x05, 0x01]);
    assert_eq!(sent[1][4..24], [1, 0, 0, 0, 2, 0x10, 0x20, 0x30, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0],);
    assert_eq!(sent.len(), 2);
    // The next zone keeps the second one and does not switch again.
    task.set_blind("zone-5", &color("#ff0000")).unwrap();
    let sent = writes(&state);
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[2][20..24], [5, 0xFF, 0, 0]);
    assert_eq!(sent[2][8], 2);
    task.set_blind("colour", &color("#010203")).unwrap();
    assert_eq!(writes(&state)[3][5..8], [1, 2, 3]);
    assert!(
        task.info.sent.iter().any(|l| l.contains("zones #010203 #010203 #010203 #010203 #010203")),
        "{:?}",
        task.info.sent
    );
    // The mouse is given back its own lighting; choosing PeriHub again switches and shows the zones, all dark.
    task.set_blind("control", &BlindValue::Choice(MOUSE_ITSELF.into())).unwrap();
    assert_eq!(writes(&state)[4][..3], [0x07, 0x05, 0x01]);
    task.set_blind("control", &BlindValue::Choice(PERIHUB.into())).unwrap();
    let sent = writes(&state);
    assert_eq!(sent[5][..5], [0x07, 0x05, 0x02, 0x00, 0x01]);
    assert_eq!(sent[6][..8], [0x07, 0x22, 0x05, 0x01, 1, 0, 0, 0]);
    assert!(sent.iter().all(|r| r.len() == PACKET));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn a_wrong_setting_or_value_is_refused_before_anything_is_sent() {
    let state = mouse();
    let mut task = start(&state, "wrong");
    assert!(task.set_blind("zone-6", &color("#ff0000")).is_err());
    assert!(task.set_blind("colour", &BlindValue::Number(3)).is_err());
    assert!(task.set_blind("control", &BlindValue::Choice("Both".into())).is_err());
    assert!(writes(&state).is_empty());
}

#[test]
fn only_the_listed_commands_may_be_sent() {
    let (control, first) = wire(&mouse());
    let io = Io::new(Box::new(control), COMMANDS.to_vec(), true)
        .with_short(Some(Box::new(first)))
        .with_device("scimitar test".into());
    // What the recording sends and PeriHub leaves out: the special-function switch (it takes the DPI buttons away),
    // the key input table, the software DPI settings (mode 00), the mask and the stage in use, the first DPI
    // setting, the resets, the firmware update; and reads of fields nobody has seen answered on this mouse.
    for bytes in [
        &[0x07, 0x04, 0x02][..],
        &[0x07, 0x04, 0x01],
        &[0x07, 0x40, 0x11, 0x00],
        &[0x07, 0x13, 0xD1, 0x00],
        &[0x07, 0x13, 0xD0, 0x01],
        &[0x07, 0x13, 0x05, 0x01, 0x3F],
        &[0x07, 0x13, 0x02, 0x01, 0x03],
        &[0x07, 0x13, 0x03, 0x01, 0x05],
        &[0x07, 0x02, 0xAA, 0x00],
        &[0x07, 0x02, 0x00, 0x00],
        &[0x07, 0x0C, 0x00, 0x00],
        &[0x07, 0x0D, 0x00, 0x00],
        &[0x07, 0x14, 0x00, 0x00],
        &[0x07, 0x05, 0x02, 0x00, 0x03],
        &[0x07, 0x22, 0x0F, 0x00],
        &[0x7F, 0x01, 0x3C, 0x00],
        &[0x0E, 0x13, 0x03, 0x01],
        &[0x0E, 0x13, 0xD1, 0x00],
    ] {
        assert!(io.check(&packet(bytes)).is_err(), "{bytes:02x?}");
    }
    assert_eq!(io.check(&packet(&[GET, IDENT])).unwrap(), Effect::Read);
    assert_eq!(io.check(&packet(&[GET, MOUSE, DPI + 5, PROFILE])).unwrap(), Effect::Read);
    assert_eq!(io.check(&packet(&[SET, MOUSE, DPI + 3, PROFILE, 0, 1, 1])).unwrap(), Effect::Change);
    assert_eq!(io.check(&packet(&[SET, ZONE_COLORS, 5, 1])).unwrap(), Effect::Change);
}

#[test]
fn nothing_goes_out_on_a_connection_that_may_not_change_anything() {
    let state = mouse();
    let (control, first) = wire(&state);
    let mut io = Io::new(Box::new(control), COMMANDS.to_vec(), false).with_short(Some(Box::new(first)));
    assert!(io.send(&packet(&[SET, LIGHTING, HARDWARE]), false).is_err());
    assert!(io.send(&stage_packet(2, &Stage { x: 900, y: 900, color: Rgb::WHITE }), false).is_err());
    assert!(writes(&state).is_empty());
    // Reads still go through, and are answered on the first interface.
    let mut answer = [0u8; PACKET];
    io.output_exchange_both(&packet(&[GET, IDENT]), &mut answer, TIMEOUT, |a| a[..2] == [GET, IDENT]).unwrap();
    assert_eq!(answer[..2], [GET, IDENT]);
}

#[test]
fn the_model_is_asked_on_its_control_interface_and_listened_to_on_the_first() {
    let model = model();
    assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC2)));
    assert!(crate::peripheral::opened_on_linux(model));
}

#[test]
fn one_lost_answer_does_not_fail_a_reading_or_a_change() {
    let state = mouse();
    let mut task = start(&state, "lost");
    // The reading of the page: the identification, and a DPI setting, each lose an answer once.
    state.lock().unwrap().lose = 1;
    assert_eq!(task.info().unwrap().settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
    state.lock().unwrap().requests.clear();
    // A change reads first, then writes: one lost answer in that first read does not stop the write.
    state.lock().unwrap().lose = 1;
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[0] = 500;
    task.change(&wanted, false, None).unwrap();
    assert_eq!(writes(&state).len(), 1);
    assert_eq!(task.info.settings.dpi_levels, [500, 800, 1500, 3000, 6000]);
    // The undo of it, after the same loss.
    state.lock().unwrap().lose = 1;
    task.undo_last_change().unwrap();
    assert_eq!(task.info.settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn two_lost_answers_in_a_row_are_still_a_timeout() {
    let state = mouse();
    let mut task = start(&state, "lost-twice");
    state.lock().unwrap().lose = 2;
    assert!(matches!(task.info(), Err(Error::Timeout)));
    assert!(writes(&state).is_empty());
    let _ = std::fs::remove_dir_all(task.backups());
}

fn harpoon_model() -> &'static Model {
    find(VENDOR, HARPOON_RGB).unwrap()
}

fn harpoon_mouse() -> Shared {
    let state = mouse();
    {
        let mut m = state.lock().unwrap();
        // Release number 0x0308 (firmware 3.08) and product ID 0x1b3c from issue #412.
        m.ident[8..10].copy_from_slice(&0x0308u16.to_le_bytes());
        m.ident[14..16].copy_from_slice(&HARPOON_RGB.to_le_bytes());
    }
    state
}

fn start_harpoon(state: &Shared, name: &str) -> PeripheralTask {
    let (control, first) = wire(state);
    start_for_replay(
        Box::new(control),
        Some(Box::new(first) as Box<dyn Hid>),
        harpoon_model(),
        HARPOON_RGB,
        std::env::temp_dir().join(format!("perihub-test-harpoon-{name}-{}", std::process::id())),
    )
    .unwrap()
}

#[test]
fn harpoon_rgb_is_read_only_and_reads_identification_and_dpi_settings() {
    let state = harpoon_mouse();
    let mut task = start_harpoon(&state, "read");
    let info = &task.info;
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Corsair", "HARPOON RGB"));
    assert_eq!(info.problem, None);
    assert_eq!(info.firmware.as_deref(), Some("3.08"));
    assert_eq!(info.settings.dpi_levels, [400, 800, 1500, 3000, 6000]);
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert_eq!(info.active_dpi, Some(3));
    assert!(info.limits.dpi.is_none(), "read-only model must not expose writable DPI limits");
    assert!(info.limits.polling_hz.is_empty());
    assert!(info.blind.is_empty(), "read-only model must not expose blind settings");
    assert!(!info.editable && info.readable && !info.changes_stay && !info.can_save);
    let d = &info.details;
    assert!(d.contains(&("Bootloader".into(), "0.02".into())), "{d:?}");
    assert!(d.contains(&("Polling interval".into(), "1 ms (1000 Hz)".into())), "{d:?}");
    assert!(d.contains(&("DPI stage in use".into(), "3".into())), "{d:?}");
    assert!(d.contains(&("DPI stages that are on".into(), "0, 1, 2, 3".into())), "{d:?}");
    assert!(d.contains(&("Sniper DPI".into(), "800 DPI, light #ff0000, on".into())), "{d:?}");
    assert!(d.contains(&("DPI stage 3".into(), "1500 DPI, light #00ff00, on".into())), "{d:?}");
    assert!(writes(&state).is_empty());
    assert_eq!(state.lock().unwrap().requests.len(), 9);
    // Attempts to change DPI or lighting must be refused without sending any write.
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[1] = 1000;
    assert!(task.change(&wanted, false, None).is_err());
    assert!(task.set_blind(ALL_ID, &color("#ff0000")).is_err());
    assert!(writes(&state).is_empty());
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn harpoon_rgb_commands_allow_only_reads_and_refuse_every_write() {
    let model = harpoon_model();
    let mut drv = crate::peripheral::task::driver(model);
    let cmds = drv.commands();
    assert_eq!(cmds.len(), READ_ONLY_COMMANDS.len());
    assert!(cmds.iter().all(|c| c.effect == Effect::Read));
    assert!(drv.blind_settings().is_empty());

    let state = harpoon_mouse();
    let (control, first) = wire(&state);
    let mut io =
        Io::new(Box::new(control), cmds, true).with_short(Some(Box::new(first))).with_device("harpoon test".into());
    for bytes in [
        &[SET, MOUSE, DPI + 1, PROFILE, 0, 0x90, 0x01, 0x90, 0x01, 0xFF, 0, 0][..],
        &[SET, MOUSE, DPI + 2, PROFILE, 0, 0x20, 0x03, 0x20, 0x03, 0xFF, 0xFF, 0xFF],
        &[SET, MOUSE, DPI + 5, PROFILE],
        &[SET, LIGHTING, SOFTWARE, 0x00, MOUSE_LIGHTING],
        &[SET, LIGHTING, HARDWARE],
        &[SET, ZONE_COLORS, ZONES as u8, 0x01],
        &[0x07, 0x04, 0x02],
        &[0x07, 0x40, 0x11, 0x00],
        &[0x07, 0x02, 0xAA, 0x00],
        &[0x07, 0x0C, 0x00, 0x00],
        &[0x07, 0x0D, 0x00, 0x00],
    ] {
        assert!(io.check(&packet(bytes)).is_err(), "{bytes:02x?}");
        assert!(io.send(&packet(bytes), false).is_err(), "{bytes:02x?}");
    }
    assert_eq!(io.check(&packet(&[GET, IDENT])).unwrap(), Effect::Read);
    assert_eq!(io.check(&packet(&[GET, MOUSE, IN_USE, PROFILE])).unwrap(), Effect::Read);
    assert_eq!(io.check(&packet(&[GET, MOUSE, MASK, PROFILE])).unwrap(), Effect::Read);
    for n in 0..SETTINGS as u8 {
        assert_eq!(io.check(&packet(&[GET, MOUSE, DPI + n, PROFILE])).unwrap(), Effect::Read);
    }
    // Direct driver calls must also refuse writes.
    let s = Settings::default();
    assert!(drv.apply(&mut io, &s, &s).is_err());
    assert!(drv.send_blind(&mut io, ALL_ID, &color("#ff0000")).is_err());
    assert!(writes(&state).is_empty());
}

#[test]
fn harpoon_rgb_rejects_wrong_product_id_vendor_or_kind() {
    for (name, damage, wanted) in [
        ("product", (14usize, 0x1Eu8), "not the HARPOON RGB (1b3c)"),
        ("kind", (20, 0xC0), "not a mouse"),
        ("vendor", (12, 0x1D), "not Corsair"),
    ] {
        let state = harpoon_mouse();
        state.lock().unwrap().ident[damage.0] = damage.1;
        let task = start_harpoon(&state, &format!("refused-{name}"));
        let problem = task.info.problem.clone().unwrap();
        assert!(problem.contains(wanted), "{problem}");
        assert!(!task.info.editable);
        assert!(writes(&state).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }
}

#[test]
fn harpoon_rgb_interface_and_game_lighting_exclusion() {
    let model = harpoon_model();
    assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC2)));
    assert!(crate::peripheral::opened_on_linux(model));
    let state = harpoon_mouse();
    let task = start_harpoon(&state, "game-lighting");
    assert!(crate::game_lighting::allow::sink_for(&task.info, true).is_none());
    let _ = std::fs::remove_dir_all(task.backups());
}

/// The identification the SCIMITAR PRO RGB (1b1c:1b3e, bcdDevice 0x0314) returned to GET_REPORT feature id 00 on
/// interface 1 in issue #601, with its 13 trailing zero bytes.
const SCIMITAR_PRO_IDENTIFICATION: &str =
    "0e01000001010001140301011c1b3e1b01010130c1ff400146000101000000000000000001000002000000010001aa006cdc02";

fn scimitar_pro_template() -> Vec<u8> {
    let mut a: Vec<u8> = (0..SCIMITAR_PRO_IDENTIFICATION.len() / 2)
        .map(|i| u8::from_str_radix(&SCIMITAR_PRO_IDENTIFICATION[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    a.resize(PACKET, 0);
    a
}

fn scimitar_pro_model() -> &'static Model {
    find(VENDOR, SCIMITAR_PRO_RGB).unwrap()
}

fn start_scimitar_pro(control: FakeHid, name: &str) -> PeripheralTask {
    start_for_replay(
        Box::new(control),
        None,
        scimitar_pro_model(),
        SCIMITAR_PRO_RGB,
        std::env::temp_dir().join(format!("perihub-test-scimitar-pro-{name}-{}", std::process::id())),
    )
    .unwrap()
}

#[test]
fn scimitar_pro_rgb_reads_identification_as_feature_report_from_issue_601() {
    let raw = scimitar_pro_template();
    assert_eq!(raw.len(), PACKET);
    let parsed = Ident::parse(&raw.clone().try_into().unwrap());
    assert_eq!(parsed.firmware, 0x0314);
    assert_eq!(parsed.bootloader, 0x0101);
    assert_eq!(parsed.vendor, VENDOR);
    assert_eq!(parsed.product, SCIMITAR_PRO_RGB);
    assert_eq!(parsed.poll_ms, 1);
    assert_eq!(parsed.kind, KIND_MOUSE);

    let hid = FakeHid::new(|_| Vec::new());
    let answer = raw.clone();
    hid.0.lock().unwrap().on_feature =
        Some(Box::new(move |req| if req[..2] == [GET, IDENT] { answer.clone() } else { Vec::new() }));
    let mut task = start_scimitar_pro(hid.clone(), "read");
    let info = &task.info;
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Corsair", "SCIMITAR PRO RGB"));
    assert_eq!(info.problem, None);
    assert_eq!(info.firmware.as_deref(), Some("3.14"));
    assert_eq!(info.settings.polling_hz, Some(1000));
    assert!(info.settings.dpi_levels.is_empty());
    assert_eq!(info.active_dpi, None);
    assert!(info.limits.dpi.is_none());
    assert!(info.limits.polling_hz.is_empty());
    assert!(info.blind.is_empty());
    assert!(!info.editable && info.readable && !info.changes_stay && !info.can_save);
    let d = &info.details;
    assert!(d.contains(&("Bootloader".into(), "1.01".into())), "{d:?}");
    assert!(d.contains(&("Polling interval".into(), "1 ms (1000 Hz)".into())), "{d:?}");
    assert_eq!(hid.sent().len(), 1, "only one identification feature request should be sent");
    assert_eq!(hid.sent()[0][..2], [GET, IDENT]);
    // Attempts to change DPI or lighting must be refused without sending any write.
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels = vec![800, 1000];
    assert!(task.change(&wanted, false, None).is_err());
    assert!(task.set_blind(ALL_ID, &color("#ff0000")).is_err());
    assert_eq!(hid.sent().len(), 1);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn scimitar_pro_rgb_falls_back_to_output_exchange_when_feature_report_is_refused() {
    let raw = scimitar_pro_template();
    let hid = FakeHid::new(move |req| if req[..2] == [GET, IDENT] { vec![raw.clone()] } else { Vec::new() });
    // FakeHid without on_feature returns no feature answer, triggering the output fallback.
    let task = start_scimitar_pro(hid.clone(), "fallback");
    assert_eq!(task.info.problem, None);
    assert_eq!(task.info.firmware.as_deref(), Some("3.14"));
    assert_eq!(task.info.settings.polling_hz, Some(1000));
    assert_eq!(hid.sent().len(), 2, "one feature query followed by one output fallback");
    assert!(hid.sent().iter().all(|r| r[..2] == [GET, IDENT]));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn scimitar_pro_rgb_silent_reports_feature_and_control_interface() {
    let hid = FakeHid::new(|_| Vec::new());
    let task = start_scimitar_pro(hid, "silent");
    assert!(!task.info.editable);
    let status = task.info.details.iter().find(|(label, _)| label == "Status").unwrap();
    assert!(status.1.contains("feature report"), "{status:?}");
    assert!(status.1.contains("control interface"), "{status:?}");
    assert!(!status.1.contains("first interface (0)"), "{status:?}");
    assert!(task.info.details.iter().all(|(label, _)| label != "Feature report error"));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn scimitar_pro_rgb_surfaces_feature_report_hid_error_when_fallback_times_out() {
    struct FailingGetFeatureHid {
        feature_error: &'static str,
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl Hid for FailingGetFeatureHid {
        fn write(&self, data: &[u8]) -> Result<usize> {
            self.sent.lock().unwrap().push(data.to_vec());
            Ok(data.len())
        }
        fn read_timeout(&self, _buf: &mut [u8], _timeout_ms: i32) -> Result<usize> {
            Ok(0)
        }
        fn send_feature(&self, data: &[u8]) -> Result<()> {
            self.sent.lock().unwrap().push(data.to_vec());
            Ok(())
        }
        fn get_feature(&self, _buf: &mut [u8]) -> Result<usize> {
            Err(Error::Hid(hidapi::HidError::HidApiError { message: self.feature_error.into() }))
        }
    }

    let feature_error = "HidD_GetFeature: (0x0000001F) A device attached to the system is not functioning.";
    let sent = Arc::new(Mutex::new(Vec::new()));
    let hid = FailingGetFeatureHid { feature_error, sent: sent.clone() };
    let task = start_for_replay(
        Box::new(hid),
        None,
        scimitar_pro_model(),
        SCIMITAR_PRO_RGB,
        std::env::temp_dir().join(format!("perihub-test-scimitar-pro-feature-err-{}", std::process::id())),
    )
    .unwrap();
    assert!(!task.info.editable);
    let details = &task.info.details;
    let status = details.iter().find(|(label, _)| label == "Status").unwrap();
    assert!(status.1.contains("feature report"), "{status:?}");
    assert!(status.1.contains("control interface"), "{status:?}");
    let err = details.iter().find(|(label, _)| label == "Feature report error").expect("feature error surfaced");
    assert!(err.1.contains(feature_error), "{err:?}");
    // Matches #653's transcript shape: feature_set and write succeed, get_feature fails so it is absent.
    assert!(task.info.transcript.contains("\"op\":\"feature_set\""), "{}", task.info.transcript);
    assert!(task.info.transcript.contains("\"op\":\"write\""), "{}", task.info.transcript);
    assert!(!task.info.transcript.contains("\"op\":\"feature_get\""), "{}", task.info.transcript);
    let recorded = sent.lock().unwrap();
    assert_eq!(recorded.len(), 2, "one feature SET followed by one output fallback");
    assert!(recorded.iter().all(|r| r[..3] == [0x00, GET, IDENT]));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn scimitar_pro_rgb_commands_allow_only_identification_read() {
    let model = scimitar_pro_model();
    let mut drv = crate::peripheral::task::driver(model);
    let cmds = drv.commands();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].effect, Effect::Read);
    assert!(drv.blind_settings().is_empty());

    let hid = FakeHid::new(|_| Vec::new());
    let mut io = Io::new(Box::new(hid.clone()), cmds, true).with_device("scimitar pro test".into());
    for bytes in [
        &[GET, MOUSE, IN_USE, PROFILE][..],
        &[GET, MOUSE, MASK, PROFILE],
        &[GET, MOUSE, DPI, PROFILE],
        &[GET, MOUSE, DPI + 1, PROFILE],
        &[GET, 0x17, 0x04],
        &[SET, MOUSE, DPI + 1, PROFILE],
        &[SET, LIGHTING, SOFTWARE, 0x00, MOUSE_LIGHTING],
        &[SET, LIGHTING, HARDWARE],
        &[SET, ZONE_COLORS, ZONES as u8, 0x01],
        &[0x07, 0x04, 0x02],
        &[0x07, 0x40, 0x11, 0x00],
        &[0x07, 0x02, 0xAA, 0x00],
        &[0x07, 0x0C, 0x00, 0x00],
        &[0x07, 0x0D, 0x00, 0x00],
    ] {
        assert!(io.check(&packet(bytes)).is_err(), "{bytes:02x?}");
        assert!(io.send(&packet(bytes), false).is_err(), "{bytes:02x?}");
    }
    assert_eq!(io.check(&packet(&[GET, IDENT])).unwrap(), Effect::Read);
    let s = Settings::default();
    assert!(drv.apply(&mut io, &s, &s).is_err());
    assert!(drv.send_blind(&mut io, ALL_ID, &color("#ff0000")).is_err());
    assert!(hid.sent().is_empty());
}

#[test]
fn scimitar_pro_rgb_rejects_wrong_product_id_vendor_or_kind() {
    for (name, damage, wanted) in [
        ("product", (14usize, 0x1Eu8), "not the SCIMITAR PRO RGB (1b3e)"),
        ("kind", (20, 0xC0), "not a mouse"),
        ("vendor", (12, 0x1D), "not Corsair"),
    ] {
        let mut raw = scimitar_pro_template();
        raw[damage.0] = damage.1;
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().on_feature = Some(Box::new(move |_| raw.clone()));
        let task = start_scimitar_pro(hid, &format!("refused-{name}"));
        let problem = task.info.problem.clone().unwrap();
        assert!(problem.contains(wanted), "{problem}");
        assert!(!task.info.editable);
        let _ = std::fs::remove_dir_all(task.backups());
    }
}

#[test]
fn scimitar_pro_rgb_interface_and_game_lighting_exclusion() {
    let model = scimitar_pro_model();
    assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC2)));
    assert!(crate::peripheral::opened_on_linux(model));
    let raw = scimitar_pro_template();
    let hid = FakeHid::new(|_| Vec::new());
    hid.0.lock().unwrap().on_feature = Some(Box::new(move |_| raw.clone()));
    let task = start_scimitar_pro(hid, "game-lighting");
    assert!(crate::game_lighting::allow::sink_for(&task.info, true).is_none());
    let _ = std::fs::remove_dir_all(task.backups());
}
