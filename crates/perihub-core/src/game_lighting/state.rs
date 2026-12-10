//! What a game says, reduced to what the lights need.
//!
//! Counter-Strike 2: Valve's Game State Integration (`provider`, `round`, `player` with its `state` and `weapons`, and
//! `phase_countdowns`), documented on the Valve Developer Community wiki. Dota 2: the same mechanism with `hero`,
//! `player` and `map`; its field names are the ones public libraries and their authors' tests document. Both
//! are read leniently: a field that is missing means "nothing to show for it", never an error.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::layers::Layers;

/// A game PeriHub understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Game {
    Cs2,
    Dota2,
    GameSense,
}

impl Game {
    pub const ALL: [Game; 2] = [Game::Cs2, Game::Dota2];

    pub fn name(self) -> &'static str {
        match self {
            Game::Cs2 => "Counter-Strike 2",
            Game::Dota2 => "Dota 2",
            Game::GameSense => "GameSense",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bomb {
    None,
    /// Planted: the seconds until it explodes, where the game says.
    Planted(Option<f32>),
    Defused,
    Exploded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundEnd {
    Won,
    Lost,
}

/// The phase of a Counter-Strike 2 round (`round.phase` in Valve's Game State Integration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoundPhase {
    #[default]
    Unknown,
    /// Buy time, before the round starts.
    FreezeTime,
    Live,
    Over,
}

/// The state of the hero's ultimate ability (Dota 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ultimate {
    #[default]
    Unknown,
    /// Not learned yet.
    NotLearned,
    /// Learned, and it cannot be cast now (on cooldown, or without the mana for it).
    Cooldown,
    Ready,
}

/// What a game says beyond health, flash, bomb and result. A field the game did not send stays at its default,
/// which is "nothing to show".
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Extra {
    /// Counter-Strike 2: the bullets in the magazine of the weapon in hand, 0 to 1. `None`: no weapon with a
    /// magazine in hand (knife, grenade, bomb), or not known.
    pub ammo: Option<f32>,
    /// Counter-Strike 2: the weapon in hand is being reloaded.
    pub reloading: bool,
    /// Counter-Strike 2: the armour, 0 to 1.
    pub armor: f32,
    /// Counter-Strike 2: how much the player burns, 0 to 1.
    pub burning: f32,
    /// Counter-Strike 2: how much the player is in smoke, 0 to 1.
    pub smoked: f32,
    pub phase: RoundPhase,
    /// Dota 2: mana, 0 to 1. `None`: not known.
    pub mana: Option<f32>,
    pub ultimate: Ultimate,
    /// Dota 2: the hero is dead and comes back in this many seconds.
    pub respawn_secs: Option<f32>,
    /// Dota 2: it is night on the map. `None`: not known.
    pub night: Option<bool>,
    /// Dota 2: Roshan is alive. `None`: not known.
    pub roshan_alive: Option<bool>,
}

/// The player's state at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameState {
    pub game: Game,
    /// 0 (dead) to 1.
    pub health: f32,
    /// How blinded by a flashbang the player is, 0 to 1.
    pub flashed: f32,
    pub bomb: Bomb,
    /// The round or match is over and the player's team won or lost it.
    pub round_end: Option<RoundEnd>,
    pub extra: Extra,
    /// What a GameSense game's colour handlers draw. Empty for the other games and for a GameSense game whose
    /// handlers PeriHub does not use: the health then draws the lights.
    pub layers: Layers,
}

impl GameState {
    /// A player with this health and nothing else going on.
    pub fn at(game: Game, health: f32) -> Self {
        Self {
            game,
            health,
            flashed: 0.0,
            bomb: Bomb::None,
            round_end: None,
            extra: Extra::default(),
            layers: Layers::NONE,
        }
    }
}

/// What one message means. A state carries the layers of a GameSense game, so it is large; one is kept per game.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Message {
    /// The player is playing.
    Playing(GameState),
    /// The game is open but there is nothing to show: in a menu, spectating, before a match.
    Idle(Game),
}

impl Message {
    pub fn game(&self) -> Game {
        match self {
            Message::Playing(s) => s.game,
            Message::Idle(g) => *g,
        }
    }
}

/// How long the player is flashed at most, in the game's own scale (0 to 255).
const FLASH_MAX: f32 = 255.0;

fn number(v: Option<&Value>) -> Option<f32> {
    match v? {
        Value::Number(n) => n.as_f64().map(|n| n as f32),
        // Some countdowns are strings, such as "34.7".
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn text<'a>(v: &'a Value, pointer: &str) -> Option<&'a str> {
    v.pointer(pointer).and_then(Value::as_str)
}

