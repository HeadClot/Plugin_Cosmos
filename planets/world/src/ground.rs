//! From a recipe to the ground: broad shape, climate, biomes, height.
//!
//! Every place is worked out on its own, from its direction alone, in the same
//! order: the broad shape gives an altitude, latitude and altitude give the
//! climate, the climate gives the biomes, and the biomes give the final height.
//! Only whole numbers, basic arithmetic, square roots and `libm` are used, so
//! every platform gets the same digits. These rules are generator 1: once
//! released they never change (see `docs/planet-editor-spec.md`).

use std::f64::consts::FRAC_PI_2;

use glam::DVec3;

use crate::noise::{Noise, hash, smooth, unit};
use crate::recipe::{Biome, LandStyle, Recipe, SLOTS, STROKE_UNIT, ShapeKind, Special, StrokeKind};
use crate::shows::steps;
use crate::{GRID, Paint as Painted, Shows, finest_level};

/// The chart's step: 10 °C, or 10 points of moisture.
const CHART_STEP: f64 = 10.0;
/// The least two biomes mix.
const LEAST_BLEND: f64 = 0.1;

/// The first mountains are this long, on a planet that has the room.
const MOUNTAIN_SIZE_M: f64 = 60_000.0;
/// Octaves of mountains: the climate sees the first ones, whatever the detail.
const MOUNTAIN_BROAD: u32 = 5;
const MOUNTAIN_ALL: u32 = 15;
/// What the ridges of an octave come to on average.
const RIDGE_MEAN: f64 = 0.55;
/// Shares of the relief.
const MOUNTAIN_SHARE: f64 = 0.55;
const DEEPEST_SHARE: f64 = 0.5;
const INLAND_SHARE: f64 = 0.14;

/// The height of the land without mountains, as a share of the relief, by how
/// far from the coast it is.
const PROFILE: [[f64; 2]; 6] = [
    [-1.0, -DEEPEST_SHARE],
    [-0.25, -0.4],
    [-0.05, -0.03],
    [0.0, 0.0],
    [0.1, 0.02],
    [1.0, INLAND_SHARE],
];

/// The value that a share of the patches' noise is above, by that share.
/// Measured.
const PATCHES: [[f64; 2]; 13] = [
    [0.0, 0.8],
    [0.02, 0.44],
    [0.05, 0.36],
    [0.1, 0.285],
    [0.2, 0.19],
    [0.3, 0.119],
    [0.5, 0.0],
    [0.7, -0.119],
    [0.8, -0.19],
    [0.9, -0.285],
    [0.95, -0.36],
    [0.98, -0.44],
    [1.0, -0.8],
];

/// What there is to know about a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// The ground, above the planet's radius.
    pub height_m: f64,
    /// Above the sea, without what the biomes do to the ground: what climate
    /// and special biomes go by.
    pub altitude_m: f64,
    pub temperature_c: f64,
    /// 0 to 100.
    pub moisture: f64,
    /// How much of each biome there is, by slot. They add up to 1, unless the
    /// planet has none.
    pub biomes: [f64; SLOTS],
}

impl Sample {
    /// The biome there is most of.
    pub fn main_biome(&self) -> Option<u8> {
        let mut best = None;
        let mut most = 0.0;
        for (slot, &share) in self.biomes.iter().enumerate() {
            if share > most {
                most = share;
                best = Some(slot as u8);
            }
        }
        best
    }
}

#[derive(Debug)]
struct Kind {
    slot: usize,
    shape: ShapeKind,
    height: f64,
    size: f64,
    mountains: f64,
    noise: Noise,
}

/// A biome on the chart, in chart steps.
#[derive(Debug)]
struct Dot {
    slot: usize,
    temperature: f64,
    moisture: f64,
    reach: f64,
}

impl Dot {
    /// How far a climate is from it, in chart steps, squared. The lowest wins.
    fn score(&self, [t, m]: [f64; 2]) -> f64 {
        let (dt, dm) = (t - self.temperature, m - self.moisture);
        dt * dt + dm * dm - self.reach * self.reach
    }
}

#[derive(Debug)]
struct Rule {
    slot: usize,
    altitude: Option<[f64; 2]>,
    soft: f64,
    /// Sines.
    latitude: Option<[f64; 2]>,
    patches: Option<(Noise, f64, f64)>,
}

#[derive(Debug)]
enum Paint {
    Temperature(f64),
    Moisture(f64),
    Biome(usize),
}

#[derive(Debug)]
struct Brush {
    paint: Paint,
    /// Of a planet of radius 1.
    radius: f64,
    inner: f64,
    path: Vec<DVec3>,
}

