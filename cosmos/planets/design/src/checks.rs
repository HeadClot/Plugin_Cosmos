//! What may be a mistake in a planet, and how to put it right.
//!
//! Every check only warns. What it finds has a key that never changes, a level,
//! the biome it is about and the numbers its sentence needs. The sentences are
//! the editor's.
//!
//! The checks ask the ground many times, so they run in a task.

mod shares;
mod strokes;
#[cfg(test)]
mod tests;
mod walls;

use std::collections::BTreeSet;

use cosmos_planet::{GENERATOR, Ground, Recipe, Stroke, StrokeKind};

use crate::edits::{self, known};
use crate::map::Map;
use crate::shares::Shares;

pub use shares::LITTLE;
pub use strokes::MOST_OVER_ONE_PLACE;

/// The relief is at most this much of the radius.
pub(crate) const MOST_RELIEF: f64 = 0.05;
/// The radius a planet is used at, as parts of the one it was designed at.
const USED_RADIUS: [f64; 2] = [0.5, 2.0];

/// How bad it is, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// The planet does not look as the file says.
    Error,
    /// It most likely looks wrong or is slow.
    Warning,
    /// Good to know.
    Info,
}

/// What is wrong, in the order of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// A layer names a material that is not there.
    MissingFile {
        file: String,
    },
    /// The biome's slot is another one's, or there is none like it, so it is shown
    /// nowhere.
    BadSlot {
        id: String,
    },
    /// The planet needs rules for its ground that this version does not have.
    UnknownGround {
        generator: u32,
    },
    /// The ground of a biome ends in a wall this high and this steep.
    Wall {
        rise_m: f64,
        degrees: f64,
    },
    HighRelief {
        relief_m: f64,
        most_m: f64,
    },
    /// So many strokes lie over one place.
    ManyStrokes {
        strokes: usize,
    },
    OtherSize {
        used_m: f64,
        designed_m: f64,
    },
    /// It is painted, and used with another seed than it was painted with.
    OtherSeed,
    Nowhere(Nowhere),
    /// The biome has less than [`LITTLE`], as a share of what the list of biomes
    /// tells.
    Little {
        share: f64,
    },
}

/// Why a biome was found nowhere on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nowhere {
    /// Everywhere on the planet another biome suits the climate better.
    Climate,
    /// It would grow, but others lie over it. The slot is that of the one that
    /// covers most of it.
    Covered { by: u8 },
    /// Its own rules hold nowhere.
    Rules,
    /// It is only where it is painted, and nobody painted it.
    NotPainted,
}

impl Problem {
    /// Names the check. It never changes.
    pub fn key(&self) -> &'static str {
        match self {
            Self::MissingFile { .. } => "missing_file",
            Self::BadSlot { .. } => "bad_slot",
            Self::UnknownGround { .. } => "unknown_ground",
            Self::Wall { .. } => "wall",
            Self::HighRelief { .. } => "high_relief",
            Self::ManyStrokes { .. } => "many_strokes",
            Self::OtherSize { .. } => "other_size",
            Self::OtherSeed => "other_seed",
            Self::Nowhere(_) => "nowhere",
            Self::Little { .. } => "little",
        }
    }

    pub fn level(&self) -> Level {
        match self {
            Self::MissingFile { .. } | Self::BadSlot { .. } | Self::UnknownGround { .. } => {
                Level::Error
            }
            Self::Wall { .. }
            | Self::HighRelief { .. }
            | Self::ManyStrokes { .. }
            | Self::OtherSize { .. }
            | Self::OtherSeed => Level::Warning,
            Self::Nowhere(_) | Self::Little { .. } => Level::Info,
        }
    }
}

/// A change that puts a problem right.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// The layers of the biome show their colour in place of the material.
    UseColor {
        slot: u8,
        file: String,
    },
    /// Gives a biome a slot that is free.
    GiveSlot {
        id: String,
    },
    LowerGround {
        slot: u8,
        height_m: f64,
    },
    LowerRelief {
        relief_m: f64,
    },
    /// Takes strokes out that others cover completely, by their place in the file.
    RemoveStrokes(BTreeSet<usize>),
    /// Moves the dot to a climate the planet has.
    MoveDot {
        slot: u8,
        temperature_c: f64,
        moisture: f64,
    },
}

impl Fix {
    /// Changes the planet it was found for. It does nothing about a biome that is
    /// gone.
    pub fn apply(&self, recipe: &mut Recipe) {
        match self {
            Self::UseColor { slot, file } => {
                let biome = edits::biome_mut(recipe, *slot);
                let layers = biome.into_iter().flat_map(|biome| &mut biome.layers);
                for layer in layers.filter(|layer| layer.material_asset == *file) {
                    layer.material_asset.clear();
                }
            }
            Self::GiveSlot { id } => {
                let free = edits::free_slot(recipe);
                if let (Some(free), Some(biome)) = (free, recipe.biomes.get_mut(id)) {
                    biome.slot = free;
                }
            }
            Self::LowerGround { slot, height_m } => {
                if let Some(biome) = edits::biome_mut(recipe, *slot) {
                    biome.ground.height_m = *height_m;
                }
            }
            Self::LowerRelief { relief_m } => recipe.land.relief_m = *relief_m,
            Self::RemoveStrokes(covered) => {
                let mut at = 0..;
                recipe
                    .strokes
                    .retain(|_| at.next().is_none_or(|at| !covered.contains(&at)));
            }
            Self::MoveDot {
                slot,
                temperature_c,
                moisture,
            } => {
                let biome = edits::biome_mut(recipe, *slot);
                if let Some(place) = biome.and_then(|biome| biome.place.as_mut()) {
                    (place.temperature_c, place.moisture) = (*temperature_c, *moisture);
                }
            }
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub problem: Problem,
    /// The slot of the biome it is about. `None`: the whole planet.
    pub biome: Option<u8>,
    pub fix: Option<Fix>,
}

/// A place in a level or a system that shows the planet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Use {
    pub radius_m: f64,
    /// In place of the planet's own.
    pub seed: Option<u64>,
}

/// What the checks look at.
pub struct Subject<'a> {
    pub recipe: &'a Recipe,
    /// Of this recipe at the radius it was designed at, as are the map and the
    /// shares.
    pub ground: &'a Ground,
    pub map: &'a Map,
    pub shares: &'a Shares,
    pub uses: &'a [Use],
    /// Whether the project has a file.
    pub exists: &'a (dyn Fn(&str) -> bool + Sync),
}

