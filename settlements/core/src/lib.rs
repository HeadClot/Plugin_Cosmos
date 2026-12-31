//! A settlement: a plan of roads, districts, buildings, pads and spots that is
//! laid over the ground of a planet.
//!
//! The plan is flat and in metres. What it stands on is asked through [`Land`],
//! so nothing here knows planets or voxels. Where the plan lies on a body is in
//! the solar system's file, not in this one.

pub mod checks;
mod file;
mod generate;
mod model;
mod presets;
mod random;
pub mod shape;

pub use checks::{About, Finding, Land, Problem};
pub use file::{EXTENSION, FileError, FileNote, Loaded, from_text, to_text};
pub use generate::{Building, buildings, set_seed};
pub use model::{District, FORMAT, Id, Kept, Road, Settlement, Size, Thing, Use, district_of};
pub use presets::{Group, Preset, find as preset};
