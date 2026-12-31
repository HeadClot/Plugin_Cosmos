//! The rows, in the order the inspector shows them.

use cosmos_planet::{Patches, Recipe};

use super::curve::{self, Belt};
use super::held::{Held, SHAPES, STYLES};
use super::{
    Control, Field, Group, Number, Of, Read, Stop, Value, Whose, Write, biome, biome_mut, layer,
    layer_mut,
};
use crate::edits;

/// The kinds of air that Sky knows. It has one more, `Custom`, whose values are
/// not in this file.
const AIRS: [&str; 4] = ["None", "Thin", "Earthlike", "Dense"];
/// Where a biome grows: by its dot on the chart, or by rules.
const KINDS: [&str; 2] = ["chart", "rules"];

const fn number(unit: &'static str, [least, most]: [f64; 2], step: f64, decimals: usize) -> Number {
    Number {
        unit,
        times: 1.0,
        least,
        most,
        step,
        grows: false,
        decimals,
        stop: Stop::Nothing,
    }
}

const fn metres(range: [f64; 2], step: f64) -> Number {
    Number {
        grows: true,
        ..number("m", range, step, 1)
    }
}

/// The file has a part from 0 to 1.
const PERCENT: Number = Number {
    times: 100.0,
    ..number("%", [0.0, 100.0], 0.5, 1)
};
const MOISTURE: Number = number("%", [0.0, 100.0], 0.25, 1);
const WARMTH: Number = number("°C", [-270.0, 1000.0], 0.25, 1);
const ALTITUDE: Number = metres([-100_000.0, 100_000.0], 1.0);
const DEGREES: Number = number("°", [0.0, 90.0], 0.25, 1);

const fn stop(number: Number, stop: Stop) -> Control {
    Control::Number(Number { stop, ..number })
}

const fn row(
    of: Of,
    group: Group,
    key: &'static str,
    control: Control,
    (read, write): (Read, Write),
) -> Field {
    Field {
        key,
        of,
        group,
        control,
        advanced: false,
        read,
        write,
    }
}

const fn advanced(field: Field) -> Field {
    Field {
        advanced: true,
        ..field
    }
}

/// Reads and writes a value of the planet.
macro_rules! planet {
    ($($at:ident).+) => {
        (
            |recipe, _| Some(recipe.$($at).+.value()),
            |recipe, _, value| recipe.$($at).+.set(value),
        )
    };
}

/// Reads and writes a value every biome has.
macro_rules! biome {
    ($($at:ident).+) => {
        (
            |recipe, whose| Some(biome(recipe, whose)?.$($at).+.value()),
            |recipe, whose, value| {
                if let Some(biome) = biome_mut(recipe, whose) {
                    biome.$($at).+.set(value);
                }
            },
        )
    };
}

/// Reads and writes a value of a ground layer.
macro_rules! layer {
    ($at:ident) => {
        (
            |recipe, whose| Some(layer(recipe, whose)?.$at.value()),
            |recipe, whose, value| {
                if let Some(layer) = layer_mut(recipe, whose) {
                    layer.$at.set(value);
                }
            },
        )
    };
}

/// Reads and writes a value only biomes on the chart have.
macro_rules! place {
    ($at:ident) => {
        (
            |recipe, whose| Some(biome(recipe, whose)?.place.as_ref()?.$at.value()),
            |recipe, whose, value| {
                if let Some(place) = biome_mut(recipe, whose).and_then(|it| it.place.as_mut()) {
                    place.$at.set(value);
                }
            },
        )
    };
}

/// Reads and writes a part of a condition, which is only there while the
/// condition is on.
macro_rules! rule {
    ($condition:ident $($at:tt)+) => {
        (
            |recipe, whose| {
                let special = biome(recipe, whose)?.special.as_ref()?;
                Some(special.$condition.as_ref()? $($at)+.value())
            },
            |recipe, whose, value| {
                let special = biome_mut(recipe, whose).and_then(|it| it.special.as_mut());
                if let Some(condition) = special.and_then(|it| it.$condition.as_mut()) {
                    condition $($at)+.set(value);
                }
            },
        )
    };
}

