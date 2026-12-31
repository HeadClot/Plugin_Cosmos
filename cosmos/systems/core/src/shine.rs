//! How stars look, and how a body that is too small to see is drawn: a point
//! under 2 pixels, a sphere above that.
//!
//! Only numbers: the drawing is in `systems/component/src/draw/far.rs`. Amounts of
//! light are linear, and as the engine counts them: a surface that shines by itself
//! has its colour times its glow.
//!
//! **No visible jump.** Between [`POINT_PX`] and [`SPHERE_PX`] both are drawn, and
//! the shares of the two add up to 1. Both give off the same light there.
//!
//! **No flashing.** Everything here changes over seconds, never faster than 3 times
//! in one: see [`flares`] and [`boil`].

use std::f64::consts::PI;

use glam::DVec3;

use crate::color::{linear, starlight};
use crate::constants::SUN_RADIUS_KM;
use crate::model::Star;
use crate::nearby::lively;
use crate::random::Random;

/// A body less wide than this is only a point.
pub const POINT_PX: f64 = 2.0;
/// A body at least as wide as this is only a sphere.
pub const SPHERE_PX: f64 = 4.0;
/// How wide the soft dot of a point is at least: the standard deviation, in pixels.
/// Smaller ones would change their brightness as they move from pixel to pixel.
const LEAST_SPREAD_PX: f64 = 0.6;

/// How many pixels a sphere is wide. `pixels` is how many of them something as long
/// as its distance covers. Endless from inside.
pub fn pixels_across(radius_m: f64, distance_m: f64, pixels: f64) -> f64 {
    let beside = distance_m * distance_m - radius_m * radius_m;
    if beside <= 0.0 {
        return f64::INFINITY;
    }
    2.0 * radius_m / libm::sqrt(beside) * pixels
}

fn smooth(low: f64, high: f64, at: f64) -> f64 {
    let part = ((at - low) / (high - low)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// The dot that stands for a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// How much of the body is drawn as the dot, 0 to 1. The rest is the sphere.
    pub share: f64,
    /// The dot's standard deviation, in pixels.
    pub spread_px: f64,
    /// How bright the middle of the dot is, for a body whose disc is 1 bright on
    /// average.
    pub peak: f64,
}

/// The dot for a body that is `pixels` wide. `None` once it is all sphere.
///
/// From 2 pixels up it gives off exactly as much light as the disc. Smaller bodies
/// get less with their width and not with their area: the eye sees a point with a
/// quarter of the light as half as bright, and by the area alone a planet would be
/// gone from the sky long before it is in reality.
pub fn point(pixels: f64) -> Option<Point> {
    let share = 1.0 - smooth(POINT_PX, SPHERE_PX, pixels);
    if share <= 0.0 || pixels.is_nan() || pixels <= 0.0 {
        return None;
    }
    let light = PI / 4.0 * pixels * pixels.max(POINT_PX);
    // As wide as the disc, whose own standard deviation is a quarter of its width.
    let spread_px = (pixels / 4.0).max(LEAST_SPREAD_PX);
    Some(Point {
        share,
        spread_px,
        peak: light / (2.0 * PI * spread_px * spread_px),
    })
}

/// A star's light, as the level has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub place: DVec3,
    /// Linear.
    pub color: [f32; 3],
    pub candelas: f64,
    pub reach_m: f64,
}

/// What of a lamp's light arrives `distance_m` away, by the engine's own rule for
/// point lights.
fn arrives(lamp: &Lamp, distance_m: f64) -> f64 {
    let part = distance_m / lamp.reach_m;
    if part.is_nan() || part >= 1.0 {
        return 0.0;
    }
    lamp.candelas * (1.0 - part * part * part * part) / (distance_m * distance_m + 0.0001)
}

/// How bright the disc of an evenly lit ball is on average, for a surface that
/// throws back all light. `cos` is that of the angle between the light and the eye,
/// seen from the ball: 1 is a full disc, -1 a dark one.
fn phase(cos: f64) -> f64 {
    let angle = libm::acos(cos.clamp(-1.0, 1.0));
    2.0 / 3.0 * (libm::sin(angle) + (PI - angle) * libm::cos(angle)) / (PI * PI)
}

