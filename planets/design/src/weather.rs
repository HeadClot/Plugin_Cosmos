//! What counts for the weather of a planet file: how warm, wet and dusty its
//! ground really is. Which weather follows is in `cosmos_weather`.

use cosmos_planet::{Ground, Recipe, Sample};
use cosmos_weather::{Conditions, Gas, Ground as Kind, Outcome};
use glam::DVec3;

/// Places that are looked at, evenly spread.
const PLACES: usize = 1024;
/// The share of the planet at each end that counts as an exception.
const RARE: f64 = 0.02;
/// Drier than this, out of 100, the ground is dust or sand.
const DUSTY: f64 = 25.0;
/// Above this the air of a dense sky is what the ground breathes out.
const ROASTED_C: f64 = 100.0;
/// Above this the ground itself turns into vapour.
const MELTED_C: f64 = 1500.0;

/// What a planet file does not say. It follows from the system or from a designer.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    pub one_face: bool,
    /// The rest are shares from 0 to 1.
    pub magnetic_field: f64,
    pub star_activity: f64,
    pub rubble: f64,
    pub city: f64,
}

impl Default for Around {
    fn default() -> Self {
        Self {
            one_face: false,
            magnetic_field: 0.5,
            star_activity: 0.3,
            rubble: 0.2,
            city: 0.0,
        }
    }
}

impl Around {
    /// What is usual for this type of planet.
    pub fn usual(kind: Kind) -> Self {
        let at = Conditions::usual(kind);
        Self {
            one_face: at.one_face,
            magnetic_field: at.magnetic_field,
            star_activity: at.star_activity,
            rubble: at.rubble,
            city: at.city,
        }
    }
}

/// Pressure in bar and the wind in m/s of the kinds of air a file can name: thin as
/// on Mars, dense as on Titan.
fn air(name: &str) -> (f64, f64) {
    match name {
        "None" => (0.0, 0.0),
        "Thin" => (0.007, 25.0),
        "Dense" => (1.5, 10.0),
        _ => (1.0, 18.0),
    }
}

/// Directions that lie evenly on a ball, the same every time.
fn directions() -> Vec<DVec3> {
    let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    let one = |k: usize| {
        let up = 1.0 - (2.0 * k as f64 + 1.0) / PLACES as f64;
        let (east, north) = libm::sincos(golden * k as f64);
        let round = (1.0 - up * up).sqrt();
        DVec3::new(round * north, up, round * east)
    };
    (0..PLACES).map(one).collect()
}

/// The lowest and the highest, without the rarest places.
fn ends(mut values: Vec<f64>) -> [f64; 2] {
    values.sort_by(f64::total_cmp);
    let skip = (RARE * values.len() as f64) as usize;
    let end = |k: usize| values.get(k).copied().unwrap_or_default();
    [end(skip), end(values.len().saturating_sub(skip + 1))]
}