impl Brush {
    /// How strongly it is felt at `up`, 0 to 1.
    fn strength(&self, up: DVec3) -> f64 {
        let mut nearest = f64::MAX;
        let mut from = match self.path.first() {
            Some(&first) => first,
            None => return 0.0,
        };
        // A path of one point is a dab.
        for &to in &self.path {
            let along = to - from;
            let length = along.length_squared();
            let t = if length > 0.0 {
                ((up - from).dot(along) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            nearest = nearest.min(up.distance_squared(from + along * t));
            from = to;
        }
        let distance = nearest.sqrt();
        if distance >= self.radius {
            0.0
        } else if distance <= self.inner {
            1.0
        } else {
            1.0 - smooth(self.inner, self.radius, distance)
        }
    }

    /// Whether it can be felt within `reach` of `centre`.
    fn touches(&self, centre: DVec3, reach: f64) -> bool {
        let mut from = match self.path.first() {
            Some(&first) => first,
            None => return false,
        };
        self.path.iter().any(|&to| {
            let middle = (from + to) * 0.5;
            let half = from.distance(to) * 0.5;
            from = to;
            centre.distance(middle) <= reach + half + self.radius
        })
    }
}

/// A planet's ground, ready to be asked. Made from a [`Recipe`] at one radius.
#[derive(Debug)]
pub struct Ground {
    seed: u64,
    radius: f64,
    shows: Shows,
    fingerprint: u64,
    range: [f64; 2],
    relief: f64,
    sea_level: f64,
    /// Features of the continents along the radius, and how much land there is.
    continent_size: f64,
    land_bias: f64,
    /// Where the one continent is, and how strongly.
    middle: Option<DVec3>,
    mountain_size: f64,
    equator: f64,
    pole: f64,
    lapse: f64,
    curve: Vec<[f64; 2]>,
    sea_influence: f64,
    roughness: f64,
    blend: f64,
    kinds: Vec<Kind>,
    dots: Vec<Dot>,
    /// The lowest lies first.
    rules: Vec<Rule>,
    brushes: Vec<Brush>,
    continents: Noise,
    ranges: Noise,
    mountains: Noise,
    warmth: Noise,
    wetness: Noise,
}

/// Straight lines between points that are in order.
fn on_curve(points: &[[f64; 2]], at: f64) -> f64 {
    let Some(&first) = points.first() else {
        return 0.0;
    };
    let mut before = first;
    for &point in points {
        if at < point[0] {
            let width = point[0] - before[0];
            if width <= 0.0 {
                return point[1];
            }
            let t = (at - before[0]) / width;
            return before[1] + (point[1] - before[1]) * t;
        }
        before = point;
    }
    before[1]
}

/// `value`, or `other` when it is not a number.
fn sound(value: f64, other: f64) -> f64 {
    if value.is_finite() { value } else { other }
}

impl Ground {
    /// `radius` is the planet's here, which can differ from the one it was
    /// designed at. `seed` replaces the file's.
    pub fn new(recipe: &Recipe, radius: f64, seed: Option<u64>) -> Self {
        let seed = seed.unwrap_or(recipe.seed);
        let climate = &recipe.climate;
        let relief = sound(recipe.land.relief_m, 0.0).max(0.0);
        let (continent_size, land_bias, one) = match recipe.land.style {
            LandStyle::Continent => (1.4, -0.35, true),
            LandStyle::Islands => (4.0, -0.22, false),
            LandStyle::Dry => (1.6, 0.75, false),
            LandStyle::Continents | LandStyle::Other(_) => (1.6, -0.06, false),
        };
        let middle = one.then(|| {
            let toward = |name| unit(crate::noise::mix(seed ^ hash(name))) - 0.5;
            // Kept off the poles, where a continent would be all ice.
            DVec3::new(
                toward(b"middle x"),
                toward(b"middle y") * 0.6,
                toward(b"middle z"),
            )
            .try_normalize()
            .unwrap_or(DVec3::X)
        });

        let mut taken = [false; SLOTS];
        let mut kinds = Vec::new();
        let mut dots = Vec::new();
        let mut rules: Vec<(i32, Rule)> = Vec::new();
        for (id, biome) in &recipe.biomes {
            let slot = usize::from(biome.slot);
            // One slot, one biome: `file::FileNote::BadSlot` tells of others.
            if slot >= SLOTS || std::mem::replace(&mut taken[slot], true) {
                continue;
            }
            kinds.push(Self::kind(seed, id, slot, biome));
            if let Some(place) = &biome.place {
                dots.push(Dot {
                    slot,
                    temperature: sound(place.temperature_c, 0.0) / CHART_STEP,
                    moisture: sound(place.moisture, 0.0) / CHART_STEP,
                    reach: sound(place.reach, 0.0).max(0.0),
                });
            }
            if let Some(special) = &biome.special
                && let Some(rule) = Self::rule(seed, id, slot, special)
            {
                rules.push((special.order, rule));
            }
        }
        rules.sort_by_key(|(order, _)| std::cmp::Reverse(*order));

        let mut curve: Vec<[f64; 2]> = climate
            .moisture
            .iter()
            .copied()
            .filter(|[at, value]| at.is_finite() && value.is_finite())
            .collect();
        curve.sort_by(|a, b| a[0].total_cmp(&b[0]));

        let shapes = |sign: f64| {
            let all = kinds.iter().map(|kind| kind.reach(sign));
            all.fold(0.0f64, f64::max)
        };
        let range = [
            -DEEPEST_SHARE * relief - shapes(-1.0),
            (INLAND_SHARE + MOUNTAIN_SHARE) * relief + shapes(1.0),
        ];
        let design = sound(recipe.design_radius_m, radius).max(1.0);
        Self {
            seed,
            radius,
            shows: Shows::Biomes,
            fingerprint: fingerprint(recipe, radius, seed),
            range,
            relief,
            sea_level: sound(recipe.land.sea_level_m, 0.0),
            continent_size,
            land_bias,
            middle,
            mountain_size: MOUNTAIN_SIZE_M.min(radius * 0.35),
            equator: sound(climate.equator_c, 0.0),
            pole: sound(climate.pole_c, 0.0),
            lapse: sound(climate.lapse_c_per_km, 0.0),
            curve,
            sea_influence: sound(climate.sea_influence, 0.0),
            roughness: sound(climate.roughness, 0.0),
            blend: sound(recipe.blend, LEAST_BLEND).max(LEAST_BLEND),
            brushes: brushes(recipe, &kinds, design),
            kinds,
            dots,
            rules: rules.into_iter().map(|(_, rule)| rule).collect(),
            continents: Noise::new(seed, "continents"),
            ranges: Noise::new(seed, "mountain ranges"),
            mountains: Noise::new(seed, "mountains"),
            warmth: Noise::new(seed, "temperature"),
            wetness: Noise::new(seed, "moisture"),
        }
    }

    fn kind(seed: u64, id: &str, slot: usize, biome: &Biome) -> Kind {
        let ground = &biome.ground;
        Kind {
            slot,
            shape: ground.shape.clone(),
            height: sound(ground.height_m, 0.0),
            size: sound(ground.size_m, 1.0).max(1.0),
            mountains: sound(ground.mountains, 1.0).clamp(0.0, 1.0),
            noise: Noise::new(seed, &format!("biome {id}")),
        }
    }

    /// `None` when it has no conditions: it is only where it is painted.
    fn rule(seed: u64, id: &str, slot: usize, special: &Special) -> Option<Rule> {
        let sine = |degrees: f64| libm::sin(degrees.clamp(0.0, 90.0).to_radians());
        let rule = Rule {
            slot,
            altitude: special
                .altitude_m
                .filter(|range| range.iter().all(|v| v.is_finite())),
            soft: sound(special.soft_m, 0.0).max(0.01),
            latitude: special
                .latitude_deg
                .filter(|range| range.iter().all(|v| v.is_finite()))
                .map(|range| range.map(sine)),
            patches: special
                .patches
                .filter(|patches| patches.size_m > 0.0 && patches.amount.is_finite())
                .map(|patches| {
                    let noise = Noise::new(seed, &format!("patches {id}"));
                    (noise, patches.size_m, on_curve(&PATCHES, patches.amount))
                }),
        };
        let any = rule.altitude.is_some() || rule.latitude.is_some() || rule.patches.is_some();
        any.then_some(rule)
    }

    /// The seed it was made with, which can be another than the file's.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// Names everything the ground depends on: two grounds with one
    /// fingerprint are the same. Colours are no part of it.
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// The same ground, its tiles naming something else than biomes. Its tiles
    /// are others, so its fingerprint is too.
    pub fn showing(mut self, shows: Shows) -> Self {
        if shows != self.shows {
            // The number of the variant, and never 0: the ground of a game is
            // named by its recipe alone.
            self.fingerprint = crate::noise::mix(self.fingerprint ^ (shows as u64 + 1));
            self.shows = shows;
        }
        self
    }

    pub fn shows(&self) -> Shows {
        self.shows
    }

    pub fn sea_level(&self) -> f64 {
        self.sea_level
    }

    /// The slots of the biomes on the climate chart, the one that suits a
    /// climate best first.
    pub fn by_climate(&self, temperature_c: f64, moisture: f64) -> Vec<u8> {
        let at = [temperature_c / CHART_STEP, moisture / CHART_STEP];
        let mut all: Vec<_> = self.dots.iter().map(|d| (d.score(at), d.slot)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, slot)| slot as u8).collect()
    }

    /// How much of each biome the climate chart gives to a climate, by slot.
    /// Special biomes and painted ones lie over it.
    pub fn climate_shares(&self, temperature_c: f64, moisture: f64) -> [f64; SLOTS] {
        let mut out = [0.0; SLOTS];
        let at = [temperature_c / CHART_STEP, moisture / CHART_STEP];
        let score = |dot: &Dot| dot.score(at);
        let lowest = self.dots.iter().map(score).fold(f64::MAX, f64::min);
        let mut total = 0.0;
        for dot in &self.dots {
            let near = 1.0 - (score(dot) - lowest) / self.blend;
            if near > 0.0 {
                out[dot.slot] = near * near;
                total += near * near;
            }
        }
        if total > 0.0 {
            out.iter_mut().for_each(|share| *share /= total);
        }
        out
    }

    /// Heights that no ground is below or above.
    pub fn range(&self) -> [f64; 2] {
        self.range
    }

    /// The distance between the finest tiles' vertices.
    pub fn finest_spacing(&self) -> f64 {
        self.radius * FRAC_PI_2 / f64::from(GRID) / f64::from(1u32 << finest_level(self.radius))
    }

    /// The part of the planet within `reach` of `centre`, both of a planet of
    /// radius 1. Asking it is quicker where there is much painting.
    pub fn near(&self, centre: DVec3, reach: f64) -> Patch<'_> {
        Patch {
            ground: self,
            brushes: self
                .brushes
                .iter()
                .filter(|b| b.touches(centre, reach))
                .collect(),
        }
    }