/// How bright the disc of a body without light of its own is on average, seen from
/// `eye`. `color` is linear, and `night` what the body shines by itself.
pub fn disc_light(
    place: DVec3,
    color: [f32; 3],
    night: f32,
    lamps: &[Lamp],
    eye: DVec3,
) -> [f32; 3] {
    let to_eye = (eye - place).normalize_or_zero();
    let mut light = [f64::from(night); 3];
    for lamp in lamps {
        let away = lamp.place - place;
        let distance = away.length();
        if distance <= 0.0 {
            continue;
        }
        let comes = arrives(lamp, distance) * phase(away.dot(to_eye) / distance);
        for (sum, part) in light.iter_mut().zip(lamp.color) {
            *sum += comes * f64::from(part);
        }
    }
    std::array::from_fn(|k| (light[k] * f64::from(color[k])) as f32)
}

/// The class of a star by its temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    O,
    B,
    A,
    F,
    G,
    K,
    M,
    BrownDwarf,
}

impl Class {
    pub fn of(temperature_k: f64) -> Self {
        const FROM: [(f64, Class); 7] = [
            (30_000.0, Class::O),
            (10_000.0, Class::B),
            (7_500.0, Class::A),
            (6_000.0, Class::F),
            (5_200.0, Class::G),
            (3_700.0, Class::K),
            (2_300.0, Class::M),
        ];
        let found = FROM.iter().find(|(least, _)| temperature_k >= *least);
        found.map_or(Class::BrownDwarf, |(_, class)| *class)
    }
}

/// One line of the table of looks.
#[derive(Clone, Copy)]
struct Row {
    kelvin: f64,
    /// How brightly the surface glows.
    glow: f64,
    /// How much darker the edge of the disc is than its middle.
    limb: f64,
    /// How bright the corona is at the edge of the disc, against the disc.
    corona: f64,
    /// Where the corona ends, in radii from the middle.
    reach: f64,
    /// How many cells of boiling gas lie side by side on one radius, for a star as
    /// large as the Sun.
    cells: f64,
    contrast: f64,
    /// How much of the surface dark spots take: 0 none, 1 a lot.
    spots: f64,
    /// How far the cells are drawn out into bands, as on a giant planet.
    bands: f64,
}

#[rustfmt::skip]
const LOOKS: [Row; 9] = [
    // A brown dwarf: an ember with bands of cloud.
    Row { kelvin: 1_000.0, glow: 0.9, limb: 0.50, corona: 0.01, reach: 1.4, cells: 5.0, contrast: 0.70, spots: 0.0, bands: 1.0 },
    Row { kelvin: 2_300.0, glow: 1.4, limb: 0.70, corona: 0.08, reach: 2.2, cells: 10.0, contrast: 0.60, spots: 0.6, bands: 0.4 },
    // M
    Row { kelvin: 3_300.0, glow: 2.5, limb: 0.75, corona: 0.20, reach: 2.8, cells: 14.0, contrast: 0.65, spots: 0.8, bands: 0.0 },
    // K
    Row { kelvin: 4_500.0, glow: 5.0, limb: 0.70, corona: 0.17, reach: 3.0, cells: 20.0, contrast: 0.60, spots: 0.6, bands: 0.0 },
    // G, the Sun
    Row { kelvin: 5_772.0, glow: 8.0, limb: 0.60, corona: 0.18, reach: 3.4, cells: 26.0, contrast: 0.55, spots: 0.45, bands: 0.0 },
    // F
    Row { kelvin: 6_800.0, glow: 11.0, limb: 0.50, corona: 0.14, reach: 3.5, cells: 30.0, contrast: 0.40, spots: 0.2, bands: 0.0 },
    // A: does not boil, and has hardly any corona.
    Row { kelvin: 9_000.0, glow: 17.0, limb: 0.40, corona: 0.08, reach: 3.5, cells: 22.0, contrast: 0.15, spots: 0.0, bands: 0.0 },
    // B
    Row { kelvin: 20_000.0, glow: 28.0, limb: 0.30, corona: 0.20, reach: 4.5, cells: 10.0, contrast: 0.12, spots: 0.0, bands: 0.0 },
    // O: a wind of gas that glows.
    Row { kelvin: 40_000.0, glow: 40.0, limb: 0.25, corona: 0.28, reach: 5.5, cells: 8.0, contrast: 0.12, spots: 0.0, bands: 0.0 },
];

