//! What an edit is done to.

use std::collections::BTreeSet;

use cosmos_settlement::{Id, Kept, Land, Settlement, buildings, district_of};

/// One part of a settlement.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pick {
    Road(Id),
    District(Id),
    Thing(Id),
    /// A building of a district, by its plot, whether somebody touched it or not.
    Building(String),
}

/// Writes generated buildings down, so that they can be changed. Those that are
/// not there any more are left out.
pub(crate) fn keep(plan: &mut Settlement, picks: &BTreeSet<Pick>, land: Option<&dyn Land>) {
    let is_kept = |plot: &String| plan.kept.iter().any(|it| it.from == *plot);
    let mut wanted: BTreeSet<&str> = picks
        .iter()
        .filter_map(|pick| match pick {
            Pick::Building(plot) if !is_kept(plot) => Some(plot.as_str()),
            _ => None,
        })
        .collect();
    if wanted.is_empty() {
        return;
    }
    let made = buildings(plan, land).into_iter();
    let made = made.filter(|it| wanted.remove(it.from.as_str()));
    let made: Vec<Kept> = made.map(Kept::from).collect();
    plan.kept.extend(made);
}

/// The picks, each once, with the touched buildings of picked districts.
pub(crate) fn with_buildings(plan: &Settlement, picks: &[Pick]) -> BTreeSet<Pick> {
    let mut all: BTreeSet<Pick> = picks.iter().cloned().collect();
    let of_district = |plot: &str| {
        let district = district_of(plot).map(Pick::District);
        district.is_some_and(|it| picks.contains(&it))
    };
    let kept = plan.kept.iter().filter(|it| of_district(&it.from));
    all.extend(kept.map(|it| Pick::Building(it.from.clone())));
    all
}

/// Whether it is locked. Roads have no lock, and that of a district holds its
/// buildings too.
pub fn is_locked(plan: &Settlement, pick: &Pick) -> bool {
    match pick {
        Pick::Road(_) => false,
        Pick::District(id) => plan.districts.iter().any(|it| it.id == *id && it.locked),
        Pick::Thing(id) => plan.things.iter().any(|it| it.id == *id && it.locked),
        Pick::Building(plot) => {
            let own = district_of(plot).map(Pick::District);
            plan.kept.iter().any(|it| it.from == *plot && it.locked)
                || own.is_some_and(|it| is_locked(plan, &it))
        }
    }
}
