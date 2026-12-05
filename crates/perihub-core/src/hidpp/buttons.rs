//! Buttons done by PeriHub, as Logi Options+ does them: a control of 0x1B04 the device can divert sends its
//! presses to PeriHub instead of doing its own action, and PeriHub does what the user chose (a key or shortcut, a
//! media key, a mouse button, a DPI change), with other actions for given apps. A gesture button (a control with
//! raw XY) also sends the mouse's movement while it is held, and its action depends on the direction.
//!
//! This module only decides: it turns the device's notifications into [`Effect`]s, which
//! [`crate::logitech::LogitechTask`] carries out. The bytes are in docs/protocols/logitech-mouse-controls.md.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// At most this many rules per device.
const MAX_RULES: usize = 64;

/// What a button PeriHub takes does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ButtonAction {
    /// A key with modifiers (bits as in a HID report; key 0 for modifiers alone), held as long as the button.
    Keys { modifiers: u8, key: u8 },
    /// A media key (HID consumer usage), held as long as the button.
    Media { usage: u16 },
    /// Mouse buttons, bit 0 left, 1 right, 2 middle, 3 back, 4 forward, held as long as the button.
    Mouse { buttons: u16 },
    /// This DPI while the button is held, the one before once it is released.
    DpiShift { dpi: u16 },
    /// The next DPI of the list at each press (the first one when the DPI now is not in it).
    DpiCycle { values: Vec<u16> },
    /// Nothing: the button only stops doing its own action.
    Nothing,
}

/// The movement of a gesture button between its press and its release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gesture {
    /// Pressed and released without moving.
    Tap,
    Up,
    Down,
    Left,
    Right,
}

/// One action of one button, kept in PeriHub's settings with the device's other settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonRule {
    /// The control id, such as 0x0053 for Back.
    pub control: u16,
    /// Only while this app is in focus (as App profiles name it, in lowercase); `None`: in every other app.
    #[serde(default)]
    pub app: Option<String>,
    /// For a gesture button, the movement it is for; `None`: a press, as for any other button.
    #[serde(default)]
    pub gesture: Option<Gesture>,
    pub action: ButtonAction,
}

/// What PeriHub does now, in answer to the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Keys {
        modifiers: u8,
        key: u8,
        down: bool,
    },
    Media {
        usage: u16,
        down: bool,
    },
    Mouse {
        buttons: u16,
        down: bool,
    },
    /// Down: set `dpi`, keeping the DPI it had; up: put that one back.
    DpiShift {
        dpi: u16,
        down: bool,
    },
    DpiCycle {
        values: Vec<u16>,
    },
}

/// Checks rules from the page: something to do, one rule per button, app and gesture, a known app name.
pub fn validate(rules: &[ButtonRule]) -> Result<()> {
    if rules.len() > MAX_RULES {
        return Err(Error::Invalid(format!("at most {MAX_RULES} button actions per device")));
    }
    for (i, rule) in rules.iter().enumerate() {
        if let Some(app) = &rule.app
            && (app.trim().is_empty() || app.trim() != app || app.to_lowercase() != *app)
        {
            return Err(Error::Invalid(format!("\"{app}\" is not an app name as App profiles give it")));
        }
        match &rule.action {
            ButtonAction::Keys { modifiers: 0, key: 0 } => {
                return Err(Error::Invalid("a shortcut needs a key or a modifier".into()));
            }
            ButtonAction::Mouse { buttons } if *buttons == 0 || *buttons > 0x1F => {
                return Err(Error::Invalid("mouse buttons go from left to forward".into()));
            }
            ButtonAction::DpiCycle { values } if values.is_empty() || values.len() > 8 => {
                return Err(Error::Invalid("a DPI cycle has 1 to 8 values".into()));
            }
            _ => {}
        }
        let same = |r: &ButtonRule| r.control == rule.control && r.app == rule.app && r.gesture == rule.gesture;
        if rules[..i].iter().any(same) {
            return Err(Error::Invalid(format!("control {:#06x} has two actions for the same case", rule.control)));
        }
    }
    Ok(())
}

/// The controls the rules take, each with whether it is used as a gesture button, in order.
pub fn controls(rules: &[ButtonRule]) -> Vec<(u16, bool)> {
    let mut out: Vec<(u16, bool)> = Vec::new();
    for rule in rules {
        match out.iter_mut().find(|(c, _)| *c == rule.control) {
            Some((_, gesture)) => *gesture |= rule.gesture.is_some(),
            None => out.push((rule.control, rule.gesture.is_some())),
        }
    }
    out.sort_unstable();
    out
}

