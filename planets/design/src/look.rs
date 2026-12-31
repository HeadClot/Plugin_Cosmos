//! The ways to look at a planet.
//!
//! The renderer knows none of them. It gives each of a tile's slots the colour
//! the recipe names for it, so a view is a ground whose tiles name other things
//! ([`View::shows`]) with a recipe of other colours ([`display`]). A change of
//! colour alone builds no tile.

use std::sync::Arc;

use cosmos_planet::{Biome, Color, Ground, Paint, Recipe, SLOTS, Shows};

use crate::edits;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    #[default]
    Natural,
    /// Flat map colours.
    Biomes,
    Temperature,
    Moisture,
    Height,
    Painted,
}

impl View {
    pub const ALL: [Self; 6] = [
        Self::Natural,
        Self::Biomes,
        Self::Temperature,
        Self::Moisture,
        Self::Height,
        Self::Painted,
    ];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    /// What the tiles have to name for it.
    pub fn shows(self) -> Shows {
        match self {
            Self::Natural | Self::Biomes => Shows::Biomes,
            Self::Temperature => Shows::Temperature,
            Self::Moisture => Shows::Moisture,
            Self::Height => Shows::Height,
            Self::Painted => Shows::Painted,
        }
    }
}

/// Colours with straight lines between them, by their place from 0 to 1.
type Ramp = &'static [(f64, [u8; 3])];

/// Told apart by people who see no red or no green too: both ends are dark in
/// other hues, the middle is light.
const TEMPERATURE: Ramp = &[
    (0.0, [0x2b, 0x2f, 0x7f]),
    (0.25, [0x3f, 0x7f, 0xc4]),
    (0.5, [0xe9, 0xee, 0xee]),
    (0.75, [0xf0, 0x9a, 0x42]),
    (1.0, [0x96, 0x1e, 0x1e]),
];
const MOISTURE: Ramp = &[
    (0.0, [0xc9, 0x9a, 0x55]),
    (0.4, [0xec, 0xe2, 0xb8]),
    (0.7, [0x62, 0xb5, 0xa9]),
    (1.0, [0x15, 0x4f, 0x7d]),
];
/// The coast is at the middle, between two steps: see [`Shows::at`].
const HEIGHT: Ramp = &[
    (0.0, [0x10, 0x25, 0x50]),
    (0.49, [0x78, 0xb4, 0xd8]),
    (0.51, [0x4f, 0x8a, 0x4b]),
    (0.65, [0xb9, 0xb0, 0x6a]),
    (0.82, [0x86, 0x5d, 0x42]),
    (1.0, [0xfa, 0xfa, 0xfa]),
];

/// For what has no biome, and for what no brush touched.
const NOTHING: Color = Color([0x79, 0x77, 0x72]);

/// How much of its colour a biome keeps while another one is selected.
const DIMMED: f64 = 0.22;
const DIM: [u8; 3] = [0x26, 0x28, 0x2c];

/// The colour of a kind of paint.
pub fn paint_color(paint: Paint) -> Color {
    match paint {
        Paint::Nothing => NOTHING,
        Paint::Warmer => Color([0xd9, 0x5f, 0x30]),
        Paint::Colder => Color([0x3f, 0x7f, 0xd4]),
        Paint::Wetter => Color([0x2f, 0xa8, 0x9a]),
        Paint::Drier => Color([0xe3, 0xc0, 0x5a]),
        Paint::Biome => Color([0xb0, 0x6b, 0xd0]),
    }
}

fn mixed(from: [u8; 3], to: [u8; 3], by: f64) -> [u8; 3] {
    std::array::from_fn(|i| {
        let [from, to] = [from[i], to[i]].map(f64::from);
        (from + (to - from) * by).round() as u8
    })
}

fn along(ramp: Ramp, at: f64) -> Color {
    let after = ramp.iter().position(|(stop, _)| *stop >= at);
    let after = after.unwrap_or(ramp.len() - 1).max(1);
    let ((a, from), (b, to)) = (ramp[after - 1], ramp[after]);
    Color(mixed(from, to, ((at - a) / (b - a)).clamp(0.0, 1.0)))
}

fn steps(ramp: Ramp) -> [Color; SLOTS] {
    std::array::from_fn(|step| along(ramp, step as f64 / (SLOTS - 1) as f64))
}