    /// What is at each of `places`, as directions of length 1, at the finest
    /// detail: what a player stands on. Fills `out`, which has to be as long.
    pub fn samples(&self, places: &[DVec3], out: &mut [Sample]) {
        let all = self.near(DVec3::ZERO, 2.0);
        let spacing = self.finest_spacing();
        for (place, out) in places.iter().zip(out) {
            *out = all.sample(*place, spacing);
        }
    }
}

/// The strokes that do something, in order.
fn brushes(recipe: &Recipe, kinds: &[Kind], design: f64) -> Vec<Brush> {
    let slot_of = |id: &String| {
        let slot = usize::from(recipe.biomes.get(id)?.slot);
        kinds.iter().any(|kind| kind.slot == slot).then_some(slot)
    };
    let shown = recipe.strokes.iter().filter(|stroke| !stroke.hidden);
    shown
        .filter_map(|stroke| {
            let amount = sound(stroke.amount, 0.0);
            let paint = match &stroke.kind {
                StrokeKind::Temperature => Paint::Temperature(amount),
                StrokeKind::Moisture => Paint::Moisture(amount),
                StrokeKind::Biome => Paint::Biome(slot_of(&stroke.biome)?),
                StrokeKind::Other(_) => return None,
            };
            let radius = sound(stroke.radius_m, 0.0).max(0.0) / design;
            let to_way = |point: &[i32; 3]| DVec3::from(point.map(f64::from)) / STROKE_UNIT;
            Some(Brush {
                paint,
                radius,
                inner: radius * (1.0 - sound(stroke.soft, 0.0).clamp(0.0, 1.0)),
                path: stroke.path.iter().map(to_way).collect(),
            })
        })
        .collect()
}

