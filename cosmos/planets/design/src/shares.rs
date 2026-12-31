//! How much of a planet each biome covers.
//!
//! It is counted on the [`Map`], every cell for its strongest biome: the one
//! the probe names and the eye sees there. So the shares are those of the
//! picture beside them, and together they are the whole planet.

use cosmos_planet::SLOTS;

use crate::map::Map;

/// A biome's share, as it is told to a designer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Share {
    OfLand(f64),
    /// Of a biome that is mostly under the sea.
    OfPlanet(f64),
}

/// Parts of the whole planet, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Shares {
    planet: [f64; SLOTS],
    /// What of it is above the sea.
    dry: [f64; SLOTS],
    land: f64,
}

impl Shares {
    pub fn of(map: &Map) -> Self {
        let mut out = Self {
            planet: [0.0; SLOTS],
            dry: [0.0; SLOTS],
            land: 0.0,
        };
        let mut all = 0.0;
        for (area, biome, land) in map.areas() {
            let dry = if land { area } else { 0.0 };
            all += area;
            out.land += dry;
            if let Some(slot) = biome {
                out.planet[usize::from(slot)] += area;
                out.dry[usize::from(slot)] += dry;
            }
        }
        let parts = out.planet.iter_mut().chain(&mut out.dry);
        parts.chain([&mut out.land]).for_each(|part| *part /= all);
        out
    }

    pub fn of_planet(&self, slot: u8) -> f64 {
        self.planet.get(usize::from(slot)).copied().unwrap_or(0.0)
    }

    pub fn share(&self, slot: u8) -> Share {
        let planet = self.of_planet(slot);
        let dry = self.dry.get(usize::from(slot)).copied().unwrap_or(0.0);
        if dry * 2.0 < planet {
            Share::OfPlanet(planet)
        } else if dry > 0.0 {
            Share::OfLand(dry / self.land)
        } else {
            Share::OfLand(0.0)
        }
    }

    /// How much of the planet is above the sea.
    pub fn land(&self) -> f64 {
        self.land
    }
}

#[cfg(test)]
mod tests {
    use cosmos_planet::{Ground, Recipe, Special, TileId, from_text};

    use super::*;
    use crate::map::SIZE;

    const RADIUS: f64 = 1_200_000.0;

    fn temperate() -> Recipe {
        let text = include_str!("../../world/starts/temperate.planet");
        from_text(text).unwrap().recipe
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, RADIUS, None)
    }

    fn shares(recipe: &Recipe) -> Shares {
        Shares::of(&Map::new(&ground(recipe), SIZE))
    }

    #[test]
    fn a_band_of_latitude_has_its_true_share() {
        let mut recipe = Recipe::bare();
        let mut cap = recipe.biomes["bare"].clone();
        (cap.slot, cap.place) = (9, None);
        cap.special = Some(Special {
            latitude_deg: Some([60.0, 90.0]),
            ..Special::default()
        });
        recipe.biomes.insert("cap".into(), cap);
        let shares = shares(&recipe);
        let wanted = 1.0 - 60.0f64.to_radians().sin();
        let found = shares.of_planet(9);
        assert!((found - wanted).abs() < 0.003, "{found} is not {wanted}");
        assert!((shares.of_planet(0) + found - 1.0).abs() < 1.0e-9);
    }

    #[test]
    fn shares_add_up_and_the_sea_is_told_of_the_whole_planet() {
        let recipe = temperate();
        let shares = shares(&recipe);
        let slots = 0..SLOTS as u8;
        let all: f64 = slots.clone().map(|slot| shares.of_planet(slot)).sum();
        assert!((all - 1.0).abs() < 1.0e-9);

        let floor = recipe.biomes["floor"].slot;
        let grass = recipe.biomes["grass"].slot;
        let Share::OfPlanet(sea) = shares.share(floor) else {
            panic!("the sea floor is land");
        };
        assert!((sea + shares.land() - 1.0).abs() < 0.03);
        let Share::OfLand(part) = shares.share(grass) else {
            panic!("the grass is under the sea");
        };
        assert!((part * shares.land() - shares.of_planet(grass)).abs() < 0.005);
        let on_land = slots.filter_map(|slot| match shares.share(slot) {
            Share::OfLand(part) => Some(part),
            Share::OfPlanet(_) => None,
        });
        assert!((on_land.sum::<f64>() - 1.0).abs() < 0.03);
    }

    #[test]
    fn a_biome_that_is_nowhere_has_no_share() {
        let shares = shares(&Recipe::bare());
        assert_eq!(shares.land(), 1.0);
        assert_eq!(shares.share(0), Share::OfLand(1.0));
        assert_eq!(shares.share(5), Share::OfLand(0.0));
        assert_eq!(shares.share(200), Share::OfLand(0.0));

        let mut drowned = Recipe::bare();
        drowned.land.sea_level_m = 10.0;
        let shares = self::shares(&drowned);
        assert_eq!(shares.land(), 0.0);
        assert_eq!(shares.share(0), Share::OfPlanet(1.0));
        assert_eq!(shares.share(5), Share::OfLand(0.0));
    }

    /// Against places spread over the cube's faces, by the area each stands
    /// for: another way to count, with more of them.
    #[test]
    fn the_map_counts_as_well_as_places_all_over_the_planet() {
        let recipe = temperate();
        let ground = ground(&recipe);
        let (mut found, mut all) = ([0.0; SLOTS], 0.0);
        let side = 192;
        for face in 0..6 {
            for i in 0..side * side {
                let at = [i % side, i / side].map(|v| (f64::from(v) + 0.5) / f64::from(side));
                // The area a step along each side goes over.
                let step = |by: [f64; 2]| {
                    let to = |sign: f64| {
                        TileId::root(face).up([at[0] + by[0] * sign, at[1] + by[1] * sign])
                    };
                    to(1.0) - to(-1.0)
                };
                let area = step([1.0e-4, 0.0]).cross(step([0.0, 1.0e-4])).length();
                let up = TileId::root(face).up(at);
                let sample = ground.near(up, 0.0).sample(up, 10_000.0);
                all += area;
                found[usize::from(sample.main_biome().unwrap())] += area;
            }
        }
        let shares = shares(&recipe);
        for (slot, found) in found.into_iter().enumerate() {
            let ours = shares.of_planet(slot as u8);
            assert!(
                (found / all - ours).abs() < 0.002,
                "{slot}: {ours} {}",
                found / all
            );
        }
    }
}
