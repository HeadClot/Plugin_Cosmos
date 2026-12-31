//! What a designer decided about a settlement: the `.settlement` file.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::shape::{self, Point};

/// The version of the file's fields that this code writes.
pub const FORMAT: u32 = 1;

/// Roads, districts and things count together, and no number is used twice.
pub type Id = u64;

/// A settlement. Points are metres from its middle: right, then forward.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settlement {
    pub format: u32,
    /// Levels remember it to find the file after it was renamed.
    pub id: String,
    pub name: String,
    /// What districts are filled from.
    pub seed: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roads: Vec<Road>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub districts: Vec<District>,
    /// What was placed by hand.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub things: Vec<Thing>,
    /// Generated buildings that somebody touched, written down whole.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    /// Generated buildings that were deleted: see [`Kept::from`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// What a newer version wrote.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settlement {
    fn default() -> Self {
        Self {
            format: FORMAT,
            id: String::new(),
            name: String::new(),
            seed: 0,
            roads: Vec::new(),
            districts: Vec::new(),
            things: Vec::new(),
            kept: Vec::new(),
            gone: Vec::new(),
            other: Map::new(),
        }
    }
}

impl Settlement {
    /// A number that nothing has yet. One that was deleted last can come again.
    pub fn free_id(&self) -> Id {
        let plots = self.kept.iter().map(|it| &it.from).chain(&self.gone);
        // Plots that lost their district must not become those of a new one.
        let lost = plots.filter_map(|plot| district_of(plot));
        self.ids().chain(lost).max().unwrap_or(0).saturating_add(1)
    }

    /// The numbers of everything, in the order of the file.
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        let roads = self.roads.iter().map(|it| it.id);
        let districts = self.districts.iter().map(|it| it.id);
        let things = self.things.iter().map(|it| it.id);
        roads.chain(districts).chain(things)
    }

    /// The longer side of the box round all of it, in metres.
    pub fn across_m(&self) -> f64 {
        let roads = self.roads.iter().flat_map(|it| &it.points);
        let districts = self.districts.iter().flat_map(|it| &it.outline);
        let things = self.things.iter().map(|it| &it.at);
        let kept = self.kept.iter().map(|it| &it.at);
        let all = roads.chain(districts).chain(things).chain(kept);
        shape::bounds(all.copied())
            .map_or(0.0, |[low, high]| (high[0] - low[0]).max(high[1] - low[1]))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Road {
    pub id: Id,
    /// In metres.
    pub width: f64,
    pub points: Vec<Point>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Road {
    fn default() -> Self {
        Self {
            id: 0,
            width: 8.0,
            points: Vec::new(),
            other: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct District {
    pub id: Id,
    #[serde(rename = "use")]
    pub used_for: Use,
    /// How many of its plots are built on, 0 to 1.
    pub density: f64,
    /// The lowest and the highest building, in storeys.
    pub storeys: [u32; 2],
    /// Its corners in order. The last one is joined to the first.
    pub outline: Vec<Point>,
    /// Where its plots are counted from. It goes along when the district is moved,
    /// so the buildings do too.
    #[serde(skip_serializing_if = "is_zero")]
    pub grid: Point,
    /// *Generate* leaves it alone.
    #[serde(skip_serializing_if = "is_false")]
    pub locked: bool,
    /// What it was filled from, if that is no longer the seed of the settlement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for District {
    fn default() -> Self {
        Self {
            id: 0,
            used_for: Use::Homes,
            density: 0.5,
            storeys: [1, 3],
            outline: Vec::new(),
            grid: [0.0; 2],
            locked: false,
            seed: None,
            other: Map::new(),
        }
    }
}

/// What a district is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Use {
    Homes,
    Industry,
    Trade,
    Port,
    Defence,
    Green,
    /// One that this version does not know. It is kept.
    Other(String),
}

impl Use {
    pub const ALL: [Self; 6] = [
        Self::Homes,
        Self::Industry,
        Self::Trade,
        Self::Port,
        Self::Defence,
        Self::Green,
    ];

    /// Its name in files, which never changes.
    pub fn key(&self) -> &str {
        match self {
            Self::Homes => "homes",
            Self::Industry => "industry",
            Self::Trade => "trade",
            Self::Port => "port",
            Self::Defence => "defence",
            Self::Green => "green",
            Self::Other(key) => key,
        }
    }
}

impl From<String> for Use {
    fn from(key: String) -> Self {
        let known = Self::ALL.into_iter().find(|it| it.key() == key);
        known.unwrap_or(Self::Other(key))
    }
}

impl From<Use> for String {
    fn from(used_for: Use) -> Self {
        used_for.key().to_owned()
    }
}

/// A building, a pad or a spot that somebody placed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thing {
    pub id: Id,
    /// One of [`crate::preset`], or one of the project's own.
    pub preset: String,
    pub at: Point,
    /// Degrees to the right.
    pub turn: f64,
    /// Its width, depth and height in metres, if they are not those of its preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A generated building that was moved, turned or locked. It no longer depends on
/// the seed, so nothing changes it later.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The plot it was made for: its district, then the plot's corner in metres
    /// from the district's [`District::grid`], such as "2:44:60".
    pub from: String,
    pub preset: String,
    /// Width, depth and height in metres.
    pub size: [f64; 3],
    pub at: Point,
    pub turn: f64,
    #[serde(skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The district of a plot such as "2:44:60".
pub fn district_of(plot: &str) -> Option<Id> {
    plot.split_once(':')?.0.parse().ok()
}

fn is_zero(it: &Point) -> bool {
    *it == [0.0; 2]
}

fn is_false(it: &bool) -> bool {
    !it
}

/// How large a settlement is, by its width or its buildings, whichever says more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    Outpost,
    Base,
    Settlement,
    City,
}

impl Size {
    pub const ALL: [Self; 4] = [Self::Outpost, Self::Base, Self::Settlement, Self::City];

    /// How wide it is at most, in metres.
    pub fn across_m(self) -> f64 {
        [300.0, 1_000.0, 3_000.0, 12_000.0][self as usize]
    }

    /// How many buildings it has at most.
    pub fn buildings(self) -> usize {
        [20, 80, 400, 5_000][self as usize]
    }

    /// `None` for what is more than a city.
    pub fn of(across_m: f64, buildings: usize) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|size| across_m <= size.across_m() && buildings <= size.buildings())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_follows_from_whichever_says_more() {
        assert_eq!(Size::of(0.0, 0), Some(Size::Outpost));
        assert_eq!(Size::of(300.0, 21), Some(Size::Base));
        assert_eq!(Size::of(2_999.0, 3), Some(Size::Settlement));
        assert_eq!(Size::of(100.0, 5_000), Some(Size::City));
        assert_eq!(Size::of(12_001.0, 3), None);
        assert_eq!(Size::of(100.0, 5_001), None);
    }

    #[test]
    fn a_new_number_is_free_among_all_kinds() {
        let mut plan = Settlement::default();
        assert_eq!(plan.free_id(), 1);
        plan.roads.push(Road {
            id: 7,
            ..Road::default()
        });
        plan.things.push(Thing {
            id: 3,
            ..Thing::default()
        });
        assert_eq!(plan.free_id(), 8);
        plan.gone.push("11:0:0".into());
        assert_eq!(plan.free_id(), 12);
    }
}
