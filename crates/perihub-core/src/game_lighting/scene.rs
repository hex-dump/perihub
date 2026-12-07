//! From what a game says to colours.
//!
//! One `Scene` is what a device shows: eight zones, left to right (a keyboard's lighting zones, and the health bar
//! across them), and one colour for the devices that have only one. The events are the ones a game tells about: the
//! player's colour for each is the user's to change (see [`Events`]), as in the apps of the brands.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::state::{Bomb, GameState, RoundEnd};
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
}

/// What each event looks like, by the user's choice. Without any of them the lights only show the health bar.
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
        }
    }
}

/// How long the flash of a hit lasts.
const HURT_FOR: Duration = Duration::from_millis(350);
/// Health must fall by more than this (a fraction) to count as a hit.
const HIT_MIN: f32 = 0.005;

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

/// What changes over time: remembers the health before, to see a hit, and when the blinking began.
pub struct Tracker {
    epoch: Instant,
    last_health: Option<f32>,
    hurt_at: Option<Instant>,
}

impl Tracker {
    pub fn new(now: Instant) -> Self {
        Self { epoch: now, last_health: None, hurt_at: None }
    }

    /// Nothing is known about the player any more (the game stopped sending).
    pub fn forget(&mut self) {
        self.last_health = None;
        self.hurt_at = None;
    }

    /// A new message: was the player hurt?
    pub fn observe(&mut self, state: &GameState, now: Instant) {
        if let Some(last) = self.last_health
            && state.health < last - HIT_MIN
        {
            self.hurt_at = Some(now);
        }
        self.last_health = Some(state.health);
    }

    fn hurt(&self, now: Instant) -> bool {
        self.hurt_at.is_some_and(|at| now.saturating_duration_since(at) < HURT_FOR)
    }

    /// The colours to show now. The first of these that applies wins: a hit, a flashbang, the end of the round,
    /// the bomb, the player being dead, and then the health bar.
    pub fn scene(&self, state: &GameState, events: &Events, now: Instant) -> Scene {
        if events.damage.enabled && self.hurt(now) {
            return Scene::uniform(events.damage.color);
        }
        if events.flashbang.enabled && state.flashed > 0.05 {
            return Scene::uniform(events.flashbang.color.scale(state.flashed));
        }
        match state.round_end {
            Some(RoundEnd::Won) if events.won.enabled => return Scene::uniform(events.won.color),
            Some(RoundEnd::Lost) if events.lost.enabled => return Scene::uniform(events.lost.color),
            _ => {}
        }
        match state.bomb {
            Bomb::Planted(seconds) if events.bomb.enabled => {
                let half = blink_half_ms(seconds);
                let ms = now.saturating_duration_since(self.epoch).as_millis() as u64;
                if (ms / half).is_multiple_of(2) {
                    return Scene::uniform(events.bomb.color);
                }
            }
            Bomb::Defused if events.defused.enabled => return Scene::uniform(events.defused.color),
            Bomb::Exploded if events.exploded.enabled => return Scene::uniform(events.exploded.color),
            _ => {}
        }
        if state.health <= 0.0 && events.dead.enabled {
            return Scene::uniform(events.dead.color);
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
        let mut next: Option<Duration> = None;
        let mut soonest = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        if events.damage.enabled
            && let Some(at) = self.hurt_at
            && self.hurt(now)
        {
            soonest((at + HURT_FOR).saturating_duration_since(now));
        }
        if let Bomb::Planted(seconds) = state.bomb
            && events.bomb.enabled
        {
            let half = blink_half_ms(seconds);
            let ms = now.saturating_duration_since(self.epoch).as_millis() as u64;
            soonest(Duration::from_millis(half - ms % half));
        }
        next
    }
}

/// What the preview shows: the health falling, a hit, the bomb, a won round. Each step with how long it lasts.
pub fn preview_script() -> Vec<(Duration, GameState)> {
    use super::state::Game;
    let at = |health: f32| GameState { game: Game::Cs2, health, flashed: 0.0, bomb: Bomb::None, round_end: None };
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
    use crate::game_lighting::state::Game;

    fn state(health: f32) -> GameState {
        GameState { game: Game::Cs2, health, flashed: 0.0, bomb: Bomb::None, round_end: None }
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
        assert!(!t.hurt(later));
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
}