/// A share as a file has it, which can be anything.
fn part(share: f64) -> f64 {
    if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// What the weather of this planet goes by.
pub fn conditions(recipe: &Recipe, ground: &Ground, radius_m: f64, around: &Around) -> Conditions {
    let mut samples = vec![Sample::default(); PLACES];
    ground.samples(&directions(), &mut samples);
    let [coldest_c, warmest_c] = ends(samples.iter().map(|it| it.temperature_c).collect());
    let moisture = ends(samples.iter().map(|it| it.moisture / 100.0).collect());
    let is_land = |it: &&Sample| it.altitude_m > 0.0;
    let land = samples.iter().filter(is_land).count();
    let dusty = samples.iter().filter(is_land);
    let dusty = dusty.filter(|it| it.moisture < DUSTY).count();
    let (pressure_bar, wind_m_s) = air(&recipe.air);
    let gas = if warmest_c > MELTED_C {
        Gas::Rock
    } else if recipe.air == "Thin" || warmest_c > ROASTED_C {
        Gas::CarbonDioxide
    } else {
        Gas::Nitrogen
    };
    let share = |count: usize| count as f64 / PLACES as f64;
    Conditions {
        coldest_c,
        warmest_c,
        pressure_bar,
        gas,
        // Without air there is nothing to be moist.
        moisture: if pressure_bar > 0.0 {
            moisture
        } else {
            [0.0; 2]
        },
        sea: 1.0 - share(land),
        loose_ground: share(dusty),
        wind_m_s,
        radius_km: radius_m / 1000.0,
        // As on Earth, but never larger than a small planet can hold.
        storm_size_km: 1000.0,
        one_face: around.one_face,
        volcanoes: part(recipe.volcanoes),
        ice_over_water: part(recipe.ice_over_water),
        magnetic_field: around.magnetic_field,
        star_activity: around.star_activity,
        rubble: around.rubble,
        city: around.city,
    }
}

/// What each type of weather does on this planet, with what its designer wants.
pub fn report(
    recipe: &Recipe,
    ground: &Ground,
    radius_m: f64,
    around: &Around,
) -> Vec<(cosmos_weather::Kind, Outcome)> {
    let at = conditions(recipe, ground, radius_m, around);
    cosmos_weather::forecast(&at, &recipe.weather)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starts::Start;
    use cosmos_weather::{Ground as Type, Kind, Wish, Wishes, forecast};

    fn weather(start: Start) -> (Conditions, Vec<Kind>) {
        // As the system says what the planet is.
        let kind = match start {
            Start::Volcanic => Type::Lava,
            Start::Ice => Type::Ice,
            Start::Desert => Type::Desert,
            Start::Ocean => Type::Ocean,
            Start::BarrenMoon => Type::Barren,
            _ => Type::Earthlike,
        };
        weather_of(&start.recipe(0), &Around::usual(kind))
    }

    fn weather_of(recipe: &Recipe, around: &Around) -> (Conditions, Vec<Kind>) {
        // Starting planets are small; real ones have room for storms.
        let ground = Ground::new(recipe, recipe.design_radius_m, None);
        let at = conditions(recipe, &ground, 6.0e6, around);
        let all = forecast(&at, &Wishes::default()).into_iter();
        let on = all.filter(|(_, it)| matches!(it, Outcome::Happens { .. }));
        let on = on.map(|(kind, _)| kind).collect();
        (at, on)
    }

    #[test]
    fn a_wish_in_the_file_changes_the_report() {
        let mut recipe = Start::Desert.recipe(0);
        let wish = Wish {
            forbidden: true,
            ..Wish::default()
        };
        recipe.weather.set(Kind::DustStorm, wish);
        let ground = Ground::new(&recipe, recipe.design_radius_m, None);
        let all = report(&recipe, &ground, 6.0e6, &Around::usual(Type::Desert));
        let of = |kind| &all.iter().find(|(other, _)| *other == kind).unwrap().1;
        assert_eq!(*of(Kind::DustStorm), Outcome::Forbidden);
        assert!(matches!(of(Kind::Haze), Outcome::Happens { .. }), "{all:?}");
    }

    #[test]
    fn starting_planets_have_the_weather_their_names_promise() {
        let expect = |start: Start, yes: &[Kind], no: &[Kind]| {
            let (at, on) = weather(start);
            for kind in yes {
                assert!(on.contains(kind), "{start:?} without {kind:?}: {at:?}");
            }
            for kind in no {
                assert!(!on.contains(kind), "{start:?} with {kind:?}: {at:?}");
            }
        };
        use Kind::*;
        expect(
            Start::Temperate,
            &[Rain, Snow, Thunderstorm, Fog],
            &[MethaneRain, AcidClouds],
        );
        expect(Start::Ocean, &[Rain, Hurricane], &[Sandstorm]);
        // Its air is thin, as on Mars: enough for dust, too little for sand.
        expect(
            Start::Desert,
            &[DustStorm, DustDevils],
            &[Hurricane, Blizzard, Sandstorm],
        );
        expect(
            Start::Ice,
            &[Snow, Blizzard, Geysers],
            &[Hurricane, Sandstorm, Rain],
        );
        expect(Start::Volcanic, &[AshFall], &[Rain, Snow, Hurricane]);
        expect(
            Start::BarrenMoon,
            &[Flare, Meteors],
            &[Haze, Rain, Snow, DustStorm, Aurora],
        );
    }

    #[test]
    fn volcanoes_and_buried_seas_come_from_the_file() {
        let mut recipe = Start::Ice.recipe(0);
        let has = |recipe: &Recipe, kind| weather_of(recipe, &Around::default()).1.contains(&kind);
        assert!(has(&recipe, Kind::Geysers) && !has(&recipe, Kind::AshFall));
        (recipe.ice_over_water, recipe.volcanoes) = (0.0, 40.0);
        assert!(!has(&recipe, Kind::Geysers) && has(&recipe, Kind::AshFall));
        assert_eq!([part(40.0), part(-1.0), part(f64::NAN)], [1.0, 0.0, 0.0]);
    }

    #[test]
    fn real_air_brings_what_thin_air_cannot() {
        let mut recipe = Start::Desert.recipe(0);
        recipe.air = "Earthlike".to_owned();
        let (at, on) = weather_of(&recipe, &Around::default());
        assert!(on.contains(&Kind::Sandstorm), "{at:?}");
    }

    #[test]
    fn places_are_spread_evenly() {
        let mean = directions().into_iter().sum::<DVec3>() / PLACES as f64;
        assert!(mean.length() < 0.01, "{mean}");
        assert_eq!(ends(vec![]), [0.0, 0.0]);
        assert_eq!(ends((0..100).map(f64::from).collect()), [2.0, 97.0]);
    }
}