/// The colour of each slot in `view`. In the view of biomes all but the
/// `chosen` one are dimmed, if there is one.
///
/// Of a natural planet it is what lies on level ground.
pub fn colors(recipe: &Recipe, view: View, chosen: Option<u8>) -> [Color; SLOTS] {
    let of_biomes = |color: &dyn Fn(&Biome) -> Color| {
        let mut out = [NOTHING; SLOTS];
        for (_, biome) in edits::known(recipe) {
            if let Some(slot) = out.get_mut(usize::from(biome.slot)) {
                *slot = color(biome);
            }
        }
        out
    };
    match view {
        View::Natural => of_biomes(&|biome| {
            let level = |low: f64| low <= 0.0;
            let on_level = biome
                .layers
                .iter()
                .rfind(|layer| layer.slope_deg.is_none_or(|[low, _]| level(low)));
            on_level.map_or(biome.map_color, |layer| layer.color)
        }),
        View::Biomes => of_biomes(&|biome| {
            if chosen.is_none_or(|slot| slot == biome.slot) {
                biome.map_color
            } else {
                Color(mixed(DIM, biome.map_color.0, DIMMED))
            }
        }),
        View::Temperature => steps(TEMPERATURE),
        View::Moisture => steps(MOISTURE),
        View::Height => steps(HEIGHT),
        View::Painted => {
            let mut out = [NOTHING; SLOTS];
            for paint in Paint::ALL {
                out[paint as usize] = paint_color(paint);
            }
            out
        }
    }
}

/// The recipe the globe is drawn with in `view`: the planet's own, or one that
/// has nothing but a colour for each slot. It is for the renderer alone. The
/// ground always comes from the planet's own.
pub fn display(recipe: &Arc<Recipe>, view: View, chosen: Option<u8>) -> Arc<Recipe> {
    if view == View::Natural {
        return recipe.clone();
    }
    let biome = |(slot, map_color): (u8, Color)| {
        let biome = Biome {
            slot,
            map_color,
            ..Biome::default()
        };
        (slot.to_string(), biome)
    };
    Arc::new(Recipe {
        biomes: (0..).zip(colors(recipe, view, chosen)).map(biome).collect(),
        ..Recipe::default()
    })
}

/// What a view's colours mean.
#[derive(Clone, Debug, PartialEq)]
pub enum Legend {
    /// The list of biomes says it.
    Biomes,
    /// Colours from the value at one end to the one at the other, and the place
    /// of zero between them, 0 to 1.
    Scale {
        colors: [Color; SLOTS],
        ends: [f64; 2],
        zero: f64,
    },
    Paint,
}

pub fn legend(recipe: &Recipe, view: View, ground: &Ground) -> Legend {
    match (view, view.shows().scale(ground)) {
        (_, Some(ends)) => Legend::Scale {
            colors: colors(recipe, view, None),
            ends,
            zero: match view {
                View::Moisture => 0.0,
                _ => 0.5,
            },
        },
        (View::Painted, None) => Legend::Paint,
        _ => Legend::Biomes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temperate() -> Arc<Recipe> {
        let text = include_str!("../../world/starts/temperate.planet");
        Arc::new(cosmos_planet::from_text(text).unwrap().recipe)
    }

    #[test]
    fn every_view_comes_round() {
        let mut view = View::default();
        for _ in View::ALL {
            view = view.next();
        }
        assert_eq!(view, View::default());
    }

    #[test]
    fn a_view_has_a_colour_for_every_slot() {
        let recipe = temperate();
        assert!(Arc::ptr_eq(&display(&recipe, View::Natural, None), &recipe));
        for view in View::ALL.into_iter().skip(1) {
            let shown = display(&recipe, view, None);
            assert_eq!(shown.biomes.len(), SLOTS);
            let wanted = colors(&recipe, view, None);
            for biome in shown.biomes.values() {
                assert_eq!(biome.map_color, wanted[usize::from(biome.slot)]);
                assert!(biome.layers.is_empty());
            }
        }
    }

    #[test]
    fn a_colour_comes_back_from_light() {
        for part in 0..=255 {
            let color = Color([part, 255 - part, 128]);
            assert_eq!(Color::from_linear(color.linear()), color);
        }
    }

    #[test]
    fn only_the_chosen_biome_keeps_its_colour() {
        let recipe = temperate();
        let [all, one] = [None, Some(3)].map(|chosen| colors(&recipe, View::Biomes, chosen));
        assert_eq!(all[3], one[3]);
        assert_ne!(all[4], one[4]);
    }

    #[test]
    fn land_and_sea_do_not_share_a_colour() {
        let steps = steps(HEIGHT);
        let blue = |Color([r, _, b]): Color| b > r;
        assert!(blue(steps[15]) && !blue(steps[16]));
    }

    #[test]
    fn level_ground_is_not_shown_as_rock() {
        let grass = &temperate().biomes["grass"];
        let natural = colors(&temperate(), View::Natural, None);
        assert_eq!(natural[usize::from(grass.slot)], grass.layers[0].color);
    }
}