/// A hash of what changes the ground: the recipe without names, looks and
/// notes.
fn fingerprint(recipe: &Recipe, radius: f64, seed: u64) -> u64 {
    let mut plain = recipe.clone();
    plain.seed = seed;
    (plain.format, plain.gravity_m_s2) = (0, 0.0);
    plain.id.clear();
    plain.name.clear();
    plain.air.clear();
    // The weather and what makes it. As in a file that does not say it.
    let usual = Recipe::default();
    (plain.volcanoes, plain.ice_over_water) = (usual.volcanoes, usual.ice_over_water);
    plain.weather = usual.weather;
    plain.locked.clear();
    plain.other.clear();
    for biome in plain.biomes.values_mut() {
        biome.name.clear();
        biome.map_color = Default::default();
        biome.layers.clear();
        biome.locked.clear();
        biome.other.clear();
    }
    plain.strokes.retain(|stroke| !stroke.hidden);
    for stroke in &mut plain.strokes {
        stroke.id.clear();
        stroke.other.clear();
    }
    // Its text holds every digit, and maps are in order.
    let text = serde_json::to_vec(&plain).unwrap_or_default();
    crate::noise::mix(hash(&text) ^ radius.to_bits())
}

impl Kind {
    /// How far it can take the ground up (`sign` 1) or down (-1).
    fn reach(&self, sign: f64) -> f64 {
        let up = (self.height * sign).max(0.0);
        let down = (-self.height * sign).max(0.0);
        match self.shape {
            ShapeKind::Flat | ShapeKind::Other(_) => 0.0,
            ShapeKind::Rolling => (up + down) * 1.5,
            ShapeKind::Dunes | ShapeKind::Mesas => up * 1.2,
            ShapeKind::Craters => up * 0.6 + down * 1.6,
            ShapeKind::Cracked => down,
        }
    }

    /// What it adds to the ground at `p`, in metres from the planet's middle.
    /// What is finer than `spacing` can show is left out.
    fn height(&self, p: DVec3, spacing: f64) -> f64 {
        let least = spacing * 2.0;
        if self.height == 0.0 || self.size < least {
            return 0.0;
        }
        let p = p / self.size;
        let shape = match self.shape {
            ShapeKind::Flat | ShapeKind::Other(_) => 0.0,
            ShapeKind::Rolling => {
                let (mut total, mut strength, mut size) = (0.0, 0.5, self.size);
                let mut at = p;
                for octave in 0..8 {
                    if size < least {
                        break;
                    }
                    total += self.noise.at(octave, at) * strength;
                    at *= 2.0;
                    strength *= 0.45;
                    size *= 0.5;
                }
                total * 1.4
            }
            ShapeKind::Dunes => {
                let ridge = 1.0 - self.noise.at(0, p).abs();
                let mut total = ridge * ridge;
                if self.size * 0.25 >= least {
                    let small = 1.0 - self.noise.at(1, p * 4.0).abs();
                    total += small * small * 0.12;
                }
                total
            }
            ShapeKind::Mesas => {
                let at = self.noise.sum(3, p);
                0.6 * smooth(0.05, 0.16, at) + 0.4 * smooth(0.3, 0.4, at)
            }
            ShapeKind::Craters => {
                let mut total = 0.0;
                let mut size = 1.0;
                for octave in 0..3 {
                    if self.size * size < least {
                        break;
                    }
                    let (distance, bits) = self.noise.dot(octave, p / size);
                    let radius = 0.1 + 0.15 * unit(bits);
                    let x = distance / radius;
                    let bowl = if x < 1.0 {
                        1.3 * x * x - 1.0
                    } else if x < 1.4 {
                        let out = 1.0 - (x - 1.0) / 0.4;
                        0.3 * out * out
                    } else {
                        0.0
                    };
                    total += bowl * size * radius * 4.0;
                    size *= 0.36;
                }
                total
            }
            ShapeKind::Cracked => smooth(0.0, 0.08, self.noise.at(0, p).abs()) - 1.0,
        };
        shape * self.height
    }
}

/// Part of a planet's ground. See [`Ground::near`].
#[derive(Debug)]
pub struct Patch<'a> {
    ground: &'a Ground,
    brushes: Vec<&'a Brush>,
}