/// Everything that is found, the worst first. `None` as soon as `wanted` says
/// no: the planet may have changed meanwhile.
pub fn check(subject: &Subject<'_>, wanted: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Finding>> {
    let mut found = whole_planet(subject);
    found.extend(files(subject));
    wanted().then_some(())?;
    found.extend(strokes::check(subject.recipe));
    found.extend(walls::check(subject, wanted)?);
    found.extend(shares::check(subject, wanted)?);
    let name = |finding: &Finding| {
        let slot = finding.biome?;
        Some(edits::biome(subject.recipe, slot)?.1.name.to_lowercase())
    };
    // Those that are as bad stay in the order they were looked for.
    found.sort_by_cached_key(|finding| {
        (
            finding.problem.level(),
            finding.problem.key(),
            name(finding),
        )
    });
    Some(found)
}

/// Strokes that do something, and where they are in the file.
fn shown(recipe: &Recipe) -> impl Iterator<Item = (usize, &Stroke)> {
    recipe.strokes.iter().enumerate().filter(|(_, stroke)| {
        let does = match &stroke.kind {
            StrokeKind::Biome => recipe.biomes.contains_key(&stroke.biome),
            StrokeKind::Temperature | StrokeKind::Moisture => true,
            StrokeKind::Other(_) => false,
        };
        does && !stroke.hidden && !stroke.path.is_empty()
    })
}

fn whole_planet(subject: &Subject<'_>) -> Vec<Finding> {
    let recipe = subject.recipe;
    let mut found = Vec::new();
    let mut say = |problem, fix| {
        found.push(Finding {
            problem,
            biome: None,
            fix,
        });
    };
    if !(1..=GENERATOR).contains(&recipe.generator) {
        let generator = recipe.generator;
        say(Problem::UnknownGround { generator }, None);
    }
    let has_slot: BTreeSet<&String> = known(recipe).map(|(id, _)| id).collect();
    let is_room = edits::free_slot(recipe).is_some();
    for id in recipe.biomes.keys().filter(|id| !has_slot.contains(id)) {
        let fix = is_room.then(|| Fix::GiveSlot { id: id.clone() });
        say(Problem::BadSlot { id: id.clone() }, fix);
    }
    let (relief_m, designed_m) = (recipe.land.relief_m, recipe.design_radius_m);
    let most_m = designed_m.max(0.0) * MOST_RELIEF;
    if relief_m > most_m {
        // Whole metres, unless the planet is as small as a hill.
        let most_m = if most_m > 100.0 {
            most_m.floor()
        } else {
            most_m
        };
        let fix = Fix::LowerRelief { relief_m: most_m };
        say(Problem::HighRelief { relief_m, most_m }, Some(fix));
    }
    // One line for all uses, about the one that is farthest off.
    let off = |used: &Use| (used.radius_m / designed_m).ln().abs();
    let sizes = subject.uses.iter().filter(|used| {
        let part = used.radius_m / designed_m;
        !(USED_RADIUS[0]..=USED_RADIUS[1]).contains(&part)
    });
    if let Some(used) = sizes.max_by(|a, b| off(a).total_cmp(&off(b))) {
        let used_m = used.radius_m;
        say(Problem::OtherSize { used_m, designed_m }, None);
    }
    let other_seed = |used: &Use| used.seed.is_some_and(|seed| seed != recipe.seed);
    if subject.uses.iter().any(other_seed) && shown(recipe).next().is_some() {
        say(Problem::OtherSeed, None);
    }
    found
}

/// Each missing file once for each biome.
fn files(subject: &Subject<'_>) -> Vec<Finding> {
    let mut asked = std::collections::BTreeMap::new();
    let mut found = Vec::new();
    for (_, biome) in known(subject.recipe) {
        let named = biome.layers.iter().map(|layer| &layer.material_asset);
        let named: BTreeSet<_> = named.filter(|file| !file.is_empty()).collect();
        for file in named {
            if *asked.entry(file).or_insert_with(|| (subject.exists)(file)) {
                continue;
            }
            found.push(Finding {
                problem: Problem::MissingFile { file: file.clone() },
                biome: Some(biome.slot),
                fix: Some(Fix::UseColor {
                    slot: biome.slot,
                    file: file.clone(),
                }),
            });
        }
    }
    found
}