/// The controls to take while `focused` is the app in focus: those with an action for every app, and those with one
/// for that app. Any other is left to its own action. Each comes with whether it is a gesture button (from all its
/// rules, so that it does not change with the focus).
pub fn controls_in_focus(rules: &[ButtonRule], focused: Option<&str>) -> Vec<(u16, bool)> {
    let active = |control: u16| {
        rules
            .iter()
            .any(|r| r.control == control && (r.app.is_none() || (focused.is_some() && r.app.as_deref() == focused)))
    };
    controls(rules).into_iter().filter(|&(control, _)| active(control)).collect()
}

/// A gesture button held down: where the mouse went since, and the app in focus when it was pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Track {
    control: u16,
    app: Option<String>,
    dx: i32,
    dy: i32,
}

/// The state of the buttons PeriHub takes on one device.
#[derive(Debug, Default)]
pub struct Buttons {
    rules: Vec<ButtonRule>,
    /// The controls the device said were held, in its last notification.
    held: Vec<u16>,
    /// The action each held control started, to end it on release.
    started: Vec<(u16, ButtonAction)>,
    track: Option<Track>,
}

impl Buttons {
    pub fn new(rules: Vec<ButtonRule>) -> Self {
        Self { rules, ..Self::default() }
    }

    /// New rules: whatever the old ones hold is released first.
    pub fn set_rules(&mut self, rules: Vec<ButtonRule>) -> Vec<Effect> {
        let effects = self.release_all();
        self.rules = rules;
        effects
    }

    /// The action of `control` for `gesture` in `app`: the app's own rule, else the rule for every app. A tap
    /// also takes a rule with no gesture.
    fn action(&self, control: u16, gesture: Option<Gesture>, app: Option<&str>) -> Option<&ButtonAction> {
        let fits = |r: &&ButtonRule| {
            r.control == control && (r.gesture == gesture || (gesture == Some(Gesture::Tap) && r.gesture.is_none()))
        };
        let exact = |r: &&ButtonRule| fits(r) && r.gesture == gesture;
        let for_app = |r: &&ButtonRule| app.is_some() && r.app.as_deref() == app;
        let mut candidates: Vec<&ButtonRule> = self.rules.iter().filter(fits).collect();
        // The app's rule first, then the exact gesture.
        candidates.sort_by_key(|r| (!for_app(r), !exact(r)));
        candidates.into_iter().find(|r| r.app.is_none() || for_app(r)).map(|r| &r.action)
    }

    /// No button PeriHub took is held now.
    pub fn idle(&self) -> bool {
        self.held.is_empty() && self.track.is_none()
    }

    fn is_gesture_button(&self, control: u16) -> bool {
        self.rules.iter().any(|r| r.control == control && r.gesture.is_some())
    }

    /// 0x1B04 event 0: the diverted controls held now (four 16-bit ids, 0 for none). `focused`: the app in focus;
    /// `gesture_min`: the shortest movement, in counts, that is not a tap.
    pub fn on_held(&mut self, data: &[u8], focused: Option<&str>, gesture_min: i32) -> Vec<Effect> {
        let now: Vec<u16> =
            data.as_chunks::<2>().0.iter().take(4).copied().map(u16::from_be_bytes).filter(|&c| c != 0).collect();
        let mut effects = Vec::new();
        let released: Vec<u16> = self.held.iter().copied().filter(|c| !now.contains(c)).collect();
        for control in released {
            effects.extend(self.release(control, gesture_min));
        }
        let pressed: Vec<u16> = now.iter().copied().filter(|c| !self.held.contains(c)).collect();
        for control in pressed {
            effects.extend(self.press(control, focused));
        }
        self.held = now;
        effects
    }

    /// 0x1B04 event 1: the mouse moved while a gesture button is held (signed 16-bit x then y).
    pub fn on_move(&mut self, data: &[u8]) {
        if let (Some(track), Some(b)) = (self.track.as_mut(), data.get(..4)) {
            track.dx = track.dx.saturating_add(i32::from(i16::from_be_bytes([b[0], b[1]])));
            track.dy = track.dy.saturating_add(i32::from(i16::from_be_bytes([b[2], b[3]])));
        }
    }

