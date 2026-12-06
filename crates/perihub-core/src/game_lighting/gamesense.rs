//! A small subset of the GameSense HTTP API for clients that can set an address.
//! The wire format comes from the SteelSeries GameSense SDK. PeriHub renders HEALTH
//! through its own scene and has no access to GG's discovery files.

use serde_json::Value;

use super::state::{Bomb, Game, GameState, Message};

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

#[derive(Default)]
pub(super) struct Session {
    range: Option<(i64, i64)>,
}

pub(super) enum Update {
    None,
    Heartbeat,
    Message(Message),
}

impl Session {
    pub fn request(&mut self, id: &str, path: &str, body: &Value) -> Result<Update, &'static str> {
        if !valid_id(id) || body["game"].as_str() != Some(id) {
            return Err("403 Forbidden");
        }
        let event = body["event"].as_str();
        match path {
            "/game_metadata" => Ok(Update::None),
            "/register_game_event" | "/bind_game_event" if event == Some("HEALTH") => {
                let min = body["min_value"].as_i64().unwrap_or(0);
                let max = body["max_value"].as_i64().unwrap_or(100);
                if min >= max || (path == "/bind_game_event" && !body["handlers"].is_array()) {
                    return Err("400 Bad Request");
                }
                self.range = Some((min, max));
                Ok(Update::None)
            }
            "/game_event" if event == Some("HEALTH") => {
                let (min, max) = self.range.ok_or("409 Conflict")?;
                let data = &body["data"];
                let decoded;
                let data = if let Some(raw) = data.as_str() {
                    decoded = serde_json::from_str(raw).map_err(|_| "400 Bad Request")?;
                    &decoded
                } else {
                    data
                };
                let value = data["value"].as_i64().ok_or("400 Bad Request")?;
                let health =
                    ((value.clamp(min, max) as i128 - min as i128) as f64 / (max as i128 - min as i128) as f64) as f32;
                Ok(Update::Message(Message::Playing(GameState {
                    game: Game::GameSense,
                    health,
                    flashed: 0.0,
                    bomb: Bomb::None,
                    round_end: None,
                })))
            }
            "/game_heartbeat" => Ok(Update::Heartbeat),
            "/remove_game" | "/remove_game_event" if path == "/remove_game" || event == Some("HEALTH") => {
                self.range = None;
                Ok(Update::Message(Message::Idle(Game::GameSense)))
            }
            _ => Err("404 Not Found"),
        }
    }
}