/// Reads one message of a game. `None`: not a message PeriHub knows (another game, no `provider`).
pub fn parse(body: &Value) -> Option<Message> {
    let appid = body.pointer("/provider/appid").and_then(Value::as_u64)?;
    match appid {
        730 => Some(cs2(body)),
        570 => Some(dota2(body)),
        _ => None,
    }
}

/// The weapon in hand: `player.weapons` lists them as `weapon_0`, `weapon_1`… and the one in hand is `active` or
/// `reloading`. Knives, grenades and the bomb have no magazine and no `ammo_clip_max`.
fn weapon_in_hand(player: &Value) -> (Option<f32>, bool) {
    let Some(weapons) = player.get("weapons").and_then(Value::as_object) else { return (None, false) };
    let Some(weapon) = weapons.values().find(|w| matches!(text(w, "/state"), Some("active" | "reloading"))) else {
        return (None, false);
    };
    let reloading = text(weapon, "/state") == Some("reloading");
    let ammo = match (number(weapon.get("ammo_clip")), number(weapon.get("ammo_clip_max"))) {
        (Some(clip), Some(max)) if max > 0.0 => Some((clip / max).clamp(0.0, 1.0)),
        _ => None,
    };
    (ammo, reloading)
}

fn cs2(body: &Value) -> Message {
    let idle = Message::Idle(Game::Cs2);
    let Some(player) = body.get("player") else { return idle };
    // Watching someone else (or the whole match) is not the player's own state.
    if let (Some(me), Some(shown)) = (text(body, "/provider/steamid"), text(player, "/steamid"))
        && me != shown
    {
        return idle;
    }
    if text(player, "/activity").is_some_and(|a| a != "playing") {
        return idle;
    }
    let Some(health) = number(player.pointer("/state/health")) else { return idle };
    let flashed = number(player.pointer("/state/flashed")).unwrap_or(0.0);
    let bomb = match text(body, "/round/bomb") {
        Some("planted") => {
            let seconds = (text(body, "/phase_countdowns/phase") == Some("bomb"))
                .then(|| number(body.pointer("/phase_countdowns/phase_ends_in")))
                .flatten();
            Bomb::Planted(seconds)
        }
        Some("defused") => Bomb::Defused,
        Some("exploded") => Bomb::Exploded,
        _ => Bomb::None,
    };
    let round_end = match (text(body, "/round/phase"), text(body, "/round/win_team"), text(player, "/team")) {
        (Some("over"), Some(winner), Some(team)) => Some(if winner == team { RoundEnd::Won } else { RoundEnd::Lost }),
        _ => None,
    };
    let fraction = |pointer: &str, max: f32| (number(player.pointer(pointer)).unwrap_or(0.0) / max).clamp(0.0, 1.0);
    let alive = health > 0.0;
    let (ammo, reloading) = if alive { weapon_in_hand(player) } else { (None, false) };
    let extra = Extra {
        ammo,
        reloading,
        armor: fraction("/state/armor", 100.0),
        burning: fraction("/state/burning", 255.0),
        smoked: fraction("/state/smoked", 255.0),
        phase: match text(body, "/round/phase") {
            Some("freezetime") => RoundPhase::FreezeTime,
            Some("live") => RoundPhase::Live,
            Some("over") => RoundPhase::Over,
            _ => RoundPhase::Unknown,
        },
        ..Extra::default()
    };
    Message::Playing(GameState {
        health: (health / 100.0).clamp(0.0, 1.0),
        flashed: (flashed / FLASH_MAX).clamp(0.0, 1.0),
        bomb,
        round_end,
        extra,
        ..GameState::at(Game::Cs2, 0.0)
    })
}

/// The hero's ultimate, from the `abilities` section: the ability that says `ultimate`.
fn ultimate(body: &Value) -> Ultimate {
    let Some(abilities) = body.get("abilities").and_then(Value::as_object) else { return Ultimate::Unknown };
    let Some(ability) = abilities.values().find(|a| a.get("ultimate").and_then(Value::as_bool) == Some(true)) else {
        return Ultimate::Unknown;
    };
    if number(ability.get("level")).is_some_and(|level| level < 1.0) {
        Ultimate::NotLearned
    } else if ability.get("can_cast").and_then(Value::as_bool) == Some(true) {
        Ultimate::Ready
    } else {
        Ultimate::Cooldown
    }
}

