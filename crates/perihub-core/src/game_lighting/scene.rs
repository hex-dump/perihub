//! From what a game says to colours.
//!
//! One `Scene` is what a device shows: eight zones, left to right (a keyboard's lighting zones, and the health bar
//! across them), and one colour for the devices that have only one. The events are the ones a game tells about: the
//! player's colour for each is the user's to change (see [`Events`]), as in the apps of the brands.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::state::{Bomb, Game, GameState, RoundEnd, RoundPhase, Ultimate};
use crate::apex::ZONES;
use crate::color::Rgb;

/// How a device looks at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scene {
    pub zones: [Rgb; ZONES],
    pub one: Rgb,
}

impl Scene {
    fn uniform(color: Rgb) -> Self {
        Self { zones: [color; ZONES], one: color }
    }
}

/// An event of a game that changes the lights: on or off, and its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub enabled: bool,
    pub color: Rgb,
}

impl Event {
    const fn on(r: u8, g: u8, b: u8) -> Self {
        Self { enabled: true, color: Rgb::new(r, g, b) }
    }

    /// An event added after the first version: off until the user turns it on.
    const fn off(r: u8, g: u8, b: u8) -> Self {
        Self { enabled: false, color: Rgb::new(r, g, b) }
    }
}

/// What each event looks like, by the user's choice. Without any of them the lights only show the health bar.
///
/// A file saved before an event existed has no entry for it: it takes the default below, so an old file loads as it
/// was. The events added later are all off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Events {
    /// Health shown as a bar across the zones (a colour from red to green on devices with one colour).
    pub health_bar: bool,
    /// A short flash when the player is hurt.
    pub damage: Event,
    /// Blinded by a flashbang, fading as the player sees again (Counter-Strike 2).
    pub flashbang: Event,
    /// The bomb is planted, blinking faster as it nears the end (Counter-Strike 2).
    pub bomb: Event,
    pub defused: Event,
    pub exploded: Event,
    pub won: Event,
    pub lost: Event,
    /// The player is dead.
    pub dead: Event,
    /// The armour is gone: a short flash (Counter-Strike 2).
    pub armor_broken: Event,
    /// On fire, in proportion (Counter-Strike 2).
    pub burning: Event,
    /// In smoke, in proportion (Counter-Strike 2).
    pub smoked: Event,
    /// Buy time before a round (Counter-Strike 2).
    pub freeze_time: Event,
    /// The round starts: a short flash (Counter-Strike 2).
    pub round_start: Event,
    /// The weapon in hand is being reloaded (Counter-Strike 2).
    pub reloading: Event,
    /// The magazine of the weapon in hand is nearly empty, blinking (Counter-Strike 2).
    pub low_ammo: Event,
    /// Mana is low (Dota 2).
    pub low_mana: Event,
    /// The ultimate can be cast again: a short flash (Dota 2).
    pub ultimate_ready: Event,
    /// The hero is back after dying: a short flash (Dota 2).
    pub respawned: Event,
    /// Roshan is back: a short flash (Dota 2).
    pub roshan: Event,
    /// Day turns to night, or night to day: a short flash (Dota 2).
    pub day_night: Event,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            health_bar: true,
            damage: Event::on(255, 0, 0),
            flashbang: Event::on(255, 255, 255),
            bomb: Event::on(255, 0, 0),
            defused: Event::on(0, 200, 255),
            exploded: Event::on(255, 120, 0),
            won: Event::on(0, 120, 255),
            lost: Event::on(160, 0, 200),
            dead: Event::on(50, 0, 0),
            armor_broken: Event::off(0, 120, 255),
            burning: Event::off(255, 80, 0),
            smoked: Event::off(140, 140, 140),
            freeze_time: Event::off(255, 220, 0),
            round_start: Event::off(0, 220, 40),
            reloading: Event::off(255, 255, 0),
            low_ammo: Event::off(255, 150, 0),
            low_mana: Event::off(30, 80, 255),
            ultimate_ready: Event::off(255, 200, 0),
            respawned: Event::off(0, 220, 40),
            roshan: Event::off(200, 0, 0),
            day_night: Event::off(80, 80, 255),
        }
    }
}

/// How long the flash of a hit lasts.
const HURT_FOR: Duration = Duration::from_millis(350);
/// How long the other short flashes last.
const PULSE_FOR: Duration = Duration::from_millis(800);
/// Health must fall by more than this (a fraction) to count as a hit.
const HIT_MIN: f32 = 0.005;
/// The magazine counts as nearly empty at this share or less.
const LOW_AMMO: f32 = 0.25;
/// Mana counts as low at this share or less.
const LOW_MANA: f32 = 0.2;
/// Half a blink of the nearly empty magazine, in milliseconds.
const AMMO_BLINK_MS: u64 = 500;

