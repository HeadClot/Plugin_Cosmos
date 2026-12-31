//! What the planet editor does for a system: it knows the ground of planet files,
//! makes new ones and changes how warm they are.
//!
//! No call may run on the thread that draws.

use cosmos_planet_editor::{open, tools};
use cosmos_system::BodyId;
use cosmos_system_design::checks::Grounds;
use cosmos_system_design::planets::Ask;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Where new planet files go, from the project's folder.
const FOLDER: &str = "assets/planets";

/// What a new planet file begins with.
pub(crate) struct New {
    /// Of the file, without its ending.
    pub file: String,
    pub name: String,
    pub start: &'static str,
    pub seed: u32,
    pub radius_km: f64,
}

/// Makes a planet file, never over another one. Gives its path from the project's
/// folder.
pub(crate) fn create(new: &New) -> Result<String, String> {
    let made = tools::create(&json!({
        "path": format!("{FOLDER}/{}.planet", new.file),
        "name": new.name,
        "start": new.start,
        "seed": new.seed,
        "radius_km": new.radius_km,
    }))?;
    let asset = made["asset"].as_str().map(str::to_owned);
    asset.ok_or("The new planet has no file.".to_owned())
}

/// Makes a planet as warm as that on average, in its own tab.
pub(crate) fn set_mean_c(asset: &str, mean_c: f64) -> Result<(), String> {
    tools::set_climate(&json!({ "path": asset, "mean_c": mean_c })).map(|_| ())
}

/// Goes to the tab of a file of any kind, or opens one, which is there a moment later.
pub(crate) fn show_tab(file: &Path) -> Result<(), String> {
    open::show_tab(file)
}

/// Asks about the ground of these planets. One that gives no answer, such as one
/// whose file is missing, is left out: other checks are about that.
pub(crate) fn grounds(asks: &BTreeMap<BodyId, Ask>) -> Grounds {
    profiling::profile_scope!("Orrery::grounds");
    let mut grounds = Grounds::default();
    for (planet, ask) in asks {
        let ways: Vec<_> = ask.places.iter().map(|(_, way)| way).collect();
        let wanted = json!({
            "path": ask.asset,
            "seed": ask.seed,
            "radius_km": ask.radius_km,
            "directions": ways,
        });
        match tools::describe(&wanted) {
            Ok(said) => read(planet, ask, &said, &mut grounds),
            Err(why) => tracing::debug!("orrery: nothing known of {}: {why}", ask.asset),
        }
    }
    grounds
}

fn read(planet: &BodyId, ask: &Ask, said: &Value, grounds: &mut Grounds) {
    let heights = said["heights_m"].as_array().into_iter().flatten();
    let heights = ask.places.iter().zip(heights);
    let heights = heights.filter_map(|((id, _), height)| Some((id.clone(), height.as_f64()?)));
    grounds.heights_m.extend(heights);
    let is_painted = said["is_painted"].as_bool() == Some(true);
    let is_other = ask.seed != 0 && said["seed"].as_u64() != Some(u64::from(ask.seed));
    if is_painted && is_other {
        grounds.painted_elsewhere.insert(planet.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_and_a_bad_one_does_no_harm() {
        let planet = BodyId::new("planet01");
        let base = BodyId::new("base0001");
        let ask = Ask {
            asset: "a.planet".to_owned(),
            seed: 7,
            radius_km: 100.0,
            places: vec![(base.clone(), [0.0, 1.0, 0.0])],
        };
        let read = |said: Value| {
            let mut grounds = Grounds::default();
            read(&planet, &ask, &said, &mut grounds);
            grounds
        };
        let said = read(json!({ "seed": 3, "is_painted": true, "heights_m": [12.5] }));
        assert_eq!(said.heights_m.get(&base), Some(&12.5));
        assert!(said.painted_elsewhere.contains(&planet));
        // Painted for exactly this land.
        let said = read(json!({ "seed": 7, "is_painted": true, "heights_m": ["high"] }));
        assert_eq!(said, Grounds::default());
        assert_eq!(read(json!(null)), Grounds::default());
    }
}
