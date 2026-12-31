//! What a planet editor does, without a window, a renderer or an engine.
//!
//! - [`about`]: a planet in a few numbers, for others that use one.
//! - [`assist`]: what an assistant can ask and change, as JSON.
//! - [`camera`]: where the globe is seen from, from far away to eye height.
//! - [`chart`]: the climate chart.
//! - [`checks`]: what may be a mistake in a planet, and how to put it right.
//! - [`edits`]: adding, copying, sorting and removing biomes.
//! - [`fields`]: every value of the inspector, as one table.
//! - [`locks`]: what randomising leaves alone.
//! - [`look`]: the views, their colours and legends.
//! - [`map`]: the whole planet on one flat picture.
//! - [`picture`]: a small picture of a planet.
//! - [`presets`]: biomes to add to a planet.
//! - [`probe`]: why a place is what it is.
//! - [`randomise`]: variations of a planet.
//! - [`shares`]: how much of the planet each biome covers.
//! - [`starts`]: the planets a new file can begin from.
//! - [`weather`]: what counts for the weather of a planet.
//!
//! What a planet is, and the ground that follows from it, is in
//! `cosmos_planet`. Directions are from the planet's middle in its own frame,
//! north along +Y.

pub mod about;
pub mod assist;
pub mod camera;
pub mod chart;
pub mod checks;
pub mod edits;
pub mod fields;
pub mod layout;
pub mod locks;
pub mod look;
pub mod map;
pub mod picture;
pub mod presets;
pub mod probe;
pub mod randomise;
pub mod shares;
pub mod starts;
pub mod weather;