/// The colour of a health level: red, through yellow, to green.
pub fn health_color(health: f32) -> Rgb {
    let red = Rgb::new(255, 0, 0);
    let yellow = Rgb::new(255, 200, 0);
    let green = Rgb::new(0, 220, 40);
    let h = health.clamp(0.0, 1.0);
    if h < 0.5 { red.lerp(yellow, h * 2.0) } else { yellow.lerp(green, (h - 0.5) * 2.0) }
}

/// Half a blink of the bomb, in milliseconds, by the seconds left.
fn blink_half_ms(seconds_left: Option<f32>) -> u64 {
    match seconds_left {
        Some(s) if s <= 10.0 => 300,
        Some(s) if s <= 20.0 => 400,
        _ => 500,
    }
}

/// A short flash that something started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pulse {
    Hurt,
    ArmorBroken,
    RoundStart,
    UltimateReady,
    Respawned,
    Roshan,
    DayNight,
}

const PULSES: [Pulse; 7] = [
    Pulse::Hurt,
    Pulse::ArmorBroken,
    Pulse::RoundStart,
    Pulse::UltimateReady,
    Pulse::Respawned,
    Pulse::Roshan,
    Pulse::DayNight,
];

impl Pulse {
    fn slot(self) -> usize {
        PULSES.iter().position(|p| *p == self).unwrap_or(0)
    }

    fn length(self) -> Duration {
        if self == Pulse::Hurt { HURT_FOR } else { PULSE_FOR }
    }
}

/// What changes over time: remembers the message before, to see a hit or a change, and when the blinking began.
pub struct Tracker {
    epoch: Instant,
    last: Option<GameState>,
    pulses: [Option<Instant>; PULSES.len()],
}

impl Tracker {
    pub fn new(now: Instant) -> Self {
        Self { epoch: now, last: None, pulses: [None; PULSES.len()] }
    }

    /// Nothing is known about the player any more (the game stopped sending).
    pub fn forget(&mut self) {
        self.last = None;
        self.pulses = [None; PULSES.len()];
    }

    /// A new message: did something start that deserves a short flash?
    pub fn observe(&mut self, state: &GameState, now: Instant) {
        if let Some(last) = self.last {
            let (old, new) = (last.extra, state.extra);
            let mut start = |pulse: Pulse| self.pulses[pulse.slot()] = Some(now);
            if state.health < last.health - HIT_MIN {
                start(Pulse::Hurt);
            }
            if old.armor > 0.0 && new.armor == 0.0 && state.health > 0.0 {
                start(Pulse::ArmorBroken);
            }
            if old.phase == RoundPhase::FreezeTime && new.phase == RoundPhase::Live {
                start(Pulse::RoundStart);
            }
            if old.ultimate == Ultimate::Cooldown && new.ultimate == Ultimate::Ready {
                start(Pulse::UltimateReady);
            }
            if state.game == Game::Dota2 && last.health <= 0.0 && state.health > 0.0 {
                start(Pulse::Respawned);
            }
            if old.roshan_alive == Some(false) && new.roshan_alive == Some(true) {
                start(Pulse::Roshan);
            }
            if matches!((old.night, new.night), (Some(a), Some(b)) if a != b) {
                start(Pulse::DayNight);
            }
        }
        self.last = Some(*state);
    }

    fn pulsing(&self, pulse: Pulse, now: Instant) -> bool {
        self.pulses[pulse.slot()].is_some_and(|at| now.saturating_duration_since(at) < pulse.length())
    }

    /// Whether a blink of this half length is in its lit half.
    fn blink_on(&self, half_ms: u64, now: Instant) -> bool {
        let ms = now.saturating_duration_since(self.epoch).as_millis() as u64;
        (ms / half_ms).is_multiple_of(2)
    }

