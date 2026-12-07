//! What a game says, reduced to what the lights need.
//!
//! Counter-Strike 2: Valve's Game State Integration (`provider`, `round`, `player` with its `state`, and
//! `phase_countdowns`), documented on the Valve Developer Community wiki. Dota 2: the same mechanism with `hero`,
//! `player` and `map`; its field names are the ones public libraries and their authors' tests document. Both
//! are read leniently: a field that is missing means "nothing to show for it", never an error.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
}

/// What one message means.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    Message::Playing(GameState {
        game: Game::Cs2,
        health: (health / 100.0).clamp(0.0, 1.0),
        flashed: (flashed / FLASH_MAX).clamp(0.0, 1.0),
        bomb,
        round_end,
    })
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
    Message::Playing(GameState {
        game: Game::Dota2,
        health: if alive { (percent / 100.0).clamp(0.0, 1.0) } else { 0.0 },
        flashed: 0.0,
        bomb: Bomb::None,
        round_end,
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
}
