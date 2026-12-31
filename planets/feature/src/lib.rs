//! Planet terrain in the frame: the tiles each view needs, built on the
//! compute pool, held in one buffer and drawn into the G-buffer with one
//! instanced draw.

mod cache;
mod pass;

pub use pass::{SharedStats, TERRAIN_STATS, TerrainFeature, TerrainPass, TerrainStats};
