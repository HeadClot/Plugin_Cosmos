//! What Planet Terrain's crates agree on.

use std::sync::Arc;

use cosmos_planet::{Ground, Recipe};
use glam::{DQuat, DVec3};

/// A planet as it is placed this frame, in the world.
#[derive(Clone, Debug)]
pub struct Planet {
    /// Names the planet from one frame to the next.
    pub id: u64,
    pub centre: DVec3,
    pub rotation: DQuat,
    /// Its ground, at its radius here.
    pub ground: Arc<Ground>,
    /// What the ground was made from. Its colours are read from here, so that
    /// a change of colour alone builds no ground.
    pub recipe: Arc<Recipe>,
    /// Drawn with fewer tiles, which are there sooner: for a planet that somebody
    /// is changing by hand.
    pub coarse: bool,
}

/// The payload key the scene publishes its planets under.
pub const PLANETS_KEY: &str = "terrain.planets";

/// The planets the terrain pass draws.
#[cfg(feature = "gpu")]
pub const PLANETS: helio_core::PayloadContract<Vec<Planet>> =
    helio_core::PayloadContract::new(PLANETS_KEY);
