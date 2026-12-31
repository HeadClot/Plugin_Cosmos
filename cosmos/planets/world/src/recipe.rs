//! What a designer decided about a planet: the `.planet` file.

use std::collections::BTreeMap;

use cosmos_weather::Wishes;
use glam::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The version of the file's fields that this code writes.
pub const FORMAT: u32 = 1;
/// The newest version of the ground: see [`Recipe::generator`].
pub const GENERATOR: u32 = 1;
/// Biomes a planet has at most. The foliage plugin's ground mask has 32 bits.
pub const SLOTS: usize = 32;
/// Ground layers a biome has at most.
pub const LAYERS: usize = 4;
/// One unit of a stroke's points: a direction is stored as whole numbers.
pub const STROKE_UNIT: f64 = (1u32 << 30) as f64;

/// The volcanoes of a planet whose file says nothing of them.
const VOLCANOES: f64 = 0.05;

// What a file does not have to say stays out of it, so that older files are saved
// as they were.

fn is_usual_volcanoes(share: &f64) -> bool {
    *share == VOLCANOES
}

fn is_none(share: &f64) -> bool {
    *share == 0.0
}

/// A planet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub format: u32,
    /// The version of the rules that turn these values into ground. A released
    /// version never changes, so a finished planet keeps its ground.
    pub generator: u32,
    pub id: String,
    pub name: String,
    pub seed: u64,
    /// The radius the planet was made at. Shown at another one it keeps its
    /// continents, and its mountains stay as high as they are.
    pub design_radius_m: f64,
    pub land: Land,
    pub climate: Climate,
    /// How far biomes mix into each other.
    pub blend: f64,
    /// By id, which never changes, so that two people's changes merge.
    pub biomes: BTreeMap<String, Biome>,
    /// What was painted, in the order it applies.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<Stroke>,
    /// The sky's name for the air.
    pub air: String,
    pub gravity_m_s2: f64,
    /// How much of the ground volcanoes shape, from 0 to 1. Without it, as on Earth.
    #[serde(skip_serializing_if = "is_usual_volcanoes")]
    pub volcanoes: f64,
    /// How much of the planet is ice over something warmer, from 0 to 1.
    #[serde(skip_serializing_if = "is_none")]
    pub ice_over_water: f64,
    /// Weather that shall be different from what follows from the planet.
    #[serde(skip_serializing_if = "Wishes::is_empty")]
    pub weather: Wishes,
    /// Names of the planet's own values that randomising leaves alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    /// What a newer version wrote and this one does not know.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            format: FORMAT,
            generator: GENERATOR,
            id: String::new(),
            name: String::new(),
            seed: 0,
            design_radius_m: 1_000_000.0,
            land: Land::default(),
            climate: Climate::default(),
            blend: 0.6,
            biomes: BTreeMap::new(),
            strokes: Vec::new(),
            air: "None".to_owned(),
            gravity_m_s2: 9.81,
            volcanoes: VOLCANOES,
            ice_over_water: 0.0,
            weather: Wishes::default(),
            locked: Vec::new(),
            other: Map::new(),
        }
    }
}

impl Recipe {
    /// What a planet without a file looks like: a smooth ball of bare ground.
    pub fn bare() -> Self {
        let ground = Biome {
            name: "Bare ground".to_owned(),
            map_color: Color([0x79, 0x77, 0x72]),
            place: Some(Place::default()),
            layers: vec![Layer {
                name: "Ground".to_owned(),
                color: Color([0x79, 0x77, 0x72]),
                ..Layer::default()
            }],
            ..Biome::default()
        };
        Self {
            land: Land {
                relief_m: 0.0,
                ..Land::default()
            },
            biomes: BTreeMap::from([("bare".to_owned(), ground)]),
            ..Self::default()
        }
    }
}