fn dota2(body: &Value) -> Message {
    let idle = Message::Idle(Game::Dota2);
    // Without a hero (picking, spectating, in a menu) there is no health.
    let Some(percent) = number(body.pointer("/hero/health_percent")) else { return idle };
    let alive = body.pointer("/hero/alive").and_then(Value::as_bool).unwrap_or(percent > 0.0);
    let round_end = match (text(body, "/map/win_team"), text(body, "/player/team_name")) {
        (Some(winner @ ("radiant" | "dire")), Some(team)) => {
            Some(if winner == team { RoundEnd::Won } else { RoundEnd::Lost })
        }
        _ => None,
    };
    let extra = Extra {
        mana: number(body.pointer("/hero/mana_percent")).map(|m| (m / 100.0).clamp(0.0, 1.0)),
        ultimate: if alive { ultimate(body) } else { Ultimate::Unknown },
        respawn_secs: (!alive).then(|| number(body.pointer("/hero/respawn_seconds"))).flatten(),
        night: body.pointer("/map/daytime").and_then(Value::as_bool).map(|day| !day),
        roshan_alive: text(body, "/map/roshan_state").map(|state| state == "alive"),
        ..Extra::default()
    };
    Message::Playing(GameState {
        health: if alive { (percent / 100.0).clamp(0.0, 1.0) } else { 0.0 },
        round_end,
        extra,
        ..GameState::at(Game::Dota2, 0.0)
    })
}