/// The line for a temperature, worked out between the two nearest, so that no
/// change of temperature makes a jump.
fn row(kelvin: f64) -> Row {
    let (first, last) = (LOOKS[0], LOOKS[LOOKS.len() - 1]);
    if kelvin.is_nan() || kelvin <= first.kelvin {
        return first;
    }
    let mut pairs = LOOKS.iter().zip(&LOOKS[1..]);
    let Some((low, high)) = pairs.find(|(_, high)| kelvin < high.kelvin) else {
        return last;
    };
    let part = (kelvin - low.kelvin) / (high.kelvin - low.kelvin);
    let mix = |of: fn(&Row) -> f64| of(low) + (of(high) - of(low)) * part;
    Row {
        kelvin,
        glow: mix(|row| row.glow),
        limb: mix(|row| row.limb),
        corona: mix(|row| row.corona),
        reach: mix(|row| row.reach),
        cells: mix(|row| row.cells),
        contrast: mix(|row| row.contrast),
        spots: mix(|row| row.spots),
        bands: mix(|row| row.bands),
    }
}

/// How a star looks. Colours are linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StarLook {
    pub class: Class,
    /// The same as on the map and as the star's light in the level.
    pub color: [f32; 3],
    /// How brightly the disc glows on average.
    pub glow: f32,
    /// How much darker the edge is, for red, green and blue: it is also redder.
    pub limb: [f32; 3],
    pub corona_color: [f32; 3],
    /// How bright the corona is at the edge of the disc, against the disc.
    pub corona: f32,
    /// Where the corona ends, in radii from the middle.
    pub reach: f32,
    pub cells: f32,
    pub contrast: f32,
    pub spots: f32,
    pub bands: f32,
    /// How often it flares, 0 to 1: what the weather of its planets goes by too.
    pub activity: f32,
}

impl StarLook {
    pub fn of(star: &Star, radius_km: f64) -> Self {
        let row = row(star.temperature_k);
        let color = starlight(star).map(linear);
        // The larger the star, the larger its cells, against itself too.
        let size = (radius_km / SUN_RADIUS_KM).clamp(0.1, 1000.0);
        let class = Class::of(star.temperature_k);
        Self {
            class,
            color,
            glow: row.glow as f32,
            limb: [0.8, 1.0, 1.15].map(|part| (part * row.limb) as f32),
            // Its gas is thin and lit by the star, so it is paler.
            corona_color: color.map(|part| part + (1.0 - part) * 0.35),
            corona: row.corona as f32,
            reach: row.reach as f32,
            cells: (row.cells / libm::sqrt(size)).clamp(4.0, 40.0) as f32,
            contrast: row.contrast as f32,
            spots: row.spots as f32,
            bands: row.bands as f32,
            activity: if class == Class::BrownDwarf {
                0.0
            } else {
                lively(star.temperature_k) as f32
            },
        }
    }

    /// The light of the disc and the corona together, as if all of it came from the
    /// disc: what a point has to give.
    pub fn whole_light(&self) -> [f32; 3] {
        // The corona falls off with the 6th power of the way to its end. This is
        // that over its area, against the area of the disc.
        let wide = self.reach - 1.0;
        let corona = self.corona * 2.0 * wide * (1.0 / 7.0 + wide / 56.0);
        std::array::from_fn(|k| self.glow * (self.color[k] + self.corona_color[k] * corona))
    }

    /// How much of its light a star shows whose disc takes `share` of the height of
    /// the view. Large in the view it is dimmed, as through a dark glass, or it would
    /// be a white disc without a surface.
    pub fn dimmed(&self, share: f64) -> f32 {
        const NEAR_GLOW: f32 = 0.6;
        let near = (NEAR_GLOW / self.glow).min(1.0);
        1.0 + (near - 1.0) * smooth(0.05, 0.5, share) as f32
    }
}

