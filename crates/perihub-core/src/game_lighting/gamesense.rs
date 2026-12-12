//! The GameSense HTTP API, the part PeriHub answers: the games that speak it and the colour handlers they bind.
//!
//! The wire format comes from SteelSeries' public GameSense SDK documentation (sending game events, writing
//! handlers in JSON, JSON colour handlers); nothing is copied from it. A game registers or binds events, sends their
//! values, and keeps the session alive with heartbeats. PeriHub keeps what each game said, draws the colour
//! handlers it can on the devices it drives (see [`Layers`]), and ignores the rest without an error: screen
//! (OLED) and tactile handlers, GoLisp, and the per-key bitmap of a whole keyboard.
//!
//! What PeriHub answers to: `game_metadata`, `register_game_event`, `bind_game_event`, `game_event`,
//! `multiple_game_events`, `game_heartbeat`, `stop_game`, `remove_game_event` and `remove_game`. Anything else is a 404.

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use super::layers::{Flash, Layer, Layers};
use super::state::{Game, GameState};
use crate::color::Rgb;

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

/// Games kept at once, events per game and handlers read per event: a game that sends more is not believed.
const MAX_GAMES: usize = 16;
const MAX_EVENTS: usize = 64;
const MAX_HANDLERS: usize = 16;
/// How deep a colour or a rate may nest ranges.
const MAX_DEPTH: usize = 4;
/// The most context data (`frame`) kept per event, as JSON text.
const MAX_FRAME: usize = 16 * 1024;
/// A game is taken to be closed after this long without an event or heartbeat, unless it asked for another time.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
const TIMEOUT_RANGE: (u64, u64) = (1000, 60_000);
/// The event whose value PeriHub draws itself when the game gives it no colour handler.
const HEALTH: &str = "HEALTH";

/// A number that depends on the event's value: one for all, or one per range of values.
#[derive(Debug, Clone, PartialEq)]
enum Num {
    Fixed(f64),
    Ranges(Vec<(i64, i64, Num)>),
}

impl Num {
    fn parse(v: &Value, key: &str, depth: usize) -> Option<Self> {
        if depth > MAX_DEPTH {
            return None;
        }
        match v {
            Value::Number(n) => n.as_f64().map(Num::Fixed),
            Value::Array(items) => Some(Num::Ranges(
                items
                    .iter()
                    .filter_map(|item| {
                        Some((
                            item["low"].as_i64()?,
                            item["high"].as_i64()?,
                            Num::parse(item.get(key)?, key, depth + 1)?,
                        ))
                    })
                    .collect(),
            )),
            _ => None,
        }
    }

    /// The number for a value; a value outside every range gives 0.
    fn at(&self, value: i64) -> f64 {
        match self {
            Num::Fixed(n) => *n,
            Num::Ranges(ranges) => ranges
                .iter()
                .find(|(low, high, _)| (*low..=*high).contains(&value))
                .map_or(0.0, |(_, _, n)| n.at(value)),
        }
    }
}

/// How a handler's colour follows the value.
#[derive(Debug, Clone, PartialEq)]
enum Paint {
    Static(Rgb),
    /// From the colour at 0 to the colour at 100, over the event's range.
    Gradient(Rgb, Rgb),
    Ranges(Vec<(i64, i64, Paint)>),
    /// The colour comes with the event, in its context data, under this key.
    Context(String),
}

fn rgb(v: &Value) -> Option<Rgb> {
    let channel = |key: &str| v.get(key)?.as_i64().map(|c| c.clamp(0, 255) as u8);
    Some(Rgb::new(channel("red")?, channel("green")?, channel("blue")?))
}

impl Paint {
    fn parse(v: &Value, depth: usize) -> Option<Self> {
        if depth > MAX_DEPTH {
            return None;
        }
        if let Some(items) = v.as_array() {
            return Some(Paint::Ranges(
                items
                    .iter()
                    .filter_map(|item| {
                        Some((
                            item["low"].as_i64()?,
                            item["high"].as_i64()?,
                            Paint::parse(item.get("color")?, depth + 1)?,
                        ))
                    })
                    .collect(),
            ));
        }
        if let Some(gradient) = v.get("gradient") {
            return Some(Paint::Gradient(rgb(gradient.get("zero")?)?, rgb(gradient.get("hundred")?)?));
        }
        rgb(v).map(Paint::Static)
    }