/// Turns a condition of a special biome on and off. `$first` is what it says at
/// first.
macro_rules! switch {
    ($condition:ident, $first:expr) => {
        (
            |recipe, whose| {
                let special = biome(recipe, whose)?.special.as_ref()?;
                Some(Value::Flag(special.$condition.is_some()))
            },
            |recipe, whose, value| {
                let first: fn(&Recipe) -> _ = $first;
                let first = first(recipe);
                if let Some(special) = biome_mut(recipe, whose).and_then(|it| it.special.as_mut()) {
                    special.$condition = (*value == Value::Flag(true)).then_some(first);
                }
            },
        )
    };
}

/// Reads and writes a named point of the moisture curve.
macro_rules! belt {
    ($belt:ident) => {
        (
            |recipe, _| Some(curve::read(&recipe.climate.moisture, Belt::$belt)?.value()),
            |recipe, _, value| {
                if let Value::Number(moisture) = value {
                    curve::write(&mut recipe.climate.moisture, Belt::$belt, *moisture);
                }
            },
        )
    };
}

/// Reads and writes one end of the slopes a layer lies on.
macro_rules! slope {
    ($end:literal) => {
        (
            |recipe, whose| Some(layer(recipe, whose)?.slope_deg?[$end].value()),
            |recipe, whose, value| {
                if let Some(slope) = layer_mut(recipe, whose).and_then(|it| it.slope_deg.as_mut()) {
                    slope[$end].set(value);
                }
            },
        )
    };
}

/// Reads and writes a size of the ground's shape. Flat ground has none.
macro_rules! shape {
    ($at:ident) => {
        (
            |recipe, whose| {
                let ground = &biome(recipe, whose)?.ground;
                let has = ground.shape != cosmos_planet::ShapeKind::Flat;
                has.then(|| ground.$at.value())
            },
            |recipe, whose, value| {
                if let Some(biome) = biome_mut(recipe, whose) {
                    biome.ground.$at.set(value);
                }
            },
        )
    };
}

fn read_kind(recipe: &Recipe, whose: Whose) -> Option<Value> {
    let biome = biome(recipe, whose)?;
    let kind = match (&biome.special, &biome.place) {
        (Some(_), _) => KINDS[1],
        (None, Some(_)) => KINDS[0],
        // A file can say neither. Then it only grows where it is painted.
        (None, None) => "painted",
    };
    Some(Value::Text(kind.to_owned()))
}

fn write_kind(recipe: &mut Recipe, whose: Whose, value: &Value) {
    if let (Some(slot), Value::Text(kind)) = (whose.slot(), value) {
        if kind == KINDS[1] {
            edits::make_special(recipe, slot);
        } else {
            edits::make_chart(recipe, slot);
        }
    }
}

/// The place among the special biomes, the topmost being 1.
fn read_position(recipe: &Recipe, whose: Whose) -> Option<Value> {
    let slot = whose.slot()?;
    let above = edits::specials(recipe)
        .iter()
        .position(|other| *other == slot)?;
    Some(Value::Number(above as f64 + 1.0))
}

fn write_position(recipe: &mut Recipe, whose: Whose, value: &Value) {
    if let (Some(slot), Value::Number(position)) = (whose.slot(), value) {
        edits::reorder(recipe, slot, (position - 1.0).max(0.0) as usize);
    }
}

use Control::{Asset, Choice, Flag, Text, Whole};
use Group::{Air, Climate, Land, Layer, Name, Origin, Rules, Shape};