/// Seconds as a duration, for a countdown the game gave.
pub fn seconds(s: f32) -> Duration {
    Duration::from_secs_f32(s.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cs2_body() -> Value {
        json!({
            "provider": {"name": "Counter-Strike 2", "appid": 730, "version": 14000, "steamid": "76561198000000001", "timestamp": 1700000000},
            "map": {"mode": "competitive", "name": "de_dust2", "phase": "live", "round": 3},
            "round": {"phase": "live"},
            "player": {
                "steamid": "76561198000000001", "name": "me", "activity": "playing", "team": "CT",
                "state": {"health": 40, "armor": 100, "flashed": 0, "burning": 0, "money": 800}
            }
        })
    }

    #[test]
    fn counter_strike_health_and_flash_are_fractions() {
        let mut body = cs2_body();
        body["player"]["state"]["flashed"] = json!(255);
        let Some(Message::Playing(s)) = parse(&body) else { panic!("{:?}", parse(&body)) };
        assert_eq!(s.game, Game::Cs2);
        assert!((s.health - 0.4).abs() < 1e-6);
        assert_eq!(s.flashed, 1.0);
        assert_eq!(s.bomb, Bomb::None);
        assert_eq!(s.round_end, None);
    }

    #[test]
    fn the_bomb_and_its_countdown() {
        let mut body = cs2_body();
        body["round"] = json!({"phase": "live", "bomb": "planted"});
        body["phase_countdowns"] = json!({"phase": "bomb", "phase_ends_in": "34.7"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.bomb, Bomb::Planted(Some(34.7)));
        // A countdown of another phase is not the bomb's.
        body["phase_countdowns"] = json!({"phase": "live", "phase_ends_in": "80.0"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.bomb, Bomb::Planted(None));
        body["round"] = json!({"phase": "live", "bomb": "defused"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.bomb, Bomb::Defused);
        body["round"] = json!({"phase": "live", "bomb": "exploded"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.bomb, Bomb::Exploded);
    }

    #[test]
    fn a_round_is_won_or_lost_by_the_players_team() {
        let mut body = cs2_body();
        body["round"] = json!({"phase": "over", "win_team": "CT"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.round_end, Some(RoundEnd::Won));
        body["round"] = json!({"phase": "over", "win_team": "T"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.round_end, Some(RoundEnd::Lost));
        // The winner is only known once the round is over.
        body["round"] = json!({"phase": "live", "win_team": "T"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.round_end, None);
    }

    #[test]
    fn menus_and_spectating_show_nothing() {
        let mut body = cs2_body();
        body["player"]["activity"] = json!("menu");
        assert_eq!(parse(&body), Some(Message::Idle(Game::Cs2)));
        let mut body = cs2_body();
        body["player"]["steamid"] = json!("76561198000000002");
        assert_eq!(parse(&body), Some(Message::Idle(Game::Cs2)));
        let mut body = cs2_body();
        body.as_object_mut().unwrap().remove("player");
        assert_eq!(parse(&body), Some(Message::Idle(Game::Cs2)));
    }

    #[test]
    fn other_games_and_junk_are_ignored() {
        assert_eq!(parse(&json!({"provider": {"appid": 4000}})), None);
        assert_eq!(parse(&json!({"player": {}})), None);
        assert_eq!(parse(&json!("text")), None);
    }

    #[test]
    fn dota_health_death_and_result() {
        let mut body = json!({
            "provider": {"name": "Dota 2", "appid": 570},
            "map": {"game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "win_team": "none"},
            "player": {"team_name": "radiant"},
            "hero": {"health_percent": 75, "alive": true}
        });
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.game, Game::Dota2);
        assert!((s.health - 0.75).abs() < 1e-6);
        assert_eq!(s.round_end, None);
        body["hero"] = json!({"health_percent": 30, "alive": false});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.health, 0.0);
        body["map"]["win_team"] = json!("dire");
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.round_end, Some(RoundEnd::Lost));
        body["hero"] = json!({});
        assert_eq!(parse(&body), Some(Message::Idle(Game::Dota2)));
    }

    // The payloads below are written by hand from the fields Valve's Game State Integration page and the public
    // libraries document (`player.state`, `player.weapons`, `round.phase`; `hero`, `abilities`, `map`). They are
    // not captures of a real game.

    #[test]
    fn counter_strike_armour_burning_smoke_and_the_round_phase() {
        let mut body = cs2_body();
        body["round"] = json!({"phase": "freezetime"});
        body["player"]["state"] = json!({"health": 90, "armor": 50, "flashed": 0, "burning": 255, "smoked": 51});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.phase, RoundPhase::FreezeTime);
        assert!((s.extra.armor - 0.5).abs() < 1e-6);
        assert_eq!(s.extra.burning, 1.0);
        assert!((s.extra.smoked - 0.2).abs() < 1e-6);
        body["round"] = json!({"phase": "live"});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.phase, RoundPhase::Live);
        body["round"] = json!({});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.phase, RoundPhase::Unknown);
    }

    #[test]
    fn counter_strike_ammo_comes_from_the_weapon_in_hand() {
        let mut body = cs2_body();
        body["player"]["weapons"] = json!({
            "weapon_0": {"name": "weapon_knife", "type": "Knife", "state": "holstered"},
            "weapon_1": {"name": "weapon_ak47", "type": "Rifle", "ammo_clip": 6, "ammo_clip_max": 30,
                         "ammo_reserve": 90, "state": "active"},
            "weapon_2": {"name": "weapon_glock", "type": "Pistol", "ammo_clip": 20, "ammo_clip_max": 20,
                         "ammo_reserve": 40, "state": "holstered"}
        });
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert!((s.extra.ammo.unwrap() - 0.2).abs() < 1e-6);
        assert!(!s.extra.reloading);
        body["player"]["weapons"]["weapon_1"]["state"] = json!("reloading");
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert!(s.extra.reloading);
        // A knife in hand has no magazine.
        body["player"]["weapons"]["weapon_1"]["state"] = json!("holstered");
        body["player"]["weapons"]["weapon_0"]["state"] = json!("active");
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.ammo, None);
        // Without the `player_weapons` section, nothing is known; a dead player holds nothing.
        body["player"].as_object_mut().unwrap().remove("weapons");
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!((s.extra.ammo, s.extra.reloading), (None, false));
    }

    #[test]
    fn dota_mana_ultimate_respawn_day_and_roshan() {
        let mut body = json!({
            "provider": {"name": "Dota 2", "appid": 570},
            "map": {"game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "win_team": "none", "daytime": false,
                    "roshan_state": "respawn_base", "roshan_state_end_seconds": 300},
            "player": {"team_name": "radiant"},
            "hero": {"health_percent": 100, "alive": true, "mana_percent": 15, "respawn_seconds": 0},
            "abilities": {
                "ability0": {"name": "a", "level": 1, "can_cast": true, "ultimate": false, "cooldown": 0},
                "ability5": {"name": "r", "level": 1, "can_cast": false, "ultimate": true, "cooldown": 80}
            }
        });
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert!((s.extra.mana.unwrap() - 0.15).abs() < 1e-6);
        assert_eq!(s.extra.ultimate, Ultimate::Cooldown);
        assert_eq!(s.extra.night, Some(true));
        assert_eq!(s.extra.roshan_alive, Some(false));
        assert_eq!(s.extra.respawn_secs, None);
        body["abilities"]["ability5"] = json!({"level": 1, "can_cast": true, "ultimate": true, "cooldown": 0});
        body["map"]["daytime"] = json!(true);
        body["map"]["roshan_state"] = json!("alive");
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.ultimate, Ultimate::Ready);
        assert_eq!(s.extra.night, Some(false));
        assert_eq!(s.extra.roshan_alive, Some(true));
        body["abilities"]["ability5"]["level"] = json!(0);
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.ultimate, Ultimate::NotLearned);
        // Dead: the time to come back, and no ultimate to show.
        body["hero"] = json!({"health_percent": 0, "alive": false, "mana_percent": 0, "respawn_seconds": 42});
        let Some(Message::Playing(s)) = parse(&body) else { panic!() };
        assert_eq!(s.extra.respawn_secs, Some(42.0));
        assert_eq!(s.extra.ultimate, Ultimate::Unknown);
        // Without the sections, nothing is known.
        let bare = json!({"provider": {"appid": 570}, "hero": {"health_percent": 80}});
        let Some(Message::Playing(s)) = parse(&bare) else { panic!() };
        assert_eq!(s.extra, Extra::default());
    }
}
