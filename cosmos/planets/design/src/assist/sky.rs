//! The weather of a planet as an assistant reads it, and wishes for it.

use cosmos_planet::Recipe;
use cosmos_weather::{Conditions, Gas, Kind, MOST_WISHED, Need, Outcome, Wish, forecast, outcome};
use serde_json::{Map, Value, json};

use super::only;

/// Every type of weather: how strong and how often it is, or what is missing for it.
pub fn weather(recipe: &Recipe, at: &Conditions) -> Value {
    let all = forecast(at, &recipe.weather).into_iter();
    let shown = all.map(|(kind, what)| told(kind, &what, at));
    json!({
        "conditions": {
            "coldest_c": at.coldest_c,
            "warmest_c": at.warmest_c,
            "pressure_bar": at.pressure_bar,
            "air": gas(at.gas),
            "driest": at.moisture[0],
            "wettest": at.moisture[1],
            "sea": at.sea,
            "loose_ground": at.loose_ground,
            "wind_m_s": at.wind_m_s,
            "one_face": at.one_face,
        },
        "weather": shown.collect::<Vec<_>>(),
    })
}

fn told(kind: Kind, what: &Outcome, at: &Conditions) -> Value {
    match what {
        Outcome::Happens { strength, often } => json!({
            "type": kind.key(), "happens": true, "strength": strength, "often": often,
        }),
        Outcome::Forbidden => json!({
            "type": kind.key(), "happens": false, "forbidden": true,
        }),
        Outcome::Cannot { missing } => json!({
            "type": kind.key(), "happens": false, "missing": words_for(missing, at),
        }),
    }
}

/// Writes down a wish for one type: `{"type", "forbidden", "often", "strength"}`.
/// What is left out stays as it is, and null goes back to usual. More of what cannot
/// happen there is refused, with what is missing for it.
pub fn set_weather(
    recipe: &mut Recipe,
    at: &Conditions,
    asked: &Map<String, Value>,
) -> Result<Value, String> {
    const KEYS: [&str; 3] = ["forbidden", "often", "strength"];
    only(asked, &["type", "forbidden", "often", "strength"])?;
    let name = asked.get("type").and_then(Value::as_str);
    let name = name.ok_or("Say which weather with \"type\".")?;
    let kind = Kind::named(name).ok_or_else(|| {
        let known: Vec<_> = Kind::ALL.iter().map(|kind| kind.key()).collect();
        format!(
            "There is no weather \"{name}\". There is: {}.",
            known.join(", ")
        )
    })?;
    if !KEYS.iter().any(|key| asked.contains_key(*key)) {
        return Err(format!(
            "Say what to change with one of: {}.",
            KEYS.join(", ")
        ));
    }
    let mut wish: Wish = recipe.weather.of(kind);
    let number = |key: &str, old: Option<f64>| match asked.get(key) {
        None => Ok(old),
        Some(Value::Null) => Ok(None),
        Some(value) => match value.as_f64() {
            Some(times) if (0.0..=MOST_WISHED).contains(&times) => Ok(Some(times)),
            _ => Err(format!(
                "\"{key}\" must be from 0 to {MOST_WISHED}, where 1 is usual."
            )),
        },
    };
    wish.often = number("often", wish.often)?;
    wish.strength = number("strength", wish.strength)?;
    wish.forbidden = match asked.get("forbidden") {
        None => wish.forbidden,
        Some(Value::Null) => false,
        Some(value) => value
            .as_bool()
            .ok_or("\"forbidden\" must be true or false.")?,
    };
    // Forbidding it, or taking a wish back, always works. An older wish that stays
    // is not asked for now.
    let numbers = ["often", "strength"].map(|key| asked.get(key).and_then(Value::as_f64));
    let asks_for_it = !wish.is_never() && numbers.iter().any(Option::is_some);
    if asks_for_it && let Outcome::Cannot { missing } = outcome(kind, at, &recipe.weather) {
        return Err(format!(
            "{name} cannot happen on this planet. It needs {}.",
            words_for(&missing, at).join("; ")
        ));
    }
    recipe.weather.set(kind, wish);
    Ok(told(kind, &outcome(kind, at, &recipe.weather), at))
}

fn gas(gas: Gas) -> &'static str {
    match gas {
        Gas::Nitrogen => "nitrogen",
        Gas::CarbonDioxide => "carbon dioxide",
        Gas::Hydrogen => "hydrogen",
        Gas::Rock => "vapour of rock",
    }
}

fn words_for(missing: &[Need], at: &Conditions) -> Vec<String> {
    missing.iter().map(|need| words(*need, at)).collect()
}

/// What is missing, with what there is now.
fn words(need: Need, at: &Conditions) -> String {
    let share = |what: &str, least: f64, has: f64| {
        let [least, has] = [least, has].map(|share| (share * 100.0).round());
        format!("{what} of at least {least} %, and has {has} %")
    };
    let warmth = format!(
        "it is from {:.0} to {:.0} °C there",
        at.coldest_c, at.warmest_c
    );
    match need {
        Need::Air(bar) => format!("air of at least {bar} bar, and has {}", at.pressure_bar),
        Need::ThinAir(bar) => {
            format!("thin air of at most {bar} bar, and has {}", at.pressure_bar)
        }
        Need::Gas(wanted) => format!("air of {}, and has {}", gas(wanted), gas(at.gas)),
        Need::NotGas(unwanted) => format!("air of anything but {}", gas(unwanted)),
        Need::Warmth { from, to } => {
            format!("places between {from:.0} and {to:.0} °C, and {warmth}")
        }
        Need::LiquidWater => format!("places where water is liquid, and {warmth}"),
        Need::WaterClouds => format!("places where water can make clouds, and {warmth}"),
        Need::Moisture(least) => share("moisture somewhere", least, at.moisture[1]),
        Need::Dry(most) => {
            let [most, has] = [most, at.moisture[0]].map(|share| (share * 100.0).round());
            format!("a place with at most {most} % moisture, and the driest has {has} %")
        }
        Need::Sea(least) => share("sea", least, at.sea),
        Need::Land(least) => share("land", least, 1.0 - at.sea),
        Need::LooseGround(least) => share("dust or sand", least, at.loose_ground),
        Need::Wind(least) => format!("wind of at least {least} m/s, and has {}", at.wind_m_s),
        Need::RoomForStorms(storms) => format!(
            "a radius of at least {:.0} km, and has {:.0}",
            storms * at.storm_size_km,
            at.radius_km
        ),
        Need::OneFace => "one side that always looks at the star".to_owned(),
        Need::Volcanoes(least) => share("volcanoes", least, at.volcanoes),
        Need::IceOverWater(least) => share("ice over something warmer", least, at.ice_over_water),
        Need::MagneticField(least) => share("a magnetic field", least, at.magnetic_field),
        Need::ActiveStar(least) => share("a star with an activity", least, at.star_activity),
        Need::Rubble(least) => share("rubble in its way", least, at.rubble),
        Need::City(least) => share("city", least, at.city),
    }
}