/// Every value a designer can see and change.
pub static FIELDS: &[Field] = &[
    row(Of::Planet, Name, "planet_name", Text(true), planet!(name)),
    row(
        Of::Planet,
        Land,
        "land_style",
        Choice(&STYLES),
        planet!(land.style),
    ),
    row(
        Of::Planet,
        Land,
        "sea_level",
        Control::Number(metres([-50_000.0, 50_000.0], 5.0)),
        planet!(land.sea_level_m),
    ),
    row(
        Of::Planet,
        Land,
        "relief",
        Control::Number(metres([0.0, 50_000.0], 5.0)),
        planet!(land.relief_m),
    ),
    row(
        Of::Planet,
        Climate,
        "equator",
        Control::Number(WARMTH),
        planet!(climate.equator_c),
    ),
    row(
        Of::Planet,
        Climate,
        "pole",
        Control::Number(WARMTH),
        planet!(climate.pole_c),
    ),
    row(
        Of::Planet,
        Climate,
        "wet_equator",
        Control::Number(MOISTURE),
        belt!(Equator),
    ),
    row(
        Of::Planet,
        Climate,
        "wet_dry_belt",
        Control::Number(MOISTURE),
        belt!(Dry),
    ),
    row(
        Of::Planet,
        Climate,
        "wet_between",
        Control::Number(MOISTURE),
        belt!(Between),
    ),
    row(
        Of::Planet,
        Climate,
        "wet_temperate",
        Control::Number(MOISTURE),
        belt!(Temperate),
    ),
    row(
        Of::Planet,
        Climate,
        "wet_pole",
        Control::Number(MOISTURE),
        belt!(Pole),
    ),
    row(Of::Planet, Air, "air", Choice(&AIRS), planet!(air)),
    row(
        Of::Planet,
        Air,
        "gravity",
        Control::Number(number("m/s²", [0.0, 200.0], 0.02, 2)),
        planet!(gravity_m_s2),
    ),
    row(Of::Planet, Origin, "seed", Whole, planet!(seed)),
    advanced(row(
        Of::Planet,
        Climate,
        "colder_with_height",
        Control::Number(number("°C/km", [-50.0, 50.0], 0.05, 2)),
        planet!(climate.lapse_c_per_km),
    )),
    advanced(row(
        Of::Planet,
        Climate,
        "sea_influence",
        Control::Number(PERCENT),
        planet!(climate.sea_influence),
    )),
    advanced(row(
        Of::Planet,
        Climate,
        "roughness",
        Control::Number(PERCENT),
        planet!(climate.roughness),
    )),
    advanced(row(
        Of::Planet,
        Climate,
        "blend",
        Control::Number(number("", [0.1, 10.0], 0.01, 2)),
        planet!(blend),
    )),
    advanced(row(
        Of::Planet,
        Land,
        "volcanoes",
        Control::Number(PERCENT),
        planet!(volcanoes),
    )),
    advanced(row(
        Of::Planet,
        Land,
        "ice_over_water",
        Control::Number(PERCENT),
        planet!(ice_over_water),
    )),
    advanced(row(
        Of::Planet,
        Origin,
        "design_radius",
        Control::Number(Number {
            times: 0.001,
            grows: true,
            ..number("km", [1.0, 1_000_000.0], 0.5, 3)
        }),
        planet!(design_radius_m),
    )),
    row(Of::Biome, Name, "biome_name", Text(false), biome!(name)),
    row(
        Of::Biome,
        Name,
        "map_color",
        Control::Color,
        biome!(map_color),
    ),
    row(
        Of::Biome,
        Name,
        "biome_kind",
        Choice(&KINDS),
        (read_kind, write_kind),
    ),
    row(
        Of::Biome,
        Climate,
        "temperature",
        Control::Number(WARMTH),
        place!(temperature_c),
    ),
    row(
        Of::Biome,
        Climate,
        "moisture",
        Control::Number(MOISTURE),
        place!(moisture),
    ),
    row(
        Of::Biome,
        Climate,
        "reach",
        Control::Number(number("", [0.0, 10.0], 0.01, 2)),
        place!(reach),
    ),
    row(
        Of::Biome,
        Rules,
        "position",
        stop(
            number("", [1.0, cosmos_planet::SLOTS as f64], 0.05, 0),
            Stop::Specials,
        ),
        (read_position, write_position),
    ),
    row(
        Of::Biome,
        Rules,
        "altitude",
        Flag,
        switch!(altitude_m, |_| [0.0, 1000.0]),
    ),
    row(
        Of::Biome,
        Rules,
        "altitude_from",
        stop(ALTITUDE, Stop::Below("altitude_to")),
        rule!(altitude_m[0]),
    ),
    row(
        Of::Biome,
        Rules,
        "altitude_to",
        stop(ALTITUDE, Stop::Above("altitude_from")),
        rule!(altitude_m[1]),
    ),
    row(
        Of::Biome,
        Rules,
        "altitude_soft",
        Control::Number(metres([0.0, 10_000.0], 0.5)),
        (
            |recipe, whose| {
                let special = biome(recipe, whose)?.special.as_ref()?;
                special.altitude_m.map(|_| special.soft_m.value())
            },
            |recipe, whose, value| {
                if let Some(special) = biome_mut(recipe, whose).and_then(|it| it.special.as_mut()) {
                    special.soft_m.set(value);
                }
            },
        ),
    ),
    row(
        Of::Biome,
        Rules,
        "latitude",
        Flag,
        switch!(latitude_deg, |_| [60.0, 90.0]),
    ),
    row(
        Of::Biome,
        Rules,
        "latitude_from",
        stop(DEGREES, Stop::Below("latitude_to")),
        rule!(latitude_deg[0]),
    ),
    row(
        Of::Biome,
        Rules,
        "latitude_to",
        stop(DEGREES, Stop::Above("latitude_from")),
        rule!(latitude_deg[1]),
    ),
    row(
        Of::Biome,
        Rules,
        "patches",
        Flag,
        switch!(patches, |recipe| Patches {
            size_m: edits::patch_size(recipe),
            amount: edits::PATCH_AMOUNT,
        }),
    ),
    row(
        Of::Biome,
        Rules,
        "patches_size",
        Control::Number(Number {
            times: 0.001,
            grows: true,
            ..number("km", [0.01, 100_000.0], 0.1, 2)
        }),
        rule!(patches.size_m),
    ),
    row(
        Of::Biome,
        Rules,
        "patches_amount",
        Control::Number(PERCENT),
        rule!(patches.amount),
    ),
    row(
        Of::Biome,
        Shape,
        "shape",
        Choice(&SHAPES),
        biome!(ground.shape),
    ),
    row(
        Of::Biome,
        Shape,
        "shape_height",
        Control::Number(metres([0.0, 20_000.0], 0.25)),
        shape!(height_m),
    ),
    row(
        Of::Biome,
        Shape,
        "shape_size",
        Control::Number(metres([1.0, 1_000_000.0], 1.0)),
        shape!(size_m),
    ),
    row(
        Of::Biome,
        Shape,
        "mountains",
        Control::Number(PERCENT),
        biome!(ground.mountains),
    ),
    row(Of::Layer, Layer, "layer_name", Text(true), layer!(name)),
    row(
        Of::Layer,
        Layer,
        "layer_color",
        Control::Color,
        layer!(color),
    ),
    row(
        Of::Layer,
        Layer,
        "slope",
        Flag,
        (
            |recipe, whose| Some(Value::Flag(layer(recipe, whose)?.slope_deg.is_some())),
            |recipe, whose, value| {
                if let Some(layer) = layer_mut(recipe, whose) {
                    layer.slope_deg = (*value == Value::Flag(true)).then_some(edits::STEEP_DEG);
                }
            },
        ),
    ),
    row(
        Of::Layer,
        Layer,
        "slope_from",
        stop(DEGREES, Stop::Below("slope_to")),
        slope!(0),
    ),
    row(
        Of::Layer,
        Layer,
        "slope_to",
        stop(DEGREES, Stop::Above("slope_from")),
        slope!(1),
    ),
    row(Of::Layer, Layer, "material", Asset, layer!(material_asset)),
];
