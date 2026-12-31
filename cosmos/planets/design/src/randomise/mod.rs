//! Variations of a planet: its values are changed a little or a lot, or a new
//! planet is made round what is locked.
//!
//! The result depends only on the planet, the seed, the settings and the locks,
//! and is ordinary values: nothing of it is worked out again while a game runs.
//!
//! - `vary`: other values for the biomes there are.
//! - `fresh`: a planet of its own.
//! - `chance`: the random numbers.
//!
//! Each try is looked at as the list of problems would: one that has more to
//! complain about than before is tried again, and the best is taken.

mod chance;
pub(crate) mod fresh;
#[cfg(test)]
mod tests;
mod vary;

use std::collections::BTreeSet;

use cosmos_planet::{Ground, Recipe};

use crate::checks::{self, LITTLE, Level, Subject};
use crate::edits;
use crate::map::Map;
use crate::shares::{Share, Shares};
use chance::Chance;

/// How different the result is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Amount {
    /// The same planet with other numbers. The land stays where it is.
    Little,
    /// The same biomes on other land, in another climate.
    #[default]
    Lot,
    /// Another planet. Only what is locked stays.
    Everything,
}

impl Amount {
    pub const ALL: [Self; 3] = [Self::Little, Self::Lot, Self::Everything];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub amount: Amount,
    pub seed: u64,
    /// Takes the brush strokes out. Without it all of them stay.
    pub clear_painting: bool,
}

/// Seeds are below this, short enough to read out.
pub const SEEDS: u64 = 1_000_000;
/// How often it is tried to make a planet without problems.
const TRIES: u32 = 5;
/// Cells of the map that a try is judged by: rougher than the one that is shown.
const SIZE: [usize; 2] = [256, 128];
/// A good planet has this many biomes with this much of its land.
const GOOD: (usize, f64) = (3, 0.03);

/// A variation of the planet. `None` as soon as `wanted` says no.
pub fn randomise(
    recipe: &Recipe,
    settings: &Settings,
    wanted: &(dyn Fn() -> bool + Sync),
) -> Option<Recipe> {
    let mut start = recipe.clone();
    if settings.clear_painting {
        start.strokes.clear();
    }
    let chance = Chance::new(settings.seed);
    // A new planet has nothing to be compared with.
    let aim = match settings.amount {
        Amount::Everything => 0,
        Amount::Little | Amount::Lot => judge(&start, wanted)?.0,
    };
    let mut best: Option<(usize, Recipe)> = None;
    for at in 0..TRIES {
        // Less each time, so that at last it is nearly the planet it was.
        let strength = 0.5f64.powi(at as i32);
        let mut new = BTreeSet::new();
        let mut made = match settings.amount {
            Amount::Little => vary::vary(&start, &chance, strength * vary::LITTLE, false),
            Amount::Lot => vary::vary(&start, &chance, strength, true),
            Amount::Everything => {
                let fresh = fresh::fresh(&start, &chance.of("try", &at.to_string()));
                new = fresh.new;
                fresh.recipe
            }
        };
        let (mut faults, shares) = judge(&made, wanted)?;
        if drop_unseen(&new, &mut made, &shares) {
            faults = judge(&made, wanted)?.0;
        }
        if best.as_ref().is_none_or(|(least, _)| faults < *least) {
            best = Some((faults, made));
        }
        if faults <= aim {
            break;
        }
    }
    best.map(|(_, recipe)| recipe)
}

/// How much there is to complain about, and how much each biome has.
fn judge(recipe: &Recipe, wanted: &(dyn Fn() -> bool + Sync)) -> Option<(usize, Shares)> {
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let map = Map::new_while(&ground, SIZE, wanted)?;
    let shares = Shares::of(&map);
    let subject = Subject {
        recipe,
        ground: &ground,
        map: &map,
        shares: &shares,
        uses: &[],
        // Randomising names no files.
        exists: &|_| true,
    };
    let found = checks::check(&subject, wanted)?;
    let faults = found.iter().map(|finding| match finding.problem.level() {
        Level::Error | Level::Warning => 10,
        Level::Info => 1,
    });
    let large = edits::known(recipe).filter(
        |(_, biome)| matches!(shares.share(biome.slot), Share::OfLand(share) if share >= GOOD.1),
    );
    let missing = GOOD.0.saturating_sub(large.count());
    Some((faults.sum::<usize>() + missing * 3, shares))
}

/// Takes out new biomes that hardly anybody would find. Whether there were any.
fn drop_unseen(new: &BTreeSet<String>, recipe: &mut Recipe, shares: &Shares) -> bool {
    let unseen: Vec<u8> = edits::known(recipe)
        .filter(|(id, _)| new.contains(*id))
        .map(|(_, biome)| biome.slot)
        .filter(|slot| {
            let (Share::OfLand(share) | Share::OfPlanet(share)) = shares.share(*slot);
            share < LITTLE * 2.0
        })
        .collect();
    let mut dropped = false;
    for slot in unseen {
        // A planet without a biome is one that nobody has begun.
        if recipe.biomes.len() > 1 {
            dropped |= edits::remove(recipe, slot).is_some();
        }
    }
    dropped
}