    /// The colours to show now. A GameSense game whose colour handlers PeriHub uses draws them. Otherwise the first
    /// of these that applies wins: a hit, the armour breaking, a flashbang, burning, smoke, the end of the round,
    /// the bomb, the buy time, a short flash of something that started, the player being dead, a reload or a nearly
    /// empty magazine, low mana, and then the health bar.
    pub fn scene(&self, state: &GameState, events: &Events, now: Instant) -> Scene {
        if !state.layers.is_empty() {
            return state.layers.scene(now);
        }
        let flash = |event: Event, pulse: Pulse| {
            (event.enabled && self.pulsing(pulse, now)).then(|| Scene::uniform(event.color))
        };
        if let Some(scene) =
            flash(events.damage, Pulse::Hurt).or_else(|| flash(events.armor_broken, Pulse::ArmorBroken))
        {
            return scene;
        }
        if events.flashbang.enabled && state.flashed > 0.05 {
            return Scene::uniform(events.flashbang.color.scale(state.flashed));
        }
        if events.burning.enabled && state.extra.burning > 0.05 {
            return Scene::uniform(events.burning.color.scale(state.extra.burning));
        }
        if events.smoked.enabled && state.extra.smoked > 0.05 {
            return Scene::uniform(events.smoked.color.scale(state.extra.smoked));
        }
        match state.round_end {
            Some(RoundEnd::Won) if events.won.enabled => return Scene::uniform(events.won.color),
            Some(RoundEnd::Lost) if events.lost.enabled => return Scene::uniform(events.lost.color),
            _ => {}
        }
        match state.bomb {
            Bomb::Planted(seconds) if events.bomb.enabled => {
                if self.blink_on(blink_half_ms(seconds), now) {
                    return Scene::uniform(events.bomb.color);
                }
            }
            Bomb::Defused if events.defused.enabled => return Scene::uniform(events.defused.color),
            Bomb::Exploded if events.exploded.enabled => return Scene::uniform(events.exploded.color),
            _ => {}
        }
        if events.freeze_time.enabled && state.extra.phase == RoundPhase::FreezeTime {
            return Scene::uniform(events.freeze_time.color);
        }
        if let Some(scene) = flash(events.round_start, Pulse::RoundStart)
            .or_else(|| flash(events.ultimate_ready, Pulse::UltimateReady))
            .or_else(|| flash(events.respawned, Pulse::Respawned))
            .or_else(|| flash(events.roshan, Pulse::Roshan))
            .or_else(|| flash(events.day_night, Pulse::DayNight))
        {
            return scene;
        }
        if state.health <= 0.0 && events.dead.enabled {
            return Scene::uniform(events.dead.color);
        }
        if state.health > 0.0 {
            if events.reloading.enabled && state.extra.reloading {
                return Scene::uniform(events.reloading.color);
            }
            if events.low_ammo.enabled
                && state.extra.ammo.is_some_and(|ammo| ammo <= LOW_AMMO)
                && self.blink_on(AMMO_BLINK_MS, now)
            {
                return Scene::uniform(events.low_ammo.color);
            }
            if events.low_mana.enabled && state.extra.mana.is_some_and(|mana| mana <= LOW_MANA) {
                return Scene::uniform(events.low_mana.color);
            }
        }
        if !events.health_bar {
            return Scene::uniform(Rgb::BLACK);
        }
        let color = health_color(state.health);
        let lit = (state.health * ZONES as f32).ceil() as usize;
        Scene { zones: std::array::from_fn(|i| if i < lit { color } else { Rgb::BLACK }), one: color }
    }

    /// When the scene changes by itself (a flash ends, the bomb blinks), if it does.
    pub fn next_change(&self, state: &GameState, events: &Events, now: Instant) -> Option<Duration> {
        let mut next: Option<Duration> = state.layers.next_change(now);
        let mut soonest = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        let enabled = |pulse: Pulse| match pulse {
            Pulse::Hurt => events.damage.enabled,
            Pulse::ArmorBroken => events.armor_broken.enabled,
            Pulse::RoundStart => events.round_start.enabled,
            Pulse::UltimateReady => events.ultimate_ready.enabled,
            Pulse::Respawned => events.respawned.enabled,
            Pulse::Roshan => events.roshan.enabled,
            Pulse::DayNight => events.day_night.enabled,
        };
        for pulse in PULSES {
            if let Some(at) = self.pulses[pulse.slot()]
                && enabled(pulse)
                && self.pulsing(pulse, now)
            {
                soonest((at + pulse.length()).saturating_duration_since(now));
            }
        }
        let blink = |half: u64| {
            let ms = now.saturating_duration_since(self.epoch).as_millis() as u64;
            Duration::from_millis(half - ms % half)
        };
        if let Bomb::Planted(seconds) = state.bomb
            && events.bomb.enabled
        {
            soonest(blink(blink_half_ms(seconds)));
        }
        if events.low_ammo.enabled && state.extra.ammo.is_some_and(|ammo| ammo <= LOW_AMMO) {
            soonest(blink(AMMO_BLINK_MS));
        }
        next
    }
}