/// The broad shape of the ground.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Land {
    pub style: LandStyle,
    pub sea_level_m: f64,
    /// From about the deepest sea floor to about the highest peak.
    pub relief_m: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Land {
    fn default() -> Self {
        Self {
            style: LandStyle::Continents,
            sea_level_m: 0.0,
            relief_m: 7000.0,
            other: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandStyle {
    /// One large continent.
    Continent,
    Continents,
    Islands,
    /// Nearly all of it above the sea.
    Dry,
    /// One a newer version wrote. Treated as `continents`.
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Climate {
    pub equator_c: f64,
    pub pole_c: f64,
    /// How much colder it gets with each kilometre above the sea.
    pub lapse_c_per_km: f64,
    /// Moisture from 0 to 100 by the sine of the latitude, 0 at the equator
    /// and 1 at the poles, with straight lines between.
    pub moisture: Vec<[f64; 2]>,
    /// How much wetter coasts are, 0 to 1.
    pub sea_influence: f64,
    /// How far the bands wander, 0 to 1.
    pub roughness: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Climate {
    fn default() -> Self {
        Self {
            equator_c: 30.0,
            pole_c: -28.0,
            lapse_c_per_km: 6.5,
            moisture: vec![[0.0, 80.0], [0.45, 25.0], [0.8, 60.0], [1.0, 30.0]],
            sea_influence: 0.4,
            roughness: 0.35,
            other: Map::new(),
        }
    }
}

/// What grows somewhere, and the shape it gives the ground.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Biome {
    /// What the game and foliage know it by, 0 to 31. It never changes while
    /// the biome exists.
    pub slot: u8,
    pub name: String,
    pub map_color: Color,
    /// Its dot on the climate chart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Rules that lay it over what the chart gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special: Option<Special>,
    pub ground: Shape,
    pub layers: Vec<Layer>,
    /// Names of values that randomising leaves alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A dot on the climate chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub temperature_c: f64,
    /// 0 to 100.
    pub moisture: f64,
    /// How much farther than its neighbours it spreads, in chart steps.
    pub reach: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            temperature_c: 15.0,
            moisture: 50.0,
            reach: 0.0,
            other: Map::new(),
        }
    }
}

/// Conditions that must all hold. With none, the biome is only where it is
/// painted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Special {
    /// The lowest lies on top.
    pub order: i32,
    /// Metres above the sea, from and to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altitude_m: Option<[f64; 2]>,
    /// The width of the altitude's soft edges.
    pub soft_m: f64,
    /// Degrees from the equator, from and to, on both halves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude_deg: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patches: Option<Patches>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Special {
    fn default() -> Self {
        Self {
            order: 0,
            altitude_m: None,
            soft_m: 3.0,
            latitude_deg: None,
            patches: None,
            other: Map::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patches {
    pub size_m: f64,
    /// About how much of the ground they cover, 0 to 1.
    pub amount: f64,
}

/// What a biome does to the ground.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub shape: ShapeKind,
    pub height_m: f64,
    pub size_m: f64,
    /// How much of the planet's mountains it keeps, 0 to 1.
    pub mountains: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            shape: ShapeKind::Flat,
            height_m: 0.0,
            size_m: 1000.0,
            mountains: 1.0,
            other: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Flat,
    Rolling,
    Dunes,
    Mesas,
    Craters,
    Cracked,
    /// One a newer version wrote. Treated as `flat`.
    #[serde(untagged)]
    Other(String),
}

/// What a spot in a biome looks like.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    // Ends in `_asset`, by which packaging knows the game needs the file.
    pub material_asset: String,
    /// Where it lies, by the ground's slope. Without it: everywhere. A later
    /// layer covers an earlier one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slope_deg: Option<[f64; 2]>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// One brush stroke.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: String,
    pub kind: StrokeKind,
    /// Degrees, or points of moisture. Not used for a biome.
    #[serde(default)]
    pub amount: f64,
    /// The id of the biome it paints.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub biome: String,
    /// At the radius the planet was made at.
    pub radius_m: f64,
    /// How much of the radius is soft edge, 0 to 1.
    #[serde(default)]
    pub soft: f64,
    /// Directions from the planet's middle, times [`STROKE_UNIT`].
    pub path: Vec<[i32; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Stroke {
    /// A direction as a stroke stores it.
    pub fn point(up: DVec3) -> [i32; 3] {
        (up * STROKE_UNIT)
            .to_array()
            .map(|v| (v + 0.5).floor().clamp(-STROKE_UNIT, STROKE_UNIT) as i32)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeKind {
    Biome,
    Temperature,
    Moisture,
    /// One a newer version wrote. It does nothing.
    #[serde(untagged)]
    Other(String),
}

/// A colour as files and colour pickers write it, `#rrggbb`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub [u8; 3]);

impl Color {
    /// As light, which is what the renderer reckons in. Only for looks: it
    /// uses the platform's powers.
    pub fn linear(self) -> [f32; 3] {
        self.0.map(|part| {
            let part = f32::from(part) / 255.0;
            if part <= 0.040_45 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    /// The other way of [`Self::linear`], as near as a byte comes. Light past
    /// what a colour can hold is cut off.
    pub fn from_linear(light: [f32; 3]) -> Self {
        Self(light.map(|light| {
            let light = light.clamp(0.0, 1.0);
            let part = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
            (part * 255.0).round() as u8
        }))
    }
}

impl From<Color> for String {
    fn from(Color([r, g, b]): Color) -> Self {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digits = text.strip_prefix('#').filter(|digits| {
            digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        });
        digits
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .map(|rgb| Self([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]))
            .ok_or_else(|| format!("\"{text}\" is not a colour like #7f9c4a"))
    }
}