impl Patch<'_> {
    /// What is at `up`, a direction of length 1, for vertices `spacing` metres
    /// apart. Only the height depends on the spacing.
    pub fn sample(&self, up: DVec3, spacing: f64) -> Sample {
        let ground = self.ground;

        // 1. The broad shape.
        let mut inland =
            ground.continents.sum(6, up * ground.continent_size) * 1.3 + ground.land_bias;
        if let Some(middle) = ground.middle {
            inland += 0.8 * up.dot(middle);
        }
        let inland = inland.clamp(-1.0, 1.0);
        let base = on_curve(&PROFILE, inland) * ground.relief;
        let share = ground.relief * MOUNTAIN_SHARE * self.mountain_mask(up, inland);
        let (broad, fine) = if share > 0.0 {
            self.mountains(up, spacing)
        } else {
            (0.0, 0.0)
        };

        // 2. The altitude the climate goes by.
        let altitude = base + share * broad - ground.sea_level;

        // 3. The climate.
        let rough = ground.roughness;
        let warm = ground.warmth.sum(6, up * 2.7);
        let wet = ground.wetness.sum(6, up * 3.1);
        let mut temperature = ground.equator + (ground.pole - ground.equator) * up.y * up.y
            - ground.lapse * altitude.max(0.0) / 1000.0
            + rough * 24.0 * warm;
        let latitude = (up.y.abs() + rough * 0.3 * warm).clamp(0.0, 1.0);
        let coast = 1.0 - (inland.max(0.0) / 0.35).min(1.0);
        let mut moisture = on_curve(&ground.curve, latitude)
            + ground.sea_influence * 40.0 * (coast - 0.4)
            + rough * 70.0 * wet;
        for brush in &self.brushes {
            match brush.paint {
                Paint::Temperature(amount) => temperature += amount * brush.strength(up),
                Paint::Moisture(amount) => moisture += amount * brush.strength(up),
                Paint::Biome(_) => {}
            }
        }
        let moisture = moisture.clamp(0.0, 100.0);

        // 4. The biomes.
        let biomes = self.biomes(up, altitude, temperature, moisture);

        // 5. The ground.
        let p = up * ground.radius;
        let (mut kept, mut shape, mut total) = (0.0, 0.0, 0.0);
        for kind in &ground.kinds {
            let weight = biomes[kind.slot];
            if weight > 0.0 {
                total += weight;
                kept += weight * kind.mountains;
                shape += weight * kind.height(p, spacing);
            }
        }
        // Without any biome the mountains are as they are.
        kept += 1.0 - total;
        let height = base + share * (broad + fine) * kept + shape;
        Sample {
            height_m: height.clamp(ground.range[0], ground.range[1]),
            altitude_m: altitude,
            temperature_c: temperature,
            moisture,
            biomes,
        }
    }

    /// How much brushes changed `up`, by [`Paint`](Painted). Together 1.
    pub fn painted(&self, up: DVec3) -> [f64; Painted::ALL.len()] {
        let mut out = [0.0; Painted::ALL.len()];
        for brush in &self.brushes {
            let kind = match brush.paint {
                Paint::Temperature(by) if by < 0.0 => Painted::Colder,
                Paint::Temperature(_) => Painted::Warmer,
                Paint::Moisture(by) if by < 0.0 => Painted::Drier,
                Paint::Moisture(_) => Painted::Wetter,
                Paint::Biome(_) => Painted::Biome,
            };
            let felt = &mut out[kind as usize];
            *felt = brush.strength(up).max(*felt);
        }
        let all: f64 = out.iter().sum();
        if all > 1.0 {
            out.iter_mut().for_each(|felt| *felt /= all);
        }
        out[Painted::Nothing as usize] = (1.0 - all).max(0.0);
        out
    }

    /// What a vertex at `up` names: how much there is of each slot.
    pub(crate) fn named(&self, up: DVec3, sample: &Sample) -> [f64; SLOTS] {
        let shows = self.ground.shows;
        match shows {
            Shows::Biomes => sample.biomes,
            Shows::Painted => {
                let mut out = [0.0; SLOTS];
                let painted = self.painted(up);
                out[..painted.len()].copy_from_slice(&painted);
                out
            }
            _ => steps(shows.at(self.ground, sample).unwrap_or(0.0)),
        }
    }

    /// Where there are mountains, 0 to 1.
    fn mountain_mask(&self, up: DVec3, inland: f64) -> f64 {
        let ground = self.ground;
        let land = smooth(0.0, 0.18, inland);
        if land <= 0.0 || ground.relief <= 0.0 {
            return 0.0;
        }
        land * smooth(-0.12, 0.4, ground.ranges.sum(4, up * 3.3))
    }

    /// Ridges, 0 to 1: what the climate sees of them, and the detail that is
    /// added to that.
    fn mountains(&self, up: DVec3, spacing: f64) -> (f64, f64) {
        let noise = &self.ground.mountains;
        let mut size = self.ground.mountain_size;
        let mut p = up * (self.ground.radius / size);
        let (mut broad, mut fine) = (0.0, 0.0);
        let (mut strength, mut weight) = (0.5, 1.0);
        for octave in 0..MOUNTAIN_ALL {
            if octave >= MOUNTAIN_BROAD && size < spacing * 2.0 {
                break;
            }
            let ridge = 1.0 - noise.at(octave, p).abs().min(1.0);
            let ridge = ridge * ridge;
            if octave < MOUNTAIN_BROAD {
                broad += ridge * strength * weight;
            } else {
                fine += (ridge - RIDGE_MEAN) * strength * weight;
            }
            // Detail gathers on the ridges and leaves the valleys smooth.
            weight = (ridge * weight * 1.8).min(1.0);
            strength *= 0.47;
            size *= 0.5;
            p *= 2.0;
        }
        (broad, fine)
    }

    fn biomes(&self, up: DVec3, altitude: f64, temperature: f64, moisture: f64) -> [f64; SLOTS] {
        let ground = self.ground;
        let mut out = ground.climate_shares(temperature, moisture);

        let mut cover = |slot: usize, by: f64| {
            if by > 0.0 {
                out.iter_mut().for_each(|share| *share *= 1.0 - by);
                out[slot] += by;
            }
        };
        for rule in &ground.rules {
            cover(rule.slot, rule.strength(up, altitude, ground.radius));
        }
        for brush in &self.brushes {
            if let Paint::Biome(slot) = brush.paint {
                cover(slot, brush.strength(up));
            }
        }
        out
    }
}