/// What the preview shows: the health falling, a hit, the bomb, a won round. Each step with how long it lasts.
pub fn preview_script() -> Vec<(Duration, GameState)> {
    let at = |health: f32| GameState::at(Game::Cs2, health);
    let step = |ms: u64, state: GameState| (Duration::from_millis(ms), state);
    vec![
        step(700, at(1.0)),
        step(700, at(0.75)),
        // The hit is seen by the fall from 0.75 to 0.5.
        step(900, at(0.5)),
        step(700, at(0.25)),
        step(1800, GameState { bomb: Bomb::Planted(Some(30.0)), ..at(0.25) }),
        step(900, GameState { bomb: Bomb::Defused, ..at(0.25) }),
        step(1200, GameState { round_end: Some(RoundEnd::Won), ..at(0.25) }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_lighting::layers::{Layer, Layers};
    use crate::game_lighting::state::Extra;

    fn state(health: f32) -> GameState {
        GameState::at(Game::Cs2, health)
    }

    fn with(extra: Extra) -> GameState {
        GameState { extra, ..state(1.0) }
    }

    #[test]
    fn the_health_bar_lights_zones_in_proportion() {
        let t = Tracker::new(Instant::now());
        let now = Instant::now();
        let full = t.scene(&state(1.0), &Events::default(), now);
        assert!(full.zones.iter().all(|c| *c == health_color(1.0)));
        let half = t.scene(&state(0.5), &Events::default(), now);
        assert_eq!(half.zones.iter().filter(|c| **c != Rgb::BLACK).count(), 4);
        assert_eq!(half.zones[3], health_color(0.5));
        assert_eq!(half.zones[4], Rgb::BLACK);
        // A little health still lights one zone.
        let low = t.scene(&state(0.02), &Events::default(), now);
        assert_eq!(low.zones.iter().filter(|c| **c != Rgb::BLACK).count(), 1);
    }

    #[test]
    fn health_goes_from_red_to_green() {
        assert_eq!(health_color(0.0), Rgb::new(255, 0, 0));
        assert_eq!(health_color(1.0), Rgb::new(0, 220, 40));
    }

    #[test]
    fn a_hit_flashes_and_then_the_bar_comes_back() {
        let start = Instant::now();
        let mut t = Tracker::new(start);
        let events = Events::default();
        t.observe(&state(1.0), start);
        t.observe(&state(0.8), start);
        assert_eq!(t.scene(&state(0.8), &events, start).one, events.damage.color);
        assert!(t.next_change(&state(0.8), &events, start).is_some());
        let later = start + HURT_FOR + Duration::from_millis(1);
        assert_eq!(t.scene(&state(0.8), &events, later).one, health_color(0.8));
        // Healing, or the first message, is no hit.
        t.observe(&state(1.0), later);
        assert!(!t.pulsing(Pulse::Hurt, later));
    }

    #[test]
    fn events_can_be_turned_off() {
        let start = Instant::now();
        let mut t = Tracker::new(start);
        let mut events = Events::default();
        events.damage.enabled = false;
        t.observe(&state(1.0), start);
        t.observe(&state(0.5), start);
        assert_eq!(t.scene(&state(0.5), &events, start).one, health_color(0.5));
        events.health_bar = false;
        assert_eq!(t.scene(&state(0.5), &events, start), Scene::uniform(Rgb::BLACK));
    }

    #[test]
    fn the_round_result_comes_before_the_bomb_and_the_bomb_before_the_bar() {
        let t = Tracker::new(Instant::now());
        let now = t.epoch;
        let events = Events::default();
        let over = GameState { bomb: Bomb::Exploded, round_end: Some(RoundEnd::Lost), ..state(0.9) };
        assert_eq!(t.scene(&over, &events, now).one, events.lost.color);
        let exploded = GameState { bomb: Bomb::Exploded, ..state(0.9) };
        assert_eq!(t.scene(&exploded, &events, now).one, events.exploded.color);
        let dead = state(0.0);
        assert_eq!(t.scene(&dead, &events, now).one, events.dead.color);
    }

    #[test]
    fn the_planted_bomb_blinks_faster_near_the_end() {
        let start = Instant::now();
        let t = Tracker::new(start);
        let events = Events::default();
        let planted = |s: f32| GameState { bomb: Bomb::Planted(Some(s)), ..state(1.0) };
        assert_eq!(t.scene(&planted(30.0), &events, start).one, events.bomb.color);
        let off = start + Duration::from_millis(500);
        assert_eq!(t.scene(&planted(30.0), &events, off).one, health_color(1.0));
        // At 300 ms the slow blink is still on, the last-seconds one is already off.
        let at = start + Duration::from_millis(300);
        assert_eq!(t.scene(&planted(30.0), &events, at).one, events.bomb.color);
        assert_eq!(t.scene(&planted(5.0), &events, at).one, health_color(1.0));
        assert_eq!(t.next_change(&planted(30.0), &events, start), Some(Duration::from_millis(500)));
    }

    #[test]
    fn a_flashbang_whitens_in_proportion() {
        let t = Tracker::new(Instant::now());
        let blinded = GameState { flashed: 0.5, ..state(1.0) };
        let scene = t.scene(&blinded, &Events::default(), t.epoch);
        assert_eq!(scene.one, Rgb::WHITE.scale(0.5));
    }

    #[test]
    fn the_preview_has_a_hit_the_bomb_and_a_result() {
        let script = preview_script();
        assert!(script.windows(2).any(|w| w[1].1.health < w[0].1.health));
        assert!(script.iter().any(|(_, s)| matches!(s.bomb, Bomb::Planted(_))));
        assert!(script.iter().any(|(_, s)| s.round_end.is_some()));
    }

    #[test]
    fn an_old_settings_file_loads_with_the_new_events_off() {
        // Saved before the events below existed: only the first ones are there.
        let old = r##"{"health_bar": false, "damage": {"enabled": false, "color": "#00ff00"}, "dead": {"enabled": true, "color": "#010203"}}"##;
        let events: Events = serde_json::from_str(old).unwrap();
        assert!(!events.health_bar);
        assert!(!events.damage.enabled);
        assert_eq!(events.damage.color, Rgb::new(0, 255, 0));
        assert_eq!(events.dead.color, Rgb::new(1, 2, 3));
        // What the file did not say keeps the default, the old events on and the new ones off.
        assert_eq!(events.flashbang, Events::default().flashbang);
        assert!(events.flashbang.enabled);
        for new in [
            events.armor_broken,
            events.burning,
            events.smoked,
            events.freeze_time,
            events.round_start,
            events.reloading,
            events.low_ammo,
            events.low_mana,
            events.ultimate_ready,
            events.respawned,
            events.roshan,
            events.day_night,
        ] {
            assert!(!new.enabled);
        }
        // An empty file is the defaults, and what is saved loads back.
        assert_eq!(serde_json::from_str::<Events>("{}").unwrap(), Events::default());
        let saved = serde_json::to_string(&Events::default()).unwrap();
        assert_eq!(serde_json::from_str::<Events>(&saved).unwrap(), Events::default());
    }

    fn enabled() -> Events {
        let mut e = Events::default();
        for event in [
            &mut e.armor_broken,
            &mut e.burning,
            &mut e.smoked,
            &mut e.freeze_time,
            &mut e.round_start,
            &mut e.reloading,
            &mut e.low_ammo,
            &mut e.low_mana,
            &mut e.ultimate_ready,
            &mut e.respawned,
            &mut e.roshan,
            &mut e.day_night,
        ] {
            event.enabled = true;
        }
        e
    }

    #[test]
    fn the_new_events_do_nothing_until_they_are_turned_on() {
        let t = Tracker::new(Instant::now());
        let busy = with(Extra {
            burning: 1.0,
            smoked: 1.0,
            reloading: true,
            ammo: Some(0.0),
            mana: Some(0.0),
            phase: RoundPhase::FreezeTime,
            ..Extra::default()
        });
        assert_eq!(t.scene(&busy, &Events::default(), t.epoch), t.scene(&state(1.0), &Events::default(), t.epoch));
    }

    #[test]
    fn burning_smoke_reloading_and_the_buy_time_show_while_they_last() {
        let t = Tracker::new(Instant::now());
        let events = enabled();
        let burning = with(Extra { burning: 0.5, ..Extra::default() });
        assert_eq!(t.scene(&burning, &events, t.epoch).one, events.burning.color.scale(0.5));
        let smoked = with(Extra { smoked: 1.0, ..Extra::default() });
        assert_eq!(t.scene(&smoked, &events, t.epoch).one, events.smoked.color);
        let reloading = with(Extra { reloading: true, ..Extra::default() });
        assert_eq!(t.scene(&reloading, &events, t.epoch).one, events.reloading.color);
        let freeze = with(Extra { phase: RoundPhase::FreezeTime, ..Extra::default() });
        assert_eq!(t.scene(&freeze, &events, t.epoch).one, events.freeze_time.color);
        // The flashbang is stronger than smoke; a dead player reloads nothing.
        let both = GameState { flashed: 1.0, ..smoked };
        assert_eq!(t.scene(&both, &events, t.epoch).one, events.flashbang.color);
        let dead = GameState { health: 0.0, ..reloading };
        assert_eq!(t.scene(&dead, &events, t.epoch).one, events.dead.color);
    }

    #[test]
    fn a_nearly_empty_magazine_blinks_and_low_mana_stays() {
        let t = Tracker::new(Instant::now());
        let events = enabled();
        let low = with(Extra { ammo: Some(0.2), ..Extra::default() });
        assert_eq!(t.scene(&low, &events, t.epoch).one, events.low_ammo.color);
        let off = t.epoch + Duration::from_millis(AMMO_BLINK_MS + 10);
        assert_eq!(t.scene(&low, &events, off).one, health_color(1.0));
        assert_eq!(t.next_change(&low, &events, t.epoch), Some(Duration::from_millis(AMMO_BLINK_MS)));
        let enough = with(Extra { ammo: Some(0.5), ..Extra::default() });
        assert_eq!(t.scene(&enough, &events, t.epoch).one, health_color(1.0));
        assert_eq!(t.next_change(&enough, &events, t.epoch), None);
        let mana = with(Extra { mana: Some(0.1), ..Extra::default() });
        assert_eq!(t.scene(&mana, &events, off).one, events.low_mana.color);
    }

    #[test]
    fn changes_start_short_flashes() {
        let start = Instant::now();
        let events = enabled();
        let mut t = Tracker::new(start);
        let before = with(Extra {
            armor: 1.0,
            phase: RoundPhase::FreezeTime,
            ultimate: Ultimate::Cooldown,
            night: Some(false),
            roshan_alive: Some(false),
            ..Extra::default()
        });
        t.observe(&before, start);
        let after = with(Extra {
            armor: 0.0,
            phase: RoundPhase::Live,
            ultimate: Ultimate::Ready,
            night: Some(true),
            roshan_alive: Some(true),
            ..Extra::default()
        });
        t.observe(&after, start);
        for pulse in [Pulse::ArmorBroken, Pulse::RoundStart, Pulse::UltimateReady, Pulse::Roshan, Pulse::DayNight] {
            assert!(t.pulsing(pulse, start), "{pulse:?}");
        }
        assert!(!t.pulsing(Pulse::Respawned, start));
        // The first of them that applies shows, then the next, and then the bar comes back.
        assert_eq!(t.scene(&after, &events, start).one, events.armor_broken.color);
        let later = start + PULSE_FOR + Duration::from_millis(1);
        assert_eq!(t.scene(&after, &events, later).one, health_color(1.0));
        // A message that repeats the same thing starts nothing.
        t.observe(&after, later);
        assert!(!t.pulsing(Pulse::ArmorBroken, later));
        assert!(t.next_change(&after, &events, start).is_some());
    }

    #[test]
    fn a_hero_back_from_the_dead_flashes_but_a_player_in_counter_strike_does_not() {
        let start = Instant::now();
        let events = enabled();
        let mut dota = Tracker::new(start);
        let dead = GameState::at(Game::Dota2, 0.0);
        dota.observe(&dead, start);
        dota.observe(&GameState::at(Game::Dota2, 1.0), start);
        assert_eq!(dota.scene(&GameState::at(Game::Dota2, 1.0), &events, start).one, events.respawned.color);
        let mut cs2 = Tracker::new(start);
        cs2.observe(&state(0.0), start);
        cs2.observe(&state(1.0), start);
        assert!(!cs2.pulsing(Pulse::Respawned, start));
    }

    #[test]
    fn layers_from_a_gamesense_game_replace_the_scene() {
        let now = Instant::now();
        let t = Tracker::new(now);
        let mut layers = Layers::default();
        layers.push(Layer { color: Rgb::new(9, 8, 7), fill: None, flash: None }, true);
        let state = GameState { layers, ..GameState::at(Game::GameSense, 1.0) };
        assert_eq!(t.scene(&state, &Events::default(), now).one, Rgb::new(9, 8, 7));
    }
}
