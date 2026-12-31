//! A planet in a few numbers, for others that use one: its colour, its sea and
//! how warm it is.

use cosmos_planet::{Climate, Color, Ground, Recipe};

use crate::fields::{self, Field, Value, Whose};
use crate::look::{self, View};
use crate::map::Map;
use crate::shares::Shares;

/// Enough places for a mean of the whole planet.
const PLACES: [usize; 2] = [128, 64];

#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// The mean of what is seen from far away.
    pub color: Color,
    /// How much of the planet lies below the sea, 0 to 1.
    pub sea: f64,
    /// Somebody painted on it, so it is made for its own land.
    pub is_painted: bool,
}

impl About {
    pub fn of(recipe: &Recipe, ground: &Ground) -> Self {
        let shares = Shares::of(&Map::new(ground, PLACES));
        let colors = look::colors(recipe, View::Natural, None);
        let mut mean = [0.0; 3];
        for (slot, color) in (0_u8..).zip(colors) {
            for (mean, part) in mean.iter_mut().zip(color.0) {
                *mean += shares.of_planet(slot) * f64::from(part);
            }
        }
        Self {
            color: Color(mean.map(|part| part.round().clamp(0.0, 255.0) as u8)),
            sea: 1.0 - shares.land(),
            is_painted: recipe.strokes.iter().any(|stroke| !stroke.hidden),
        }
    }
}

/// The mean warmth of a planet at the height of its sea. It falls with the square
/// of the sine of the latitude, whose mean over a ball is a third.
pub fn mean_c(climate: &Climate) -> f64 {
    climate.equator_c + (climate.pole_c - climate.equator_c) / 3.0
}

/// Gives the planet another mean warmth. Equator and poles stay as different as
/// they are, unless one of them would be beyond what can be typed.
pub fn set_mean_c(recipe: &mut Recipe, mean: f64) {
    if !mean.is_finite() {
        return;
    }
    let by = mean - mean_c(&recipe.climate);
    let now = [recipe.climate.equator_c, recipe.climate.pole_c];
    for (key, now) in ["equator", "pole"].into_iter().zip(now) {
        let Some(field) = Field::by_key(key) else {
            continue;
        };
        // The field keeps it within its limits.
        let to = Value::Number(((now + by) * 10.0).round() / 10.0);
        let _ = fields::write(recipe, field, Whose::Planet, &to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starts::Start;

    fn about(start: Start) -> About {
        let recipe = start.recipe(0);
        let ground = Ground::new(&recipe, recipe.design_radius_m, None);
        About::of(&recipe, &ground)
    }

    #[test]
    fn a_planet_is_told_in_a_few_numbers() {
        let [ocean, desert] = [Start::Ocean, Start::Desert].map(about);
        assert!(ocean.sea > 0.7 && desert.sea < 0.1, "{ocean:?} {desert:?}");
        let [red, _, blue] = ocean.color.0;
        assert!(blue > red, "{ocean:?}");
        let [red, _, blue] = desert.color.0;
        assert!(red > blue, "{desert:?}");
        assert!(!ocean.is_painted);
    }

    #[test]
    fn another_mean_moves_equator_and_poles_alike() {
        let mut recipe = Start::Temperate.recipe(0);
        let was = recipe.climate.clone();
        set_mean_c(&mut recipe, -20.0);
        assert!((mean_c(&recipe.climate) + 20.0).abs() < 0.1);
        let apart = |climate: &Climate| climate.equator_c - climate.pole_c;
        assert!((apart(&recipe.climate) - apart(&was)).abs() < 0.11);
        assert_eq!(recipe.climate.moisture, was.moisture);
        set_mean_c(&mut recipe, f64::NAN);
        assert!((mean_c(&recipe.climate) + 20.0).abs() < 0.1);
    }

    /// The mean of the formula is the mean of the ground, up to its weather.
    #[test]
    fn the_mean_is_that_of_the_ground() {
        let mut recipe = Start::Temperate.recipe(0);
        (recipe.climate.lapse_c_per_km, recipe.climate.roughness) = (0.0, 0.0);
        let ground = Ground::new(&recipe, 1e6, None);
        let (mut total, count) = (0.0, 2000);
        let mut out = [cosmos_planet::Sample::default()];
        for at in 0..count {
            // Rows of a ball that are equally far apart are equally large.
            let y = (f64::from(at) + 0.5) / f64::from(count) * 2.0 - 1.0;
            let up = glam::DVec3::new((1.0 - y * y).sqrt(), y, 0.0);
            ground.samples(&[up], &mut out);
            total += out[0].temperature_c;
        }
        let mean = total / f64::from(count);
        assert!((mean - mean_c(&recipe.climate)).abs() < 0.01, "{mean}");
    }
}