    fn press(&mut self, control: u16, focused: Option<&str>) -> Vec<Effect> {
        if self.is_gesture_button(control) {
            self.track = Some(Track { control, app: focused.map(str::to_string), dx: 0, dy: 0 });
            return Vec::new();
        }
        let Some(action) = self.action(control, None, focused).cloned() else { return Vec::new() };
        let effects = start(&action);
        self.started.push((control, action));
        effects
    }

    fn release(&mut self, control: u16, gesture_min: i32) -> Vec<Effect> {
        if let Some(track) = self.track.take_if(|t| t.control == control) {
            let gesture = gesture_of(track.dx, track.dy, gesture_min);
            let Some(action) = self.action(control, Some(gesture), track.app.as_deref()).cloned() else {
                return Vec::new();
            };
            return click(&action);
        }
        match self.started.iter().position(|(c, _)| *c == control) {
            Some(i) => end(&self.started.remove(i).1),
            None => Vec::new(),
        }
    }

    /// Ends whatever is held, as when PeriHub gives the buttons back or the device goes away.
    pub fn release_all(&mut self) -> Vec<Effect> {
        self.held.clear();
        self.track = None;
        std::mem::take(&mut self.started).iter().flat_map(|(_, action)| end(action)).collect()
    }
}

/// The gesture of a movement: a tap below `min` counts, else the direction of the longer axis (y grows downwards).
pub fn gesture_of(dx: i32, dy: i32, min: i32) -> Gesture {
    if dx.unsigned_abs().max(dy.unsigned_abs()) < min.max(1) as u32 {
        Gesture::Tap
    } else if dx.unsigned_abs() > dy.unsigned_abs() {
        if dx > 0 { Gesture::Right } else { Gesture::Left }
    } else if dy > 0 {
        Gesture::Down
    } else {
        Gesture::Up
    }
}

/// What a press starts.
fn start(action: &ButtonAction) -> Vec<Effect> {
    match action {
        ButtonAction::Keys { modifiers, key } => vec![Effect::Keys { modifiers: *modifiers, key: *key, down: true }],
        ButtonAction::Media { usage } => vec![Effect::Media { usage: *usage, down: true }],
        ButtonAction::Mouse { buttons } => vec![Effect::Mouse { buttons: *buttons, down: true }],
        ButtonAction::DpiShift { dpi } => vec![Effect::DpiShift { dpi: *dpi, down: true }],
        ButtonAction::DpiCycle { values } => vec![Effect::DpiCycle { values: values.clone() }],
        ButtonAction::Nothing => Vec::new(),
    }
}

/// What a release ends.
fn end(action: &ButtonAction) -> Vec<Effect> {
    match action {
        ButtonAction::Keys { modifiers, key } => vec![Effect::Keys { modifiers: *modifiers, key: *key, down: false }],
        ButtonAction::Media { usage } => vec![Effect::Media { usage: *usage, down: false }],
        ButtonAction::Mouse { buttons } => vec![Effect::Mouse { buttons: *buttons, down: false }],
        ButtonAction::DpiShift { dpi } => vec![Effect::DpiShift { dpi: *dpi, down: false }],
        ButtonAction::DpiCycle { .. } | ButtonAction::Nothing => Vec::new(),
    }
}

/// A gesture's action, all at once: pressed and released. A DPI shift sets its DPI and keeps it.
fn click(action: &ButtonAction) -> Vec<Effect> {
    match action {
        ButtonAction::DpiShift { dpi } => vec![Effect::DpiCycle { values: vec![*dpi] }],
        other => [start(other), end(other)].concat(),
    }
}

