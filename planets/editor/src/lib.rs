//! The planet editor (`headclot.cosmos`): the tab that opens `.planet` files.
//!
//! - [`provider`]: the file type and the editor's registration.
//! - [`thumbnail`]: the picture of a planet in the content browser.
//! - `panel`: the tab.
//! - `start`: the page of starting planets.
//! - `toolbar`, `actions`, `layout`: its buttons, commands and panels.
//! - `globe`, `scene`: the globe, drawn by the engine's renderer.
//! - `cards`: the probe's answer and the legend on the globe.
//! - `flat_map`, `biomes`, `chart`, `inspector`, `presets`, `problems`: the panels
//!   round the globe.
//! - `randomise`: variations of the planet, and the locks.
//! - [`tools`]: what others can ask about planets and do to them, by name.
//! - [`formats`]: what an assistant can read, check and write of the files.
//! - `editing`: how those panels change the planet.
//! - `document`: the open file, its steps to undo, and saving it.
//! - `disk`: reading and writing that file.
//! - `notices`: the bars that say what is unusual about it.
//!
//! What a planet is lives in `cosmos_planet`, and what the editor works out
//! about one in `cosmos_planet_design`. Both are tested without a window.

rust_i18n::i18n!("locales", fallback = "en");

mod actions;
mod biomes;
mod cards;
mod chart;
mod disk;
mod document;
mod editing;
mod flat_map;
pub mod formats;
mod globe;
mod inspector;
mod layout;
mod notices;
mod panel;
mod presets;
mod problems;
pub mod provider;
mod randomise;
mod scene;
mod start;
pub mod thumbnail;
mod toolbar;
pub mod tools;

pub use panel::PlanetEditor;
pub use provider::{EXTENSIONS, PROVIDER_ID, PlanetEditorProvider};
