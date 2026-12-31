//! The whole planet on one flat picture, twice as wide as it is high.
//!
//! Longitude runs across and latitude up, north on top, both in even steps.
//! The middle column is longitude 0, which is toward -Z, and east is to the
//! right: [`at`] and [`place`] are the only ones that know it.
//!
//! The ground is asked once for each cell and what matters of it is kept, so
//! another view or another colour paints the picture again without the ground.

use std::f64::consts::{PI, SQRT_2, TAU};

use cosmos_planet::{Color, Ground, NAMED, Paint, Patch, SLOTS, Shows, strongest};
use glam::DVec3;
use rayon::prelude::*;

use crate::chart::Climate;
use crate::look::{View, paint_color};

/// Cells across and down. Shares are counted on a map of this size, so that
/// everyone gets the same numbers.
pub const SIZE: [usize; 2] = [512, 256];

/// Cells along a block's side. Its cells share the brushes that can reach it.
const BLOCK: usize = 16;

/// The scales of the views, in the order a cell keeps its places on them.
const SCALES: [Shows; 3] = [Shows::Temperature, Shows::Moisture, Shows::Height];
const MOISTURE: usize = 1;
const HEIGHT: usize = 2;

/// Metres up for each radian along the ground that look like a slope of 45
/// degrees. At the size of a map real slopes are far too gentle to be seen.
const STEEP: f64 = 120_000.0;

/// A shade that changes nothing. Twice as much is twice as light.
const LEVEL: f64 = 128.0;

/// The way out at a place on the picture, both parts 0 to 1 from its top left.
pub fn at([x, y]: [f64; 2]) -> DVec3 {
    let (east, across) = ((x - 0.5) * TAU).sin_cos();
    let (north, level) = ((0.5 - y) * PI).sin_cos();
    DVec3::new(-east * level, north, -across * level)
}

/// Where a direction is on the picture. The other way of [`at`].
pub fn place(up: DVec3) -> [f64; 2] {
    // Taken from zero, so that a pole is in the middle and not at an edge.
    let longitude = (0.0 - up.x).atan2(0.0 - up.z);
    let latitude = up.y.atan2(up.x.hypot(up.z));
    [longitude / TAU + 0.5, 0.5 - latitude / PI]
}

/// Slots, and how much there is of each, as a vertex of the drawn ground.
type Named = ([u8; NAMED], [u8; NAMED]);

#[derive(Clone, Copy, Debug)]
struct Cell {
    biomes: Named,
    painted: Named,
    /// Its place on each of the [`SCALES`], in 65535ths.
    scales: [u16; SCALES.len()],
    /// Its temperature in tenths of a degree, also beyond the scale of the view.
    warmth: i16,
    /// How light its slope is, in parts of [`LEVEL`].
    shade: u8,
}

impl Cell {
    fn main_biome(&self) -> Option<u8> {
        let (slots, weights) = self.biomes;
        (weights[0] > 0).then_some(slots[0])
    }
}

/// A planet as cells. See the module.
#[derive(Clone, Debug)]
pub struct Map {
    size: [usize; 2],
    cells: Vec<Cell>,
}

impl Map {
    pub fn new(ground: &Ground, size: [usize; 2]) -> Self {
        Self::new_while(ground, size, &|| true).expect("it was wanted to the end")
    }

    /// `None` as soon as `wanted` says no, which it is asked for every row: a
    /// planet that is being changed makes the last map useless.
    pub fn new_while(
        ground: &Ground,
        size: [usize; 2],
        wanted: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        let size @ [width, height] = size.map(|cells| cells.max(1));
        let blocks = [width, height].map(|cells| cells.div_ceil(BLOCK));
        let patches: Vec<Patch> = (0..blocks[0] * blocks[1])
            .into_par_iter()
            .map(|block| {
                let start = [block % blocks[0], block / blocks[0]].map(|b| (b * BLOCK) as f64);
                let part = |cells: f64, axis: usize| cells / size[axis] as f64;
                let half = BLOCK as f64 * 0.5;
                let middle = at([part(start[0] + half, 0), part(start[1] + half, 1)]);
                // The way there along the picture is never the shorter one.
                let reach = (part(half, 0) * TAU).hypot(part(half, 1) * PI);
                ground.near(middle, reach)
            })
            .collect();

        let spacing = ground.radius() * PI / height as f64;
        let rows: Option<Vec<Vec<(Cell, f64)>>> = (0..height)
            .into_par_iter()
            .map(|y| {
                let first = y / BLOCK * blocks[0];
                let cell = |x| {
                    cell(
                        ground,
                        &patches[first + x / BLOCK],
                        middle(size, x, y),
                        spacing,
                    )
                };
                wanted().then(|| (0..width).map(cell).collect())
            })
            .collect();
        let (mut cells, heights): (Vec<_>, Vec<_>) = rows?.into_iter().flatten().unzip();
        cells.par_iter_mut().enumerate().for_each(|(i, cell)| {
            cell.shade = shade(&heights, size, i % width, i / width);
        });
        Some(Self { size, cells })
    }