    /// The colour for a value of an event that ranges over `range`. A static colour is black for a value of 0, but
    /// only at the top: inside a range it is the range's colour.
    fn at(&self, value: i64, range: (i64, i64), frame: Option<&Value>, top: bool) -> Rgb {
        match self {
            Paint::Static(color) => {
                if top && value == 0 {
                    Rgb::BLACK
                } else {
                    *color
                }
            }
            Paint::Gradient(zero, hundred) => {
                let (min, max) = (range.0 as f64, range.1 as f64);
                let t = if max > min { ((value as f64 - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
                zero.lerp(*hundred, t as f32)
            }
            Paint::Ranges(ranges) => ranges
                .iter()
                .find(|(low, high, _)| (*low..=*high).contains(&value))
                .map_or(Rgb::BLACK, |(_, _, paint)| paint.at(value, range, frame, false)),
            Paint::Context(key) => frame.and_then(|f| f.get(key)).and_then(rgb).unwrap_or(Rgb::BLACK),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The whole zone.
    Color,
    /// A bar that fills in proportion to the value.
    Percent,
}

/// A colour handler of an event, reduced to what PeriHub draws.
#[derive(Debug, Clone, PartialEq)]
struct Handler {
    mode: Mode,
    paint: Paint,
    frequency: Option<Num>,
    limit: Option<Num>,
}

/// A handler is a colour handler when it has one of the colour modes; screen and tactile handlers are not, and
/// are left out. `count` needs a zone of known size and is drawn as `color` (the documentation says the same for a
/// device without per-key lighting).
fn parse_handler(v: &Value) -> Option<(Handler, bool)> {
    let decoded;
    let v = if let Some(raw) = v.as_str() {
        decoded = serde_json::from_str::<Value>(raw).ok()?;
        &decoded
    } else {
        v
    };
    let mode = match v.get("mode")?.as_str()? {
        "color" | "count" => Mode::Color,
        "percent" => Mode::Percent,
        "context-color" => Mode::Color,
        _ => return None,
    };
    let paint = if v["mode"] == "context-color" {
        Paint::Context(v.get("context-frame-key")?.as_str()?.to_owned())
    } else {
        Paint::parse(v.get("color")?, 0)?
    };
    let rate = v.get("rate");
    let frequency = rate.and_then(|r| Num::parse(r.get("frequency")?, "frequency", 0));
    let limit = rate.and_then(|r| Num::parse(r.get("repeat_limit")?, "repeat_limit", 0));
    let device = v.get("device-type").and_then(Value::as_str).unwrap_or_default();
    // A handler for a keyboard is the best fit for the zones PeriHub has.
    let keyboard = device == "keyboard" || device.starts_with("rgb-per-key");
    Some((Handler { mode, paint, frequency, limit }, keyboard))
}

/// The handler PeriHub draws among those a game bound for an event.
fn choose_handler(handlers: &[Value]) -> Option<Handler> {
    let parsed: Vec<_> = handlers.iter().take(MAX_HANDLERS).filter_map(parse_handler).collect();
    let at = parsed.iter().position(|(_, keyboard)| *keyboard).unwrap_or(0);
    parsed.into_iter().nth(at).map(|(handler, _)| handler)
}

struct GsEvent {
    name: String,
    min: i64,
    max: i64,
    handler: Option<Handler>,
    value: Option<i64>,
    frame: Option<Value>,
    changed: Instant,
    /// The flash in progress: its frequency, repeat limit and when it began.
    flash: Option<(f64, Option<u32>, Instant)>,
}

impl GsEvent {
    fn new(name: &str, now: Instant) -> Self {
        Self {
            name: name.to_owned(),
            min: 0,
            max: 100,
            handler: None,
            value: None,
            frame: None,
            changed: now,
            flash: None,
        }
    }

    /// The share of the range the value is at, 0 to 1.
    fn fraction(&self, value: i64) -> f32 {
        ((value.clamp(self.min, self.max) as i128 - self.min as i128) as f64
            / (self.max as i128 - self.min as i128) as f64) as f32
    }

    fn layer(&self) -> Option<Layer> {
        let (handler, value) = (self.handler.as_ref()?, self.value?);
        let color = handler.paint.at(value, (self.min, self.max), self.frame.as_ref(), true);
        Some(Layer {
            color,
            fill: (handler.mode == Mode::Percent).then(|| self.fraction(value)),
            flash: self.flash.and_then(|(hz, limit, since)| Flash::new(hz, limit, since)),
        })
    }

    fn set(&mut self, value: Option<i64>, frame: Option<Value>, now: Instant) {
        if value.is_some() {
            self.value = value;
        }
        self.frame = frame.or_else(|| self.frame.take());
        self.changed = now;
        let wanted = self.handler.as_ref().zip(self.value).and_then(|(handler, value)| {
            let hz = handler.frequency.as_ref()?.at(value);
            let limit = handler.limit.as_ref().map(|l| l.at(value).max(0.0) as u32);
            (hz > 0.0).then_some((hz, limit))
        });
        // The flash goes on where it is while its frequency stays the same: a value that moves every moment must not
        // start it again each time.
        self.flash = match (wanted, self.flash) {
            (Some(now_spec), Some((hz, limit, since))) if now_spec == (hz, limit) => Some((hz, limit, since)),
            (Some((hz, limit)), _) => Some((hz, limit, now)),
            (None, _) => None,
        };
    }
}

struct GsGame {
    id: String,
    display: Option<String>,
    timeout: Duration,
    events: Vec<GsEvent>,
    /// The last event, or the last one since the game was stopped.
    last_event: Option<Instant>,
    /// Anything at all from the game: an event, a heartbeat, a registration.
    last_seen: Instant,
}

impl GsGame {
    fn new(id: &str, now: Instant) -> Self {
        Self {
            id: id.to_owned(),
            display: None,
            timeout: DEFAULT_TIMEOUT,
            events: Vec::new(),
            last_event: None,
            last_seen: now,
        }
    }

    fn event(&mut self, name: &str, now: Instant) -> Option<&mut GsEvent> {
        if let Some(at) = self.events.iter().position(|e| e.name == name) {
            return self.events.get_mut(at);
        }
        if self.events.len() >= MAX_EVENTS {
            return None;
        }
        self.events.push(GsEvent::new(name, now));
        self.events.last_mut()
    }

    /// What the game shows now, if it shows anything: the colour handlers, or else its health.
    fn state(&self) -> Option<GameState> {
        let mut layers = Layers::default();
        let latest = self.events.iter().filter(|e| e.handler.is_some() && e.value.is_some()).map(|e| e.changed).max();
        for event in &self.events {
            if event.handler.is_some() && event.value.is_some() {
                layers.mark_used();
            }
            if let Some(layer) = event.layer() {
                layers.push(layer, Some(event.changed) == latest);
            }
        }
        if layers.in_use() {
            return Some(GameState { layers, ..GameState::at(Game::GameSense, 1.0) });
        }
        let health = self.events.iter().find(|e| e.name == HEALTH)?;
        Some(GameState::at(Game::GameSense, health.fraction(health.value?)))
    }
}

/// One game, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameInfo {
    pub id: String,
    pub name: String,
    /// Seconds since the game's last event (none yet: it only registered).
    pub last_event_secs: Option<u64>,
    pub events: usize,
    /// The lights show this game now.
    pub driving: bool,
}

pub(super) enum Update {
    /// Nothing for the lights to look at.
    None,
    /// A game said it is still there.
    Heartbeat(String),
    /// What a game shows may have changed: ask [`Hub::live`].
    Changed,
}

/// What the games show now.
#[allow(clippy::large_enum_variant)]
pub(super) enum Live {
    /// This is what the most recent game shows, as of this moment, and for how long it is believed.
    Playing { state: GameState, at: Instant, timeout: Duration },
    /// No game shows anything.
    Idle,
}

#[derive(Default)]
pub(super) struct Hub {
    games: Vec<GsGame>,
}

fn body_data(v: &Value) -> Result<Value, &'static str> {
    match v {
        Value::String(raw) => serde_json::from_str(raw).map_err(|_| "400 Bad Request"),
        other => Ok(other.clone()),
    }
}

impl Hub {
    /// The game is known, or is made (the oldest is let go when there are too many).
    fn game(&mut self, id: &str, now: Instant) -> &mut GsGame {
        if let Some(at) = self.games.iter().position(|g| g.id == id) {
            return &mut self.games[at];
        }
        if self.games.len() >= MAX_GAMES
            && let Some(oldest) = (0..self.games.len()).min_by_key(|i| self.games[*i].last_seen)
        {
            self.games.remove(oldest);
        }
        self.games.push(GsGame::new(id, now));
        self.games.last_mut().expect("just pushed")
    }

    /// One request. `allowed` says whether PeriHub takes this game ID.
    pub fn request(
        &mut self,
        allowed: impl Fn(&str) -> bool,
        path: &str,
        body: &Value,
        now: Instant,
    ) -> Result<Update, &'static str> {
        let id = body["game"].as_str().filter(|id| valid_id(id)).ok_or("403 Forbidden")?;
        if !allowed(id) {
            return Err("403 Forbidden");
        }
        let event = body["event"].as_str();
        let named = || event.filter(|e| valid_id(e)).ok_or("400 Bad Request");
        match path {
            "/game_metadata" => {
                let game = self.game(id, now);
                game.last_seen = now;
                if let Some(name) = body["game_display_name"].as_str() {
                    let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
                    game.display = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
                }
                if let Some(ms) = body["deinitialize_timer_length_ms"].as_u64() {
                    game.timeout = Duration::from_millis(ms.clamp(TIMEOUT_RANGE.0, TIMEOUT_RANGE.1));
                }
                Ok(Update::None)
            }
            "/register_game_event" | "/bind_game_event" => {
                let name = named()?;
                let min = body["min_value"].as_i64().unwrap_or(0);
                let max = body["max_value"].as_i64().unwrap_or(100);
                let handlers = body["handlers"].as_array();
                if min >= max || (path == "/bind_game_event" && handlers.is_none_or(|h| h.is_empty())) {
                    return Err("400 Bad Request");
                }
                let game = self.game(id, now);
                game.last_seen = now;
                let event = game.event(name, now).ok_or("400 Bad Request")?;
                (event.min, event.max) = (min, max);
                if let Some(handlers) = handlers {
                    event.handler = choose_handler(handlers);
                }
                Ok(Update::Changed)
            }
            "/game_event" => {
                let name = named()?;
                let data = body_data(&body["data"])?;
                self.apply(id, name, &data, now)?;
                Ok(Update::Changed)
            }
            "/multiple_game_events" => {
                let events = body["events"].as_array().ok_or("400 Bad Request")?;
                let mut result = Ok(());
                for item in events.iter().take(MAX_EVENTS) {
                    let applied = item["event"]
                        .as_str()
                        .filter(|e| valid_id(e))
                        .ok_or("400 Bad Request")
                        .and_then(|name| self.apply(id, name, &body_data(&item["data"])?, now));
                    result = result.and(applied);
                }
                result.map(|()| Update::Changed)
            }
            "/game_heartbeat" => {
                if let Some(game) = self.games.iter_mut().find(|g| g.id == id) {
                    game.last_seen = now;
                }
                Ok(Update::Heartbeat(id.to_owned()))
            }
            "/stop_game" => {
                if let Some(game) = self.games.iter_mut().find(|g| g.id == id) {
                    game.last_event = None;
                    game.last_seen = now;
                }
                Ok(Update::Changed)
            }
            "/remove_game_event" => {
                let name = named()?;
                if let Some(game) = self.games.iter_mut().find(|g| g.id == id) {
                    game.events.retain(|e| e.name != name);
                }
                Ok(Update::Changed)
            }
            "/remove_game" => {
                self.games.retain(|g| g.id != id);
                Ok(Update::Changed)
            }
            _ => Err("404 Not Found"),
        }
    }

    /// An event of a game: its value, and its context data.
    fn apply(&mut self, id: &str, name: &str, data: &Value, now: Instant) -> Result<(), &'static str> {
        let game = self.games.iter_mut().find(|g| g.id == id).ok_or("409 Conflict")?;
        let event = game.events.iter_mut().find(|e| e.name == name).ok_or("409 Conflict")?;
        let value = data.get("value").and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)));
        let frame = data.get("frame").filter(|f| serde_json::to_string(f).is_ok_and(|text| text.len() <= MAX_FRAME));
        event.set(value, frame.cloned(), now);
        game.last_event = Some(now);
        game.last_seen = now;
        Ok(())
    }

    /// The game that sent an event last and has not been stopped, drawn as it is now.
    pub fn live(&self) -> Live {
        let latest = self.games.iter().filter(|g| g.last_event.is_some()).max_by_key(|g| g.last_event);
        match latest.and_then(|g| Some((g.state()?, g.last_event?, g.timeout))) {
            Some((state, at, timeout)) => Live::Playing { state, at, timeout },
            None => Live::Idle,
        }
    }

    /// The game's ID that the lights show now.
    fn driving(&self) -> Option<&str> {
        let latest = self.games.iter().filter(|g| g.last_event.is_some()).max_by_key(|g| g.last_event)?;
        latest.state().is_some().then_some(latest.id.as_str())
    }

    /// Every game that has said anything, for the page, newest first.
    pub fn info(&self, now: Instant) -> Vec<GameInfo> {
        let driving = self.driving();
        let mut games: Vec<&GsGame> = self.games.iter().collect();
        games.sort_by_key(|g| std::cmp::Reverse(g.last_seen));
        games
            .into_iter()
            .map(|g| GameInfo {
                id: g.id.clone(),
                name: g.display.clone().unwrap_or_else(|| g.id.clone()),
                last_event_secs: g.last_event.map(|at| now.saturating_duration_since(at).as_secs()),
                events: g.events.len(),
                driving: driving == Some(g.id.as_str()),
            })
            .collect()
    }

    /// A game's timeout, for the tests.
    #[cfg(test)]
    pub fn timeout_of(&self, id: &str) -> Option<Duration> {
        self.games.iter().find(|g| g.id == id).map(|g| g.timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    /// How many events the hub keeps for each game, by their ID.
    fn ids(hub: &Hub) -> HashMap<&str, usize> {
        hub.games.iter().map(|g| (g.id.as_str(), g.events.len())).collect()
    }

    // The requests below are written by hand from the formats of the public GameSense documentation (sending game
    // events, writing handlers in JSON, JSON colour handlers). They are not captures of a real game.

    const RED: Rgb = Rgb::new(255, 0, 0);
    const GREEN: Rgb = Rgb::new(0, 255, 0);

    fn all(_: &str) -> bool {
        true
    }

    fn send(hub: &mut Hub, path: &str, body: Value, now: Instant) -> Result<(), &'static str> {
        hub.request(all, path, &body, now).map(|_| ())
    }

    fn playing(hub: &Hub) -> GameState {
        match hub.live() {
            Live::Playing { state, .. } => state,
            Live::Idle => panic!("nothing is shown"),
        }
    }

    fn health_bar() -> Value {
        json!({
            "game": "ADVENTURE", "event": "HEALTH", "min_value": 0, "max_value": 100, "icon_id": 1,
            "handlers": [{
                "device-type": "keyboard", "zone": "function-keys", "mode": "percent",
                "color": {"gradient": {"zero": {"red": 255, "green": 0, "blue": 0}, "hundred": {"red": 0, "green": 255, "blue": 0}}}
            }]
        })
    }

    #[test]
    fn ids_are_the_documented_characters() {
        assert!(valid_id("MY_GAME-2"));
        for bad in ["", "my_game", "A B", "É", &"A".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_bound_percent_handler_draws_a_bar_in_the_gradient() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        send(
            &mut hub,
            "/game_metadata",
            json!({"game": "ADVENTURE", "game_display_name": "Adventure", "developer": "Me"}),
            now,
        )
        .unwrap();
        send(&mut hub, "/bind_game_event", health_bar(), now).unwrap();
        send(&mut hub, "/game_event", json!({"game": "ADVENTURE", "event": "HEALTH", "data": {"value": 50}}), now)
            .unwrap();
        let state = playing(&hub);
        assert!(!state.layers.is_empty());
        let scene = state.layers.scene(now);
        // Half the bar, halfway between red and green.
        assert_eq!(scene.zones.iter().filter(|c| **c != Rgb::BLACK).count(), 4);
        assert_eq!(scene.zones[0], RED.lerp(GREEN, 0.5));
        let info = hub.info(now);
        assert_eq!((info[0].name.as_str(), info[0].driving, info[0].last_event_secs), ("Adventure", true, Some(0)));
    }

    #[test]
    fn a_stringified_event_and_a_stringified_handler_are_read_too() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        let handler = json!({"device-type": "mouse", "zone": "logo", "mode": "color", "color": {"red": 0, "green": 0, "blue": 255}});
        send(
            &mut hub,
            "/bind_game_event",
            json!({"game": "G", "event": "SHIELD", "handlers": [handler.to_string()]}),
            now,
        )
        .unwrap();
        send(&mut hub, "/game_event", json!({"game": "G", "event": "SHIELD", "data": "{\"value\": 3}"}), now).unwrap();
        assert_eq!(playing(&hub).layers.scene(now).one, Rgb::new(0, 0, 255));
        // A static colour is black for 0.
        send(&mut hub, "/game_event", json!({"game": "G", "event": "SHIELD", "data": {"value": 0}}), now).unwrap();
        assert_eq!(playing(&hub).layers.scene(now).one, Rgb::BLACK);
    }

    #[test]
    fn ranges_give_a_colour_per_value() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        let handler = json!({"device-type": "keyboard", "zone": "function-keys", "mode": "color", "color": [
            {"low": 0, "high": 10, "color": {"red": 255, "green": 0, "blue": 0}},
            {"low": 11, "high": 100, "color": {"gradient": {"zero": {"red": 0, "green": 0, "blue": 0}, "hundred": {"red": 0, "green": 200, "blue": 0}}}}
        ]});
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "AIR", "handlers": [handler]}), now).unwrap();
        let at = |hub: &mut Hub, v: i64| {
            send(hub, "/game_event", json!({"game": "G", "event": "AIR", "data": {"value": v}}), now).unwrap();
            playing(hub).layers.scene(now).one
        };
        // The first range is red even at 0: a static colour inside a range is that range's colour.
        assert_eq!(at(&mut hub, 0), RED);
        assert_eq!(at(&mut hub, 10), RED);
        assert_eq!(at(&mut hub, 100), Rgb::new(0, 200, 0));
    }

    #[test]
    fn a_context_colour_comes_with_the_event() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        let handler = json!({"device-type": "rgb-3-zone", "zone": "one", "mode": "context-color", "context-frame-key": "zone-one-color"});
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "ZONE", "handlers": [handler]}), now).unwrap();
        let frame = json!({"zone-one-color": {"red": 0, "green": 255, "blue": 0}});
        send(&mut hub, "/game_event", json!({"game": "G", "event": "ZONE", "data": {"value": 1, "frame": frame}}), now)
            .unwrap();
        assert_eq!(playing(&hub).layers.scene(now).one, GREEN);
    }

    #[test]
    fn a_flash_follows_the_rate_and_keeps_going_while_the_rate_stays() {
        let (mut hub, start) = (Hub::default(), Instant::now());
        let handler = json!({"device-type": "keyboard", "zone": "function-keys", "mode": "color",
            "color": {"red": 255, "green": 0, "blue": 0},
            "rate": {"frequency": [{"low": 1, "high": 10, "frequency": 2}, {"low": 11, "high": 100, "frequency": 0}]}});
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "LOW", "handlers": [handler]}), start).unwrap();
        let event = |v: i64| json!({"game": "G", "event": "LOW", "data": {"value": v}});
        send(&mut hub, "/game_event", event(5), start).unwrap();
        let layers = playing(&hub).layers;
        assert_eq!(layers.scene(start).one, RED);
        assert_eq!(layers.scene(start + Duration::from_millis(300)).one, Rgb::BLACK);
        // A new value in the same range does not start the flash again.
        send(&mut hub, "/game_event", event(6), start + Duration::from_millis(300)).unwrap();
        let layers = playing(&hub).layers;
        assert_eq!(layers.scene(start + Duration::from_millis(300)).one, Rgb::BLACK);
        // Out of the range, it is steady.
        send(&mut hub, "/game_event", event(50), start + Duration::from_millis(400)).unwrap();
        let layers = playing(&hub).layers;
        assert_eq!(layers.scene(start + Duration::from_millis(700)).one, RED);
        assert_eq!(layers.next_change(start), None);
    }

    #[test]
    fn a_tiny_frequency_or_a_huge_repeat_limit_is_a_slow_flash_not_a_crash() {
        // A local program could send these: the flash must not panic while the lighting engine's lock is held.
        let (mut hub, start) = (Hub::default(), Instant::now());
        for (event, rate) in [
            ("TINY", json!({"frequency": 1e-25})),
            ("SMALLEST", json!({"frequency": f64::MIN_POSITIVE})),
            ("LIMIT", json!({"frequency": 1e-25, "repeat_limit": 4294967295u32})),
            ("HUGE", json!({"frequency": 1e300, "repeat_limit": 1e300})),
        ] {
            let handler = json!({"device-type": "keyboard", "zone": "function-keys", "mode": "color",
                "color": {"red": 255, "green": 0, "blue": 0}, "rate": rate});
            send(&mut hub, "/bind_game_event", json!({"game": "G", "event": event, "handlers": [handler]}), start)
                .unwrap();
            send(&mut hub, "/game_event", json!({"game": "G", "event": event, "data": {"value": 5}}), start).unwrap();
            let layers = playing(&hub).layers;
            assert_eq!(layers.scene(start).one, RED, "{event}");
            let _ = layers.next_change(start + Duration::from_secs(10));
        }
    }

    #[test]
    fn health_without_a_handler_is_drawn_by_peri_hub_as_before() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        send(
            &mut hub,
            "/register_game_event",
            json!({"game": "G", "event": "HEALTH", "min_value": 0, "max_value": 200}),
            now,
        )
        .unwrap();
        send(&mut hub, "/game_event", json!({"game": "G", "event": "HEALTH", "data": {"value": 50}}), now).unwrap();
        let state = playing(&hub);
        assert!(state.layers.is_empty());
        assert!((state.health - 0.25).abs() < 1e-6);
    }

    #[test]
    fn handlers_for_screens_and_tactile_devices_are_ignored_without_an_error() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        let screen = json!({"device-type": "screened", "zone": "one", "mode": "screen", "datas": [{"has-text": true}]});
        let tactile = json!({"device-type": "tactile", "zone": "one", "mode": "vibrate", "pattern": []});
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "AMMO", "handlers": [screen, tactile]}), now)
            .unwrap();
        send(&mut hub, "/game_event", json!({"game": "G", "event": "AMMO", "data": {"value": 5}}), now).unwrap();
        // Nothing to draw: no lights, and no error.
        assert!(matches!(hub.live(), Live::Idle));
        assert_eq!(hub.info(now).len(), 1);
    }

    #[test]
    fn several_events_share_the_zones_and_the_one_changed_last_gives_the_single_colour() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        let solid = |r, g, b| json!({"device-type": "keyboard", "zone": "function-keys", "mode": "color", "color": {"red": r, "green": g, "blue": b}});
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "A", "handlers": [solid(255, 0, 0)]}), now)
            .unwrap();
        send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "B", "handlers": [solid(0, 255, 0)]}), now)
            .unwrap();
        let later = now + Duration::from_millis(5);
        send(
            &mut hub,
            "/multiple_game_events",
            json!({"game": "G", "events": [{"event": "A", "data": {"value": 1}}, {"event": "B", "data": {"value": 1}}]}),
            later,
        )
        .unwrap();
        let scene = playing(&hub).layers.scene(later);
        assert_eq!((scene.zones[0], scene.zones[7]), (RED, GREEN));
        assert_eq!(scene.one, GREEN);
        send(
            &mut hub,
            "/game_event",
            json!({"game": "G", "event": "A", "data": {"value": 1}}),
            later + Duration::from_millis(5),
        )
        .unwrap();
        assert_eq!(playing(&hub).layers.scene(later).one, RED);
    }

    #[test]
    fn the_lifecycle_heartbeat_stop_and_removal() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        send(&mut hub, "/game_metadata", json!({"game": "G", "deinitialize_timer_length_ms": 500}), now).unwrap();
        assert_eq!(hub.timeout_of("G"), Some(Duration::from_secs(1)));
        send(&mut hub, "/game_metadata", json!({"game": "G", "deinitialize_timer_length_ms": 120000}), now).unwrap();
        assert_eq!(hub.timeout_of("G"), Some(Duration::from_secs(60)));
        send(
            &mut hub,
            "/bind_game_event",
            health_bar()
                .as_object()
                .map(|o| {
                    let mut o = o.clone();
                    o["game"] = json!("G");
                    Value::Object(o)
                })
                .unwrap(),
            now,
        )
        .unwrap();
        send(&mut hub, "/game_event", json!({"game": "G", "event": "HEALTH", "data": {"value": 10}}), now).unwrap();
        assert!(matches!(hub.live(), Live::Playing { .. }));
        assert!(
            matches!(hub.request(all, "/game_heartbeat", &json!({"game": "G"}), now), Ok(Update::Heartbeat(id)) if id == "G")
        );
        send(&mut hub, "/stop_game", json!({"game": "G"}), now).unwrap();
        assert!(matches!(hub.live(), Live::Idle));
        // The game is still known, and shows again with its next event.
        assert_eq!(hub.info(now)[0].last_event_secs, None);
        send(&mut hub, "/game_event", json!({"game": "G", "event": "HEALTH", "data": {"value": 10}}), now).unwrap();
        assert!(matches!(hub.live(), Live::Playing { .. }));
        send(&mut hub, "/remove_game_event", json!({"game": "G", "event": "HEALTH"}), now).unwrap();
        assert!(matches!(hub.live(), Live::Idle));
        send(&mut hub, "/remove_game", json!({"game": "G"}), now).unwrap();
        assert!(hub.info(now).is_empty());
    }

    #[test]
    fn requests_that_are_wrong_are_refused_with_the_documented_kind_of_error() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        // No game, a bad ID, an ID PeriHub does not take.
        assert_eq!(send(&mut hub, "/game_event", json!({"event": "X"}), now), Err("403 Forbidden"));
        assert_eq!(send(&mut hub, "/game_event", json!({"game": "bad id", "event": "X"}), now), Err("403 Forbidden"));
        assert_eq!(
            hub.request(|id| id == "ONLY", "/game_metadata", &json!({"game": "OTHER"}), now).map(|_| ()),
            Err("403 Forbidden")
        );
        // Bad event name, a range that is empty, binding without handlers, an event that is not registered.
        assert_eq!(
            send(&mut hub, "/register_game_event", json!({"game": "G", "event": "no"}), now),
            Err("400 Bad Request")
        );
        assert_eq!(
            send(
                &mut hub,
                "/register_game_event",
                json!({"game": "G", "event": "E", "min_value": 5, "max_value": 5}),
                now
            ),
            Err("400 Bad Request")
        );
        assert_eq!(
            send(&mut hub, "/bind_game_event", json!({"game": "G", "event": "E", "handlers": []}), now),
            Err("400 Bad Request")
        );
        assert_eq!(
            send(&mut hub, "/game_event", json!({"game": "G", "event": "E", "data": {"value": 1}}), now),
            Err("409 Conflict")
        );
        assert_eq!(send(&mut hub, "/nothing", json!({"game": "G"}), now), Err("404 Not Found"));
        assert_eq!(send(&mut hub, "/load_golisp_handlers", json!({"game": "G"}), now), Err("404 Not Found"));
    }

    #[test]
    fn the_hub_keeps_a_bounded_number_of_games_and_events() {
        let (mut hub, now) = (Hub::default(), Instant::now());
        for n in 0..(MAX_GAMES + 5) {
            let at = now + Duration::from_millis(n as u64);
            send(&mut hub, "/game_metadata", json!({"game": format!("GAME{n}")}), at).unwrap();
        }
        assert_eq!(ids(&hub).len(), MAX_GAMES);
        assert!(!ids(&hub).contains_key("GAME0"));
        for n in 0..(MAX_EVENTS + 5) {
            let _ = send(&mut hub, "/register_game_event", json!({"game": "BIG", "event": format!("E{n}")}), now);
        }
        assert_eq!(ids(&hub)["BIG"], MAX_EVENTS);
    }
}