/// Tells bodies apart by their ids, the same on every machine (FNV-1a).
pub fn seed_of(id: &str) -> u64 {
    id.bytes().fold(0xCBF2_9CE4_8422_2325, |seed, byte| {
        (seed ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// The most flares a star has at once.
pub const MOST_FLARES: usize = 3;
/// Each of the places in the list has time for one flare in this many seconds.
const FLARE_EVERY: f64 = 40.0;
const FLARE_RISES: f64 = 4.0;
const FLARE_FALLS: f64 = 16.0;

/// A loop of gas that breaks out of a star.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flare {
    /// Which way from the middle of the star, in its own axes.
    pub towards: [f32; 3],
    /// How bright it is now. 0: there is none.
    pub strength: f32,
    /// 0 is small, 1 large.
    pub size: f32,
}

/// The flares of a star after `seconds` of the game: always the same for the same
/// star and time, so every player sees the same ones. `seed` tells stars apart.
///
/// One takes 4 seconds to rise and 16 to die away. There are at most three in 40
/// seconds, so nothing flashes even when the game runs ten times as fast.
pub fn flares(seed: u64, activity: f32, seconds: f64) -> [Flare; MOST_FLARES] {
    std::array::from_fn(|place| {
        let late = place as f64 / MOST_FLARES as f64;
        let at = seconds / FLARE_EVERY + late;
        if !at.is_finite() {
            return Flare::default();
        }
        let turn = libm::floor(at);
        let mixed = (turn as i64 as u64).wrapping_mul(MOST_FLARES as u64);
        let mut random = Random::new(seed ^ mixed.wrapping_add(place as u64));
        let comes = random.unit() < f64::from(activity);
        let start = random.between(0.0, FLARE_EVERY - FLARE_RISES - FLARE_FALLS);
        // Spots, and with them flares, keep away from the poles.
        let height = random.between(-0.6, 0.6);
        let (sin, cos) = libm::sincos(random.between(0.0, 2.0 * PI));
        let size = random.unit();
        if !comes {
            return Flare::default();
        }
        let since = (at - turn) * FLARE_EVERY - start;
        let strength = smooth(0.0, FLARE_RISES, since)
            * (1.0 - smooth(FLARE_RISES, FLARE_RISES + FLARE_FALLS, since));
        let across = libm::sqrt(1.0 - height * height);
        Flare {
            towards: [across * cos, height, across * sin].map(|part| part as f32),
            strength: strength as f32,
            size: size as f32,
        }
    })
}

/// Two patterns of cells, of which one comes as the other goes. Their numbers stay
/// small however long a game runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boil {
    /// Which patterns: whole numbers below 256.
    pub patterns: [f32; 2],
    /// How much of the first one shows. The rest is the second.
    pub first: f32,
}

/// How long cells of boiling gas live, in seconds.
pub const CELLS_LIVE: f64 = 24.0;
/// How long dark spots last, in seconds.
pub const SPOTS_LIVE: f64 = 900.0;

/// The patterns after `seconds`, when each lives for `lives` seconds.
pub fn boil(seconds: f64, lives: f64) -> Boil {
    let at = if seconds.is_finite() {
        seconds / lives
    } else {
        0.0
    };
    let number = |at: f64| libm::floor(at).rem_euclid(256.0) as f32;
    let sin = libm::sin(PI * (at - libm::floor(at)));
    Boil {
        // The second begins and ends while only the first shows.
        patterns: [number(at), number(at + 0.5)],
        first: (sin * sin) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_text;

    fn star(kelvin: f64) -> Star {
        Star {
            temperature_k: kelvin,
            brightness_suns: 1.0,
            color_override: None,
            other: serde_json::Map::new(),
        }
    }

    fn look(kelvin: f64) -> StarLook {
        StarLook::of(&star(kelvin), SUN_RADIUS_KM)
    }

    /// All the light of a dot, summed up over the pixels as they are drawn, with its
    /// middle at `beside` from the middle of a pixel.
    fn summed(point: &Point, beside: [f64; 2]) -> f64 {
        let mut sum = 0.0;
        for x in -8..=8 {
            for y in -8..=8 {
                let [x, y] = [f64::from(x) - beside[0], f64::from(y) - beside[1]];
                let spread = 2.0 * point.spread_px * point.spread_px;
                sum += point.peak * libm::exp(-(x * x + y * y) / spread);
            }
        }
        sum
    }

    #[test]
    fn under_two_pixels_there_is_only_a_point_and_then_a_sphere() {
        assert_eq!(point(0.01).unwrap().share, 1.0);
        assert_eq!(point(2.0).unwrap().share, 1.0);
        let half = point(3.0).unwrap().share;
        assert!((half - 0.5).abs() < 1e-9);
        assert_eq!(point(4.0), None);
        assert_eq!(point(f64::INFINITY), None);
        assert_eq!(point(0.0), None);
        assert_eq!(point(f64::NAN), None);
    }

    #[test]
    fn a_point_gives_as_much_light_as_the_sphere_it_turns_into() {
        for step in 0..20 {
            let pixels = 2.0 + 0.0999 * f64::from(step);
            let disc = PI / 4.0 * pixels * pixels;
            for beside in [[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.2, 0.4]] {
                let light = summed(&point(pixels).unwrap(), beside);
                assert!(
                    (light / disc - 1.0).abs() < 0.01,
                    "{pixels}: {light}, {disc}"
                );
            }
        }
    }

    #[test]
    fn nothing_jumps_as_a_body_comes_nearer() {
        let mut before = point(0.01).unwrap();
        let mut pixels = 0.01;
        while pixels < 3.98 {
            pixels += 0.01;
            let now = point(pixels).unwrap();
            assert!((now.share - before.share).abs() < 0.01, "{pixels}");
            assert!((now.spread_px - before.spread_px).abs() < 0.01, "{pixels}");
            assert!((now.peak - before.peak).abs() < 0.02, "{pixels}");
            before = now;
        }
        // Nearly nothing is left of the dot when it goes.
        assert!(before.share < 0.001);
        // Twice as far away is half as bright, not a quarter.
        let light = |pixels: f64| summed(&point(pixels).unwrap(), [0.0; 2]);
        assert!((light(1.0) / light(0.5) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_sun_from_the_earth_is_as_wide_as_it_is() {
        // Half a degree, on a screen with 1000 pixels for 45 degrees up and down.
        let pixels = 500.0 / libm::tan(PI / 8.0);
        let across = pixels_across(695_700.0e3, 149_597_870.7e3, pixels);
        assert!((across - 11.23).abs() < 0.01, "{across}");
        assert_eq!(pixels_across(10.0, 5.0, pixels), f64::INFINITY);
        assert_eq!(pixels_across(10.0, 10.0, pixels), f64::INFINITY);
    }

    #[test]
    fn a_full_disc_is_brighter_than_a_half_one() {
        assert!((phase(1.0) - 2.0 / 3.0 / PI).abs() < 1e-12);
        // A half moon gives a third of the light of a full one.
        assert!((phase(0.0) / phase(1.0) - 1.0 / PI).abs() < 1e-12);
        assert!(phase(-1.0).abs() < 1e-12);

        // Added up over the disc of a ball that is lit from the side.
        let light = DVec3::new(0.6, 0.0, 0.8);
        let (mut sum, mut count) = (0.0, 0.0);
        for x in -200..=200 {
            for y in -200..=200 {
                let (x, y) = (f64::from(x) / 200.0, f64::from(y) / 200.0);
                let inside = 1.0 - x * x - y * y;
                if inside >= 0.0 {
                    count += 1.0;
                    sum += DVec3::new(x, y, inside.sqrt()).dot(light).max(0.0) / PI;
                }
            }
        }
        assert!((sum / count - phase(0.8)).abs() < 0.001);
    }

    #[test]
    fn a_planet_is_lit_by_its_star_and_by_itself() {
        let lamp = Lamp {
            place: DVec3::ZERO,
            color: [1.0, 0.5, 0.0],
            candelas: 6.0e22,
            reach_m: 1.0e13,
        };
        let place = DVec3::X * 1.0e11;
        let seen =
            |lamps: &[Lamp], night, eye| disc_light(place, [0.5, 0.5, 0.5], night, lamps, eye);
        let full = seen(&[lamp], 0.0, DVec3::X * 9.0e10);
        let wanted = 0.5 * 6.0 * 2.0 / 3.0 / PI;
        assert!((f64::from(full[0]) / wanted - 1.0).abs() < 1e-6, "{full:?}");
        assert!((full[1] / full[0] - 0.5).abs() < 1e-6 && full[2] == 0.0);
        let dark = seen(&[lamp], 0.1, DVec3::X * 2.0e11);
        assert!(
            dark.iter().all(|part| (part - 0.05).abs() < 1e-6),
            "{dark:?}"
        );
        // Nothing comes from beyond its reach.
        let short = Lamp {
            reach_m: 1.0e10,
            ..lamp
        };
        assert_eq!(seen(&[short], 0.0, DVec3::ZERO), [0.0; 3]);
    }

    #[test]
    fn every_class_has_its_own_look() {
        let classes = [
            (40_000.0, Class::O),
            (20_000.0, Class::B),
            (9_000.0, Class::A),
            (6_700.0, Class::F),
            (5_772.0, Class::G),
            (4_500.0, Class::K),
            (3_300.0, Class::M),
            (1_500.0, Class::BrownDwarf),
        ];
        let looks = classes.map(|(kelvin, class)| {
            let look = look(kelvin);
            assert_eq!(look.class, class, "{kelvin}");
            look
        });
        // The hotter, the brighter and the bluer.
        let blue = |look: &StarLook| look.color[2] / look.color[0];
        for two in looks.windows(2) {
            assert!(two[0].glow > two[1].glow, "{two:?}");
            assert!(blue(&two[0]) > blue(&two[1]), "{two:?}");
        }
        assert!(blue(&looks[0]) > 1.0 && blue(&looks[7]) < 0.1);
        // Red dwarfs flare most; brown dwarfs have bands instead.
        let most = looks
            .iter()
            .max_by(|a, b| a.activity.total_cmp(&b.activity));
        assert_eq!(most.unwrap().class, Class::M);
        assert!(looks[7].bands > 0.5 && looks[7].activity == 0.0);
        assert_eq!(look(f64::NAN).glow, LOOKS[0].glow as f32);
    }

    #[test]
    fn a_look_has_no_jump_between_two_temperatures() {
        let mut before = look(500.0);
        let mut kelvin = 500.0;
        while kelvin < 60_000.0 {
            kelvin *= 1.001;
            let now = look(kelvin);
            assert!((now.glow / before.glow - 1.0).abs() < 0.01, "{kelvin}");
            assert!((now.reach - before.reach).abs() < 0.01, "{kelvin}");
            assert!((now.cells - before.cells).abs() < 0.1, "{kelvin}");
            before = now;
        }
    }

    #[test]
    fn a_star_has_the_colour_of_its_light() {
        let sun = star(5_772.0);
        assert_eq!(look(5_772.0).color, starlight(&sun).map(linear));
        let green = Star {
            color_override: Some("#00ff00".to_owned()),
            ..sun
        };
        assert_eq!(StarLook::of(&green, SUN_RADIUS_KM).color, [0.0, 1.0, 0.0]);
        // Giants have few large cells.
        let giant = StarLook::of(&star(3_500.0), 100.0 * SUN_RADIUS_KM);
        assert!(giant.cells < look(3_500.0).cells / 2.0);
    }

    #[test]
    fn a_point_has_the_light_of_the_corona_too() {
        let look = look(5_772.0);
        let steps = 100_000;
        let wide = f64::from(look.reach) - 1.0;
        let corona: f64 = (0..steps)
            .map(|step| {
                let part = (f64::from(step) + 0.5) / f64::from(steps);
                let bright = f64::from(look.corona) * (1.0 - part).powi(6);
                bright * 2.0 * (1.0 + wide * part) * wide / f64::from(steps)
            })
            .sum();
        let wanted = f64::from(look.glow)
            * (f64::from(look.color[1]) + f64::from(look.corona_color[1]) * corona);
        assert!((f64::from(look.whole_light()[1]) / wanted - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_star_is_dimmed_only_when_it_is_large_in_the_view() {
        let sun = look(5_772.0);
        assert_eq!(sun.dimmed(0.01), 1.0);
        assert!((sun.glow * sun.dimmed(2.0) - 0.6).abs() < 1e-6);
        // An ember needs hardly any.
        assert!(look(1_000.0).dimmed(2.0) > 0.6);
    }

    /// How often in the worst second a value goes up and down again by a tenth or
    /// more, which is what counts as a flash.
    fn flashes(of: impl Fn(f64) -> f64, seconds: u32) -> usize {
        const FRAMES: u32 = 60;
        let mut turns = Vec::new();
        let (mut last, mut rising) = (of(0.0), None);
        for frame in 1..seconds * FRAMES {
            let time = f64::from(frame) / f64::from(FRAMES);
            let now = of(time);
            let change = now - last;
            let is_up = change > 0.0;
            if rising == Some(is_up) {
                // It goes on the same way.
                last = now;
            } else if change.abs() >= 0.1 * now.max(last) {
                turns.push(time);
                (last, rising) = (now, Some(is_up));
            }
        }
        let within = |from: f64| {
            turns
                .iter()
                .filter(|at| (from..from + 1.0).contains(at))
                .count()
        };
        // Up and down are one flash.
        turns.iter().map(|at| within(*at)).max().unwrap_or(0) / 2
    }

    #[test]
    fn nothing_flashes_more_than_three_times_a_second() {
        // The count itself works.
        let fast = |hertz: f64| move |t: f64| 1.0 + 0.5 * libm::sin(2.0 * PI * hertz * t);
        assert!(flashes(fast(5.0), 5) > 3);
        assert_eq!(flashes(fast(2.0), 5), 2);
        assert_eq!(flashes(|_| 1.0, 5), 0);

        // The game may run ten times as fast.
        for speed in [1.0, 10.0] {
            for seed in 0..5 {
                let all = |t: f64| {
                    let flares = flares(seed, 1.0, t * speed);
                    1.0 + flares
                        .iter()
                        .map(|one| f64::from(one.strength))
                        .sum::<f64>()
                };
                assert!(flashes(all, 300) <= 3, "{speed}, {seed}");
            }
            let first = |t: f64| 1.0 + f64::from(boil(t * speed, CELLS_LIVE).first);
            assert!(flashes(first, 300) <= 3, "{speed}");
        }
    }

    #[test]
    fn flares_come_and_go_without_a_jump_and_are_the_same_for_everybody() {
        let mut most: f32 = 0.0;
        for seed in 0..3 {
            for frame in 0..60 * 300 {
                let time = f64::from(frame) / 60.0;
                let [now, next] = [0.0, 1.0 / 60.0].map(|more| flares(seed, 0.9, time + more));
                for (now, next) in now.iter().zip(&next) {
                    assert!((now.strength - next.strength).abs() < 0.01, "{time}");
                    // It stays at its place as long as it shines.
                    if now.strength > 0.01 {
                        assert_eq!(now.towards, next.towards, "{time}");
                    }
                    most = most.max(now.strength);
                }
            }
        }
        assert!(most > 0.95);
        assert_eq!(flares(7, 0.5, 1234.5), flares(7, 0.5, 1234.5));
        let calm = flares(7, 0.0, 1234.5);
        assert!(calm.iter().all(|flare| flare.strength == 0.0));
        // Long games and broken numbers.
        for time in [1.0e9, -5.0, f64::NAN, f64::INFINITY] {
            let all = flares(7, 1.0, time);
            assert!(all.iter().all(|one| (0.0..=1.0).contains(&one.strength)));
        }
    }

    #[test]
    fn a_seed_is_the_published_one() {
        assert_eq!(seed_of(""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(seed_of("a"), 0xAF63_DC4C_8601_EC8C);
    }

    #[test]
    fn a_pattern_changes_only_while_it_cannot_be_seen() {
        let step = 0.01;
        let mut before = boil(0.0, CELLS_LIVE);
        for frame in 1..20_000 {
            let now = boil(f64::from(frame) * step, CELLS_LIVE);
            assert!((now.first - before.first).abs() < 0.01);
            if now.patterns[0] != before.patterns[0] {
                assert!(now.first < 0.01, "{now:?}");
            }
            if now.patterns[1] != before.patterns[1] {
                assert!(now.first > 0.99, "{now:?}");
            }
            before = now;
        }
        let late = boil(1.0e9, CELLS_LIVE);
        assert!(late.patterns.iter().all(|one| (0.0..256.0).contains(one)));
    }

    #[test]
    fn the_stars_of_a_sample_have_a_look() {
        let text = include_str!("../../samples/sol.starsystem");
        let system = from_text(text).unwrap().system;
        let sun = system
            .bodies
            .values()
            .find(|body| body.star.is_some())
            .unwrap();
        let look = StarLook::of(sun.star.as_ref().unwrap(), sun.radius_km.unwrap());
        assert_eq!(look.class, Class::G);
        assert!((look.glow - 8.0).abs() < 0.1);
    }
}