    pub fn size(&self) -> [usize; 2] {
        self.size
    }

    /// The picture, rows from the top, each cell red, green, blue and opaque.
    /// `colors` are those of `view`: see [`colors`](crate::look::colors).
    pub fn pixels(&self, colors: &[Color; SLOTS], view: View) -> Vec<u8> {
        // Colours are mixed as light, like those of the drawn ground.
        let light = colors.map(Color::linear);
        let bare = paint_color(Paint::Nothing).linear();
        let scale = SCALES.iter().position(|scale| *scale == view.shows());
        let pixel = |cell: &Cell| {
            let light = match (scale, view) {
                (Some(scale), _) => between(&light, cell.scales[scale]),
                (None, View::Painted) => mixed(&light, cell.painted, bare),
                (None, _) => {
                    let shade = f32::from(cell.shade) / LEVEL as f32;
                    mixed(&light, cell.biomes, bare).map(|part| part * shade)
                }
            };
            let Color([r, g, b]) = Color::from_linear(light);
            [r, g, b, 255]
        };
        let mut out = vec![0; self.cells.len() * 4];
        out.par_chunks_mut(self.size[0] * 4)
            .zip(self.cells.par_chunks(self.size[0]))
            .for_each(|(out, cells)| {
                for (out, cell) in out.chunks_exact_mut(4).zip(cells) {
                    out.copy_from_slice(&pixel(cell));
                }
            });
        out
    }

