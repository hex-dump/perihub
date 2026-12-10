//! Lighting driven by games.
//!
//! A game that supports Game State Integration (Counter-Strike 2, Dota 2) sends its state to a small
//! listener of PeriHub on 127.0.0.1: [`server`]. [`state`] turns a message into what matters for the lights
//! (health, flash, bomb, round result), [`scene`] turns that into colours, and the [`engine`] shows them on the
//! devices the user picked, at a limited rate, and gives the devices back when the game stops sending.
//!
//! **Nothing here writes a device's memory.** Only the devices and settings in [`allow`] take part, each
//! listed with the reason its lighting is lost at power off. See `docs/game-lighting.md`.

pub mod allow;
pub mod discovery;
pub mod engine;
pub mod gamesense;
pub mod install;
pub mod layers;
pub mod lights;
pub mod scene;
pub mod server;
pub mod state;

pub use engine::{Device, GameLighting, Lights, Status};
pub use lights::{ManagerLights, gg_now};
pub use scene::Scene;
pub use state::Game;

/// A new secret for the games' cfg files.
pub fn new_token() -> crate::Result<String> {
    crate::quick::token()
}
