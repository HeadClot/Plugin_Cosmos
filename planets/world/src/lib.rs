//! A planet: what a designer decided ([`Recipe`], the `.planet` file), the
//! ground that follows from it ([`Ground`]), and that ground as a cube sphere
//! of six faces, each a quadtree of tiles.
//!
//! Everything is in the planet's own frame, its middle at zero. Distances are
//! `f64`; only offsets from a tile's centre are `f32`.

mod boxes;
mod file;
mod ground;
mod mesh;
mod noise;
mod recipe;
mod select;
mod shows;
mod tile;

pub use boxes::{Boxes, ClimateBox, Merged, PatchBox, RULES, Range, Rule};
pub use file::{EXTENSION, FileError, FileNote, Loaded, from_text, to_text};
pub use ground::{Ground, Patch, Sample};
pub use mesh::{GRID, NAMED, TileMesh, VERTICES, Vertex, indices, strongest};
pub use recipe::*;
pub use select::{COARSE_SPLIT, Globe, SPLIT, Selection, Tiles, View, select};
pub use shows::{Paint, Shows};
pub use tile::{TileBounds, TileId, finest_level};