    /// A good example of the biome in `slot`: as deep inside a large area of it
    /// as there is. `None` when it is the strongest one nowhere on the map.
    pub fn example(&self, slot: u8) -> Option<DVec3> {
        let [width, _] = self.size;
        let depths = self.depths(|cell| cell.main_biome() == Some(slot));
        let inside = depths.into_iter().zip(&self.cells).enumerate();
        let best = inside
            .filter(|(_, (depth, _))| *depth > 0.0)
            .map(|(i, (depth, cell))| {
                // Of a narrow biome no place is deep, but some are all of it.
                let score = depth * f64::from(cell.biomes.1[0]);
                // One that is everywhere is shown at the equator.
                (i, score, self.area(i / width))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
        best.map(|(i, ..)| middle(self.size, i % width, i / width))
    }

    /// The area of every cell, all but the unit of it, its strongest biome and
    /// whether its ground is above the sea.
    pub(crate) fn areas(&self) -> impl Iterator<Item = (f64, Option<u8>, bool)> {
        self.cells.iter().enumerate().map(|(i, cell)| {
            // The coast is at the middle of the scale of heights.
            let land = cell.scales[HEIGHT] > u16::MAX / 2;
            (self.area(i / self.size[0]), cell.main_biome(), land)
        })
    }

    /// The area of every cell as in [`Self::areas`], its climate, and whether it
    /// is above the sea.
    pub(crate) fn climates(&self) -> impl Iterator<Item = (f64, Climate, bool)> {
        let cells = self.cells.iter().zip(self.areas());
        cells.map(|(cell, (area, _, land))| {
            let climate = Climate {
                temperature_c: f64::from(cell.warmth) / 10.0,
                moisture: f64::from(cell.scales[MOISTURE]) / f64::from(u16::MAX) * 100.0,
            };
            (area, climate, land)
        })
    }

    /// Cells are narrower toward the poles.
    fn area(&self, row: usize) -> f64 {
        middle_latitude(self.size, row).cos()
    }

    /// How far each cell that is `inside` is from the nearest one that is not,
    /// about, as an angle. At most half around the planet.
    fn depths(&self, inside: impl Fn(&Cell) -> bool) -> Vec<f64> {
        let [width, height] = self.size;
        let far = |cell| if inside(cell) { PI } else { 0.0 };
        let mut depths: Vec<f64> = self.cells.iter().map(far).collect();
        let down = PI / height as f64;
        let mut visit = |x: usize, y: usize, row: Option<usize>, back: usize| {
            let across = TAU / width as f64 * self.area(y);
            let [left, right] = [width - 1, 1].map(|by| (x + by) % width);
            let beside = if back == 1 { left } else { right };
            let mut depth = depths[y * width + x].min(depths[y * width + beside] + across);
            if let Some(row) = row {
                let slant = across.hypot(down);
                for (x, step) in [(left, slant), (x, down), (right, slant)] {
                    depth = depth.min(depths[row * width + x] + step);
                }
            }
            depths[y * width + x] = depth;
        };
        // Down and up again finds every way but those past the picture's sides,
        // which the second time finds.
        for _ in 0..2 {
            for y in 0..height {
                (0..width).for_each(|x| visit(x, y, y.checked_sub(1), 1));
            }
            for y in (0..height).rev() {
                let below = Some(y + 1).filter(|row| *row < height);
                (0..width).rev().for_each(|x| visit(x, y, below, 0));
            }
        }
        depths
    }
}

/// The way out at the middle of a cell.
fn middle([width, height]: [usize; 2], x: usize, y: usize) -> DVec3 {
    at([
        (x as f64 + 0.5) / width as f64,
        (y as f64 + 0.5) / height as f64,
    ])
}

fn middle_latitude([_, height]: [usize; 2], row: usize) -> f64 {
    (0.5 - (row as f64 + 0.5) / height as f64) * PI
}

/// What is kept of a place, not shaded yet, and its height.
fn cell(ground: &Ground, patch: &Patch, up: DVec3, spacing: f64) -> (Cell, f64) {
    let sample = patch.sample(up, spacing);
    let mut painted = [0.0; SLOTS];
    let felt = patch.painted(up);
    painted[..felt.len()].copy_from_slice(&felt);
    let on = |scale: Shows| scale.at(ground, &sample).unwrap_or(0.0);
    let cell = Cell {
        biomes: strongest(&sample.biomes),
        painted: strongest(&painted),
        scales: SCALES.map(|scale| (on(scale) * f64::from(u16::MAX)).round() as u16),
        warmth: (sample.temperature_c * 10.0).round() as i16,
        shade: LEVEL as u8,
    };
    (cell, sample.height_m)
}

/// How light the ground of a cell is with the light from the north-west, as
/// maps have it.
fn shade(heights: &[f64], size @ [width, height]: [usize; 2], x: usize, y: usize) -> u8 {
    let height_at = |x: usize, y: usize| heights[y * width + x % width];
    let (above, below) = (y.saturating_sub(1), (y + 1).min(height - 1));
    let across = TAU / width as f64 * middle_latitude(size, y).cos() * 2.0;
    let along = PI / height as f64 * (below - above).max(1) as f64;
    let east = (height_at(x + 1, y) - height_at(x + width - 1, y)) / across / STEEP;
    let north = (height_at(x, above) - height_at(x, below)) / along / STEEP;
    let light = (1.0 + (east - north) / SQRT_2) / (1.0 + east * east + north * north).sqrt();
    (light.clamp(0.4, 1.9) * LEVEL).round() as u8
}

/// The colours of the named slots, by how much there is of each.
fn mixed(light: &[[f32; 3]; SLOTS], (slots, weights): Named, bare: [f32; 3]) -> [f32; 3] {
    if weights[0] == 0 {
        return bare;
    }
    let mut out = [0.0; 3];
    for (slot, weight) in slots.into_iter().zip(weights) {
        let color = light[usize::from(slot)];
        let weight = f32::from(weight) / 255.0;
        out.iter_mut()
            .zip(color)
            .for_each(|(out, part)| *out += part * weight);
    }
    out
}

/// The colour at a place on a scale, between those of its two nearest steps.
fn between(light: &[[f32; 3]; SLOTS], at: u16) -> [f32; 3] {
    let at = f32::from(at) / f32::from(u16::MAX) * (SLOTS - 1) as f32;
    let below = (at as usize).min(SLOTS - 2);
    let part = at - below as f32;
    std::array::from_fn(|i| light[below][i] * (1.0 - part) + light[below + 1][i] * part)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use cosmos_planet::{Recipe, Stroke, StrokeKind, from_text};

    use super::*;
    use crate::look::colors;

    const RADIUS: f64 = 1_200_000.0;
    const SMALL: [usize; 2] = [128, 64];

    fn temperate() -> Recipe {
        let text = include_str!("../../world/starts/temperate.planet");
        from_text(text).unwrap().recipe
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, RADIUS, None)
    }

    fn dab(kind: StrokeKind, amount: f64, biome: &str, up: DVec3) -> Stroke {
        Stroke {
            id: "s".into(),
            kind,
            amount,
            biome: biome.into(),
            radius_m: 200_000.0,
            soft: 0.5,
            path: vec![Stroke::point(up)],
            hidden: false,
            other: Default::default(),
        }
    }

    fn pixel(map: &Map, pixels: &[u8], up: DVec3) -> [u8; 3] {
        let [x, y] = place(up);
        let [width, height] = map.size();
        let x = ((x * width as f64) as usize).min(width - 1);
        let y = ((y * height as f64) as usize).min(height - 1);
        let first = (y * width + x) * 4;
        [pixels[first], pixels[first + 1], pixels[first + 2]]
    }

    #[test]
    fn north_is_up_and_east_is_right() {
        let near = |a: DVec3, b: DVec3| assert!(a.distance(b) < 1.0e-12, "{a} {b}");
        near(at([0.5, 0.5]), DVec3::NEG_Z);
        near(at([0.3, 0.0]), DVec3::Y);
        // East is where the ground goes as the planet turns about its north.
        near(at([0.75, 0.5]), DVec3::Y.cross(DVec3::NEG_Z));
    }

    #[test]
    fn a_place_comes_back_from_the_picture() {
        for i in 0..400 {
            let [x, y] = [f64::from(i % 20), f64::from(i / 20)].map(|v| (v + 0.5) / 20.0);
            let back = place(at([x, y]) * 3.0);
            assert!((back[0] - x).abs() + (back[1] - y).abs() < 1.0e-12);
        }
        assert_eq!(place(DVec3::Y), [0.5, 0.0]);
        assert_eq!(place(DVec3::NEG_Y), [0.5, 1.0]);
    }

    #[test]
    fn a_smooth_planet_has_its_one_exact_colour() {
        let recipe = Recipe::bare();
        let map = Map::new(&ground(&recipe), SMALL);
        for view in [View::Natural, View::Biomes] {
            let pixels = map.pixels(&colors(&recipe, view, None), view);
            assert_eq!(pixels.len(), SMALL[0] * SMALL[1] * 4);
            assert!(pixels.chunks(4).all(|p| p == [0x79, 0x77, 0x72, 255]));
        }
        let mut empty = recipe;
        empty.biomes.clear();
        let map = Map::new(&ground(&empty), SMALL);
        let pixels = map.pixels(&[Color::default(); SLOTS], View::Biomes);
        assert_eq!(pixels[..4], [0x79, 0x77, 0x72, 255]);
        assert_eq!(map.example(0), None);
    }

    /// The colours of the values themselves, worked out from the ground.
    #[test]
    fn one_map_serves_every_view_whatever_its_ground_shows() {
        let mut recipe = temperate();
        recipe.strokes = vec![dab(StrokeKind::Moisture, 30.0, "", DVec3::X)];
        let plain = Map::new(&ground(&recipe), SMALL);
        let other = Map::new(&ground(&recipe).showing(Shows::Painted), SMALL);
        for view in View::ALL {
            let colors = colors(&recipe, view, None);
            let pixels = plain.pixels(&colors, view);
            assert_eq!(pixels, other.pixels(&colors, view));
            assert!(pixels.chunks(4).any(|p| p != &pixels[..4]), "{view:?}");
        }
        let grays = std::array::from_fn(|step| Color([step as u8 * 8; 3]));
        let pixels = plain.pixels(&grays, View::Temperature);
        let ground = ground(&recipe);
        for (i, pixel) in pixels.chunks(4).enumerate() {
            let up = middle(SMALL, i % SMALL[0], i / SMALL[0]);
            let sample = ground.near(up, 0.0).sample(up, 1000.0);
            let step = Shows::Temperature.at(&ground, &sample).unwrap() * 31.0;
            let (low, high) = (step.floor() * 8.0, step.ceil() * 8.0);
            let gray = f64::from(pixel[0]);
            assert!(gray >= low - 1.0 && gray <= high + 1.0, "{gray} {step}");
        }
    }

    #[test]
    fn paint_is_where_it_was_painted() {
        for up in [DVec3::X, DVec3::Y, DVec3::Z, at([0.999, 0.4])] {
            let mut recipe = temperate();
            recipe.strokes = vec![dab(StrokeKind::Temperature, 9.0, "", up)];
            let map = Map::new(&ground(&recipe), SMALL);
            let pixels = map.pixels(&colors(&recipe, View::Painted, None), View::Painted);
            assert_eq!(pixel(&map, &pixels, up), paint_color(Paint::Warmer).0);
            assert_eq!(pixel(&map, &pixels, -up), paint_color(Paint::Nothing).0);
        }
    }

    /// Cells share the brushes of their block, and none may miss one.
    #[test]
    fn blocks_leave_no_brush_out() {
        let mut recipe = temperate();
        recipe.strokes = (0..60)
            .map(|i| {
                let up = at([f64::from(i) / 60.0, f64::from(i * 7 % 60) / 59.0]);
                dab(StrokeKind::Biome, 0.0, "desert", up)
            })
            .collect();
        let ground = ground(&recipe);
        let all = ground.near(DVec3::ZERO, 2.0);
        for size in [SMALL, [40, 20], [7, 3]] {
            let map = Map::new(&ground, size);
            for (i, cell) in map.cells.iter().enumerate() {
                let up = middle(size, i % size[0], i / size[0]);
                assert_eq!(cell.biomes, strongest(&all.sample(up, 1000.0).biomes));
            }
        }
    }

    #[test]
    fn slopes_toward_the_north_west_are_light() {
        let size = [64, 32];
        let hill: Vec<f64> = (0..64 * 32)
            .map(|i| {
                let [x, y] = [i % 64, i / 64].map(|v| v as f64);
                30_000.0 - 3000.0 * (x - 32.0).hypot(y - 16.0)
            })
            .collect();
        let level = LEVEL as u8;
        assert!(shade(&hill, size, 28, 12) > level);
        assert!(shade(&hill, size, 36, 20) < level);
        assert_eq!(shade(&[5.0; 64 * 32], size, 0, 0), level);
    }

    #[test]
    fn an_example_is_deep_inside_its_biome() {
        let recipe = temperate();
        let ground = ground(&recipe);
        let map = Map::new(&ground, SIZE);
        let here = |up: DVec3| ground.near(up, 0.0).sample(up, 1000.0).main_biome();
        for (id, biome) in &recipe.biomes {
            let up = map.example(biome.slot).expect(id);
            assert_eq!(here(up), Some(biome.slot), "{id}");
            // A beach is narrower than a cell, and peaks are not much wider.
            if biome.special.is_some() && id != "floor" {
                continue;
            }
            let side = up.any_orthonormal_vector();
            for turn in 0..16 {
                let way = side.rotate_axis(up, f64::from(turn) * TAU / 16.0);
                let near = (up + way * 0.02).normalize();
                assert_eq!(here(near), Some(biome.slot), "{id}");
            }
        }
        assert_eq!(map.example(30), None);
    }

    #[test]
    fn an_example_is_in_the_larger_of_two_areas() {
        // Across the picture's sides, and small but wide on it at the pole.
        let (large, small) = (DVec3::Z, DVec3::Y);
        let mut recipe = temperate();
        recipe.biomes.get_mut("rain").unwrap().place = None;
        recipe.strokes = [(large, 300_000.0), (small, 200_000.0)]
            .map(|(up, radius_m)| Stroke {
                radius_m,
                ..dab(StrokeKind::Biome, 0.0, "rain", up)
            })
            .into();
        let map = Map::new(&ground(&recipe), SIZE);
        let found = map.example(recipe.biomes["rain"].slot).unwrap();
        assert!(found.distance(large) < 0.03, "{found}");
    }

    #[test]
    fn a_biome_that_is_everywhere_is_shown_at_the_equator() {
        let map = Map::new(&ground(&Recipe::bare()), SMALL);
        assert!(map.example(0).unwrap().y.abs() < 0.03);
    }

    #[test]
    fn a_map_that_is_not_wanted_any_more_stops() {
        let ground = ground(&temperate());
        assert!(Map::new_while(&ground, SMALL, &|| false).is_none());
        let asked = AtomicUsize::new(0);
        let wanted = || asked.fetch_add(1, Ordering::Relaxed) < 5;
        assert!(Map::new_while(&ground, [128, 1024], &wanted).is_none());
        assert!(asked.into_inner() < 1024);
    }
}