/// The DPI after `now` in `values`, the first one when `now` is not in it.
pub fn next_dpi(values: &[u16], now: u16) -> Option<u16> {
    let at = values.iter().position(|&v| v == now);
    match at {
        Some(i) => values.get((i + 1) % values.len()).copied(),
        None => values.first().copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: u16 = 0x53;
    const FORWARD: u16 = 0x56;
    const GESTURE: u16 = 0xC3;

    fn rule(control: u16, app: Option<&str>, gesture: Option<Gesture>, action: ButtonAction) -> ButtonRule {
        ButtonRule { control, app: app.map(str::to_string), gesture, action }
    }

    fn held(controls: &[u16]) -> Vec<u8> {
        let mut data = vec![0u8; 16];
        for (i, c) in controls.iter().enumerate() {
            data[i * 2..i * 2 + 2].copy_from_slice(&c.to_be_bytes());
        }
        data
    }

    fn moved(dx: i16, dy: i16) -> Vec<u8> {
        [dx.to_be_bytes(), dy.to_be_bytes()].concat()
    }

    const COPY: ButtonAction = ButtonAction::Keys { modifiers: 0x01, key: 0x06 };

    #[test]
    fn a_button_holds_its_shortcut_as_long_as_it_is_held() {
        let mut b = Buttons::new(vec![rule(BACK, None, None, COPY)]);
        assert_eq!(b.on_held(&held(&[BACK]), None, 100), [Effect::Keys { modifiers: 1, key: 6, down: true }]);
        // Forward too: not taken by a rule, nothing to do.
        assert!(b.on_held(&held(&[BACK, FORWARD]), None, 100).is_empty());
        assert_eq!(b.on_held(&held(&[FORWARD]), None, 100), [Effect::Keys { modifiers: 1, key: 6, down: false }]);
        assert!(b.on_held(&held(&[]), None, 100).is_empty());
    }

    #[test]
    fn the_app_in_focus_when_it_is_pressed_decides() {
        let media = ButtonAction::Media { usage: 0xCD };
        let mut b = Buttons::new(vec![rule(BACK, None, None, COPY), rule(BACK, Some("spotify"), None, media)]);
        assert_eq!(b.on_held(&held(&[BACK]), Some("spotify"), 100), [Effect::Media { usage: 0xCD, down: true }]);
        // The focus changing while it is held does not change what is released.
        assert_eq!(b.on_held(&held(&[]), Some("firefox"), 100), [Effect::Media { usage: 0xCD, down: false }]);
        assert_eq!(
            b.on_held(&held(&[BACK]), Some("firefox"), 100)[0],
            Effect::Keys { modifiers: 1, key: 6, down: true }
        );
        assert_eq!(b.on_held(&held(&[]), None, 100).len(), 1);
    }

    #[test]
    fn an_app_rule_alone_leaves_the_button_doing_nothing_elsewhere() {
        let mut b = Buttons::new(vec![rule(BACK, Some("code"), None, COPY)]);
        assert!(b.on_held(&held(&[BACK]), Some("firefox"), 100).is_empty());
        assert!(b.on_held(&held(&[]), Some("firefox"), 100).is_empty());
    }

    #[test]
    fn a_gesture_button_acts_on_release_by_its_direction() {
        let up = ButtonAction::Media { usage: 0xE9 };
        let tap = ButtonAction::Mouse { buttons: 0x04 };
        let mut b = Buttons::new(vec![
            rule(GESTURE, None, Some(Gesture::Up), up.clone()),
            rule(GESTURE, None, None, tap.clone()),
            rule(GESTURE, None, Some(Gesture::Right), ButtonAction::DpiShift { dpi: 1600 }),
        ]);
        assert!(b.on_held(&held(&[GESTURE]), None, 100).is_empty());
        b.on_move(&moved(10, -80));
        b.on_move(&moved(-5, -60));
        assert_eq!(b.on_held(&held(&[]), None, 100), click(&up));
        // A short movement is a tap: the rule without a gesture.
        b.on_held(&held(&[GESTURE]), None, 100);
        b.on_move(&moved(30, 20));
        assert_eq!(b.on_held(&held(&[]), None, 100), click(&tap));
        // A DPI shift on a gesture sets the DPI.
        b.on_held(&held(&[GESTURE]), None, 100);
        b.on_move(&moved(300, 50));
        assert_eq!(b.on_held(&held(&[]), None, 100), [Effect::DpiCycle { values: vec![1600] }]);
        // No rule for down: nothing.
        b.on_held(&held(&[GESTURE]), None, 100);
        b.on_move(&moved(0, 500));
        assert!(b.on_held(&held(&[]), None, 100).is_empty());
        // Movement with no gesture button held is not kept.
        b.on_move(&moved(0, -500));
        b.on_held(&held(&[GESTURE]), None, 100);
        assert_eq!(b.on_held(&held(&[]), None, 100), click(&tap));
    }

    #[test]
    fn a_button_with_actions_for_given_apps_only_is_taken_only_while_one_of_them_is_in_focus() {
        let rules = vec![
            rule(BACK, Some("code"), None, COPY),
            rule(FORWARD, None, None, COPY),
            rule(GESTURE, Some("firefox"), Some(Gesture::Up), COPY),
        ];
        assert_eq!(controls_in_focus(&rules, Some("code")), [(BACK, false), (FORWARD, false)]);
        assert_eq!(controls_in_focus(&rules, Some("firefox")), [(FORWARD, false), (GESTURE, true)]);
        assert_eq!(controls_in_focus(&rules, Some("spotify")), [(FORWARD, false)]);
        // Focus not followed: only the actions for every app.
        assert_eq!(controls_in_focus(&rules, None), [(FORWARD, false)]);
        let mut b = Buttons::new(rules);
        assert!(b.idle());
        b.on_held(&held(&[FORWARD]), None, 100);
        assert!(!b.idle());
        b.on_held(&held(&[]), None, 100);
        assert!(b.idle());
    }

    #[test]
    fn gestures_by_direction() {
        assert_eq!(gesture_of(0, 0, 100), Gesture::Tap);
        assert_eq!(gesture_of(99, -99, 100), Gesture::Tap);
        assert_eq!(gesture_of(150, 20, 100), Gesture::Right);
        assert_eq!(gesture_of(-150, 149, 100), Gesture::Left);
        assert_eq!(gesture_of(20, 150, 100), Gesture::Down);
        assert_eq!(gesture_of(20, -150, 100), Gesture::Up);
    }

    #[test]
    fn letting_go_releases_what_is_held() {
        let mut b = Buttons::new(vec![
            rule(BACK, None, None, COPY),
            rule(FORWARD, None, None, ButtonAction::DpiShift { dpi: 400 }),
        ]);
        b.on_held(&held(&[BACK, FORWARD]), None, 100);
        let released = b.set_rules(Vec::new());
        assert_eq!(
            released,
            [Effect::Keys { modifiers: 1, key: 6, down: false }, Effect::DpiShift { dpi: 400, down: false }]
        );
        assert!(b.on_held(&held(&[]), None, 100).is_empty());
    }

    #[test]
    fn the_next_dpi_of_a_cycle() {
        assert_eq!(next_dpi(&[800, 1600, 3200], 1600), Some(3200));
        assert_eq!(next_dpi(&[800, 1600, 3200], 3200), Some(800));
        assert_eq!(next_dpi(&[800, 1600], 1000), Some(800));
        assert_eq!(next_dpi(&[], 1000), None);
    }

    #[test]
    fn rules_from_the_page_are_checked() {
        assert!(validate(&[rule(BACK, None, None, COPY)]).is_ok());
        assert!(validate(&[rule(BACK, None, None, COPY), rule(BACK, None, None, ButtonAction::Nothing)]).is_err());
        assert!(validate(&[rule(BACK, None, None, COPY), rule(BACK, Some("code"), None, COPY)]).is_ok());
        assert!(validate(&[rule(BACK, Some("Code"), None, COPY)]).is_err());
        assert!(validate(&[rule(BACK, None, None, ButtonAction::Keys { modifiers: 0, key: 0 })]).is_err());
        assert!(validate(&[rule(BACK, None, None, ButtonAction::DpiCycle { values: vec![] })]).is_err());
        assert!(validate(&[rule(BACK, None, None, ButtonAction::Mouse { buttons: 0x40 })]).is_err());
        assert_eq!(
            controls(&[
                rule(GESTURE, None, Some(Gesture::Up), COPY),
                rule(BACK, None, None, COPY),
                rule(GESTURE, None, None, COPY)
            ]),
            [(BACK, false), (GESTURE, true)]
        );
    }

    #[test]
    fn a_rule_is_read_from_the_page_as_json() {
        let r: ButtonRule = serde_json::from_str(
            r#"{"control":195,"app":"firefox","gesture":"left","action":{"type":"keys","modifiers":4,"key":80}}"#,
        )
        .unwrap();
        assert_eq!(
            r,
            rule(GESTURE, Some("firefox"), Some(Gesture::Left), ButtonAction::Keys { modifiers: 4, key: 0x50 })
        );
        let r: ButtonRule =
            serde_json::from_str(r#"{"control":83,"action":{"type":"dpi_cycle","values":[800,1600]}}"#).unwrap();
        assert_eq!(r.action, ButtonAction::DpiCycle { values: vec![800, 1600] });
    }
}