impl Rule {
    /// How well its conditions hold, 0 to 1.
    fn strength(&self, up: DVec3, altitude: f64, radius: f64) -> f64 {
        let within = |[from, to]: [f64; 2], soft: f64, at: f64| {
            smooth(from - soft, from + soft, at) * (1.0 - smooth(to - soft, to + soft, at))
        };
        let mut strength = 1.0;
        if let Some(range) = self.altitude {
            strength *= within(range, self.soft, altitude);
        }
        if let Some(range) = self.latitude {
            // Its ends at the equator and the poles are no edges.
            let [from, to] = range;
            let open = [
                if from <= 0.0 { -1.0 } else { from },
                if to >= 1.0 { 2.0 } else { to },
            ];
            strength *= within(open, 0.02, up.y.abs());
        }
        if strength > 0.0
            && let Some((noise, size, from)) = &self.patches
        {
            let at = noise.sum(4, up * (radius / size));
            strength *= smooth(from - 0.04, from + 0.04, at);
        }
        strength
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Patches, Stroke, from_text};

    const RADIUS: f64 = 1_200_000.0;

    fn temperate() -> Recipe {
        from_text(include_str!("../starts/temperate.planet"))
            .expect("reads")
            .recipe
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, RADIUS, None)
    }

    /// Directions spread evenly over the ball, without trigonometry.
    fn places(count: u32) -> Vec<DVec3> {
        let part = |i: u32, name: &[u8]| unit(crate::noise::mix(u64::from(i) ^ hash(name))) - 0.5;
        (0..)
            .map(|i| DVec3::new(part(i, b"x"), part(i, b"y"), part(i, b"z")))
            .filter(|p| (0.01..0.25).contains(&p.length_squared()))
            .map(DVec3::normalize)
            .take(count as usize)
            .collect()
    }

    fn sample(ground: &Ground, up: DVec3) -> Sample {
        ground.near(up, 0.0).sample(up, ground.finest_spacing())
    }

    fn stroke(kind: StrokeKind, amount: f64, biome: &str, path: &[DVec3]) -> Stroke {
        Stroke {
            id: "s".into(),
            kind,
            amount,
            biome: biome.into(),
            radius_m: 60_000.0,
            soft: 0.5,
            path: path.iter().map(|&up| Stroke::point(up)).collect(),
            hidden: false,
            other: Default::default(),
        }
    }

    #[test]
    fn showing_a_value_changes_the_tiles_and_not_the_ground() {
        let recipe = temperate();
        let plain = ground(&recipe);
        let warm = ground(&recipe).showing(Shows::Temperature);
        assert_ne!(plain.fingerprint(), warm.fingerprint());
        assert_eq!(
            plain.fingerprint(),
            ground(&recipe).showing(Shows::Biomes).fingerprint()
        );
        for up in places(500) {
            let here = sample(&warm, up);
            assert_eq!(here, sample(&plain, up));
            let named = warm.near(up, 0.0).named(up, &here);
            let at: f64 = named
                .iter()
                .zip(0u32..)
                .map(|(s, i)| s * f64::from(i))
                .sum();
            let degrees = at / 31.0 * 100.0 - 50.0;
            let there = here.temperature_c.clamp(-50.0, 50.0);
            assert!((degrees - there).abs() < 1.0e-9);
        }
    }

    #[test]
    fn the_biome_that_suits_a_climate_best_comes_first() {
        let recipe = temperate();
        let ground = ground(&recipe);
        for biome in recipe.biomes.values() {
            if let Some(place) = &biome.place {
                let order = ground.by_climate(place.temperature_c, place.moisture);
                assert_eq!((order.len(), order[0]), (8, biome.slot));
            }
        }
    }

    #[test]
    fn paint_tells_what_it_did() {
        let (up, far) = (DVec3::X, -DVec3::X);
        let mut recipe = temperate();
        recipe
            .strokes
            .push(stroke(StrokeKind::Temperature, -8.0, "", &[up]));
        let colder = ground(&recipe);
        let patch = colder.near(DVec3::ZERO, 2.0);
        assert_eq!(patch.painted(up), [0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(patch.painted(far)[Painted::Nothing as usize], 1.0);
        recipe
            .strokes
            .push(stroke(StrokeKind::Biome, 0.0, "ice", &[up]));
        let both = ground(&recipe).near(DVec3::ZERO, 2.0).painted(up);
        assert_eq!(both, [0.0, 0.0, 0.5, 0.0, 0.0, 0.5]);
    }

    #[test]
    fn biomes_add_up_and_the_ground_stays_in_its_range() {
        let ground = ground(&temperate());
        let [low, high] = ground.range();
        for up in places(20_000) {
            let sample = sample(&ground, up);
            assert!((sample.biomes.iter().sum::<f64>() - 1.0).abs() < 1.0e-9);
            assert!(
                sample.height_m > low && sample.height_m < high,
                "{sample:?}"
            );
        }
    }

    #[test]
    fn the_temperate_start_has_land_sea_and_its_biomes() {
        let ground = ground(&temperate());
        let places = places(20_000);
        let mut share = [0.0; SLOTS];
        let mut land = 0.0;
        for &up in &places {
            let sample = sample(&ground, up);
            if sample.altitude_m > 0.0 {
                land += 1.0;
                if let Some(slot) = sample.main_biome() {
                    share[usize::from(slot)] += 1.0;
                }
            }
        }
        let shares: Vec<String> = share[..11]
            .iter()
            .map(|n| format!("{:.1}%", n / land * 100.0))
            .collect();
        let land = land / places.len() as f64;
        println!("land {:.0}%, biomes {shares:?}", land * 100.0);
        assert!((0.25..0.6).contains(&land), "land {land}");
        let common = share
            .iter()
            .filter(|&&n| n > 0.03 * land * places.len() as f64);
        assert!(common.count() >= 6, "{shares:?}");
    }

    /// The altitude, climate and biomes of a place do not change as the camera
    /// comes closer: only the height gets finer.
    #[test]
    fn detail_changes_the_height_alone() {
        let ground = ground(&temperate());
        for up in places(500) {
            let patch = ground.near(up, 0.0);
            let (near, far) = (patch.sample(up, 0.7), patch.sample(up, 20_000.0));
            assert_eq!(
                (
                    near.altitude_m,
                    near.temperature_c,
                    near.moisture,
                    near.biomes
                ),
                (far.altitude_m, far.temperature_c, far.moisture, far.biomes)
            );
        }
    }

    #[test]
    fn the_ground_has_no_cliffs_at_borders() {
        let ground = ground(&temperate());
        for up in places(3000) {
            let step = up.any_orthonormal_vector() / RADIUS;
            let (here, there) = (
                sample(&ground, up),
                sample(&ground, (up + step).normalize()),
            );
            let rise = (here.height_m - there.height_m).abs();
            assert!(rise < 5.0, "{rise} m up within 1 m at {up}: {here:?}");
        }
    }

    #[test]
    fn looks_and_names_do_not_change_the_fingerprint_and_ground_does() {
        let recipe = temperate();
        let before = ground(&recipe).fingerprint();
        let mut looks = recipe.clone();
        looks.name = "Other".into();
        (looks.volcanoes, looks.ice_over_water) = (0.9, 0.5);
        let fog = cosmos_weather::Wish {
            forbidden: true,
            ..Default::default()
        };
        looks.weather.set(cosmos_weather::Kind::Fog, fog);
        let grass = looks.biomes.get_mut("grass").expect("grass");
        grass.map_color = Color([1, 2, 3]);
        grass.name = "Lawn".into();
        grass.layers.clear();
        assert_eq!(ground(&looks).fingerprint(), before);

        let mut changes: Vec<Recipe> = Vec::new();
        let mut change = |edit: &dyn Fn(&mut Recipe)| {
            let mut changed = recipe.clone();
            edit(&mut changed);
            changes.push(changed);
        };
        change(&|r| r.seed = 12);
        change(&|r| r.land.sea_level_m = 5.0);
        change(&|r| r.blend = 0.7);
        change(&|r| r.biomes.get_mut("grass").expect("grass").ground.height_m = 61.0);
        change(&|r| {
            r.strokes
                .push(stroke(StrokeKind::Moisture, 5.0, "", &[DVec3::X]))
        });
        for changed in &changes {
            assert_ne!(ground(changed).fingerprint(), before);
        }
        assert_ne!(
            Ground::new(&recipe, RADIUS + 1.0, None).fingerprint(),
            before
        );
        assert_ne!(Ground::new(&recipe, RADIUS, Some(5)).fingerprint(), before);
        assert_eq!(Ground::new(&recipe, RADIUS, Some(11)).fingerprint(), before);
    }

    /// Adding a biome that is nowhere near leaves every other place alone, to
    /// the last digit.
    #[test]
    fn another_biome_does_not_change_the_others() {
        let recipe = temperate();
        let mut more = recipe.clone();
        let mut lava = recipe.biomes["grass"].clone();
        lava.slot = 20;
        let place = lava.place.as_mut().expect("a place");
        (place.temperature_c, place.moisture) = (400.0, 0.0);
        more.biomes.insert("aaa".into(), lava);
        let (one, other) = (ground(&recipe), ground(&more));
        for up in places(500) {
            assert_eq!(sample(&one, up), sample(&other, up));
        }
    }

    #[test]
    fn a_planet_shown_smaller_keeps_its_continents() {
        let recipe = temperate();
        let (large, small) = (ground(&recipe), Ground::new(&recipe, RADIUS / 2.0, None));
        let places = places(4000);
        let sea = |ground: &Ground, up| sample(ground, up).altitude_m < 0.0;
        let same = places
            .iter()
            .filter(|&&up| sea(&large, up) == sea(&small, up))
            .count();
        assert!(same as f64 > places.len() as f64 * 0.97, "{same}");
    }

    #[test]
    fn strokes_change_what_they_cover_and_nothing_else() {
        let recipe = temperate();
        let (from, to) = (DVec3::X, DVec3::new(1.0, 0.1, 0.0).normalize());
        let mut painted = recipe.clone();
        painted.strokes = vec![
            stroke(StrokeKind::Temperature, 20.0, "", &[from, to]),
            stroke(StrokeKind::Biome, 0.0, "rain", &[from, to]),
        ];
        let (before, after) = (ground(&recipe), ground(&painted));
        let middle = (from + to).normalize();
        let (was, is) = (sample(&before, middle), sample(&after, middle));
        assert!((is.temperature_c - was.temperature_c - 20.0).abs() < 1.0e-9);
        assert_eq!(is.main_biome(), Some(recipe.biomes["rain"].slot));
        // Past its radius, which is a twentieth of the planet's.
        let beside = (middle + DVec3::Z * 0.06).normalize();
        assert_eq!(sample(&before, beside), sample(&after, beside));

        // Asked for a part of the planet, the strokes there still count.
        let near = after.near(middle, 1.0e-6).sample(middle, 1.0);
        let all = after.near(DVec3::ZERO, 2.0).sample(middle, 1.0);
        assert_eq!(near, all);
        assert!(after.near(DVec3::Z, 1.0e-6).brushes.is_empty());

        // A dab is a stroke of one point, and a hidden one does nothing.
        painted.strokes = vec![stroke(StrokeKind::Moisture, -200.0, "", &[from])];
        assert_eq!(sample(&ground(&painted), from).moisture, 0.0);
        painted.strokes[0].hidden = true;
        assert_eq!(ground(&painted).fingerprint(), before.fingerprint());
    }

    #[test]
    fn special_biomes_keep_to_their_conditions() {
        let mut recipe = temperate();
        let caps = Special {
            order: -5,
            latitude_deg: Some([70.0, 90.0]),
            ..Special::default()
        };
        let mut cap = recipe.biomes["ice"].clone();
        (cap.slot, cap.place, cap.special) = (21, None, Some(caps));
        recipe.biomes.insert("cap".into(), cap.clone());
        cap.slot = 22;
        cap.special = Some(Special {
            order: 50,
            patches: Some(Patches {
                size_m: 50_000.0,
                amount: 0.3,
            }),
            ..Special::default()
        });
        recipe.biomes.insert("field".into(), cap.clone());
        // Without a condition it is only where it is painted.
        (cap.slot, cap.special) = (23, Some(Special::default()));
        recipe.biomes.insert("painted".into(), cap);
        let ground = ground(&recipe);
        assert_eq!(sample(&ground, DVec3::Y).main_biome(), Some(21));
        let (mut field, mut lands) = (0.0, 0.0);
        for up in places(8000) {
            let sample = sample(&ground, up);
            if up.y.abs() < 0.9 {
                assert_eq!(sample.biomes[21], 0.0);
            }
            assert_eq!(sample.biomes[23], 0.0);
            if sample.altitude_m > 10.0 && sample.altitude_m < 2000.0 && up.y.abs() < 0.9 {
                lands += 1.0;
                field += sample.biomes[22];
            }
        }
        assert!((0.2..0.4).contains(&(field / lands)), "{}", field / lands);
    }

    #[test]
    fn odd_values_still_make_ground() {
        let mut recipe = temperate();
        recipe.biomes.clear();
        recipe.climate.moisture.clear();
        recipe.land.relief_m = f64::NAN;
        recipe.blend = -3.0;
        let ground = Ground::new(&recipe, 1000.0, None);
        let sample = sample(&ground, DVec3::Z);
        assert!(sample.height_m.is_finite());
        assert_eq!(sample.main_biome(), None);
    }

    /// Generator 1, to the last digit. If this fails on one platform, the
    /// planet is another one there. If it fails after a change, finished
    /// planets would move: that needs a new generator.
    #[test]
    fn the_digits_of_generator_1() {
        let mut recipe = temperate();
        recipe.strokes = vec![
            stroke(StrokeKind::Moisture, 30.0, "", &[DVec3::X, DVec3::Z]),
            stroke(StrokeKind::Biome, 0.0, "desert", &[DVec3::NEG_X]),
        ];
        let shapes = ["flat", "rolling", "dunes", "mesas", "craters", "cracked"];
        for (biome, shape) in recipe.biomes.values_mut().zip(shapes.iter().cycle()) {
            biome.ground.shape = serde_json::from_value((*shape).into()).expect("a shape");
            biome.ground.height_m = 50.0;
        }
        let ground = ground(&recipe);
        let mut at = places(4000);
        at.extend([DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::Z]);
        let mut digits = [0u64; 5];
        for up in at {
            let sample = sample(&ground, up);
            let biomes = sample
                .biomes
                .iter()
                .fold(0, |all, share| crate::noise::mix(all ^ share.to_bits()));
            let parts = [
                sample.height_m.to_bits(),
                sample.altitude_m.to_bits(),
                sample.temperature_c.to_bits(),
                sample.moisture.to_bits(),
                biomes,
            ];
            for (digits, part) in digits.iter_mut().zip(parts) {
                *digits = crate::noise::mix(*digits ^ part);
            }
        }
        assert_eq!(digits.map(|d| format!("{d:016x}")), GENERATOR_1);
    }

    /// Height, altitude, temperature, moisture and biomes.
    const GENERATOR_1: [&str; 5] = [
        "b58d3d59f11951fd",
        "e2b764a5ce3575ce",
        "e981d185b72dafa2",
        "d24a9193280fb75d",
        "5ce9a211c01de95a",
    ];
}
