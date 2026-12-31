//! Every value of the inspector, as one table: whose it is, how it is changed,
//! and how it is read and written. A new value is one new row in `table`, with
//! its name and its tooltip in the editor's `locales/en.yml`.
//!
//! - `table`: the rows.
//! - `held`: what a value of the file is as a [`Value`].
//! - `curve`: the points of the moisture curve that have a name.
//! - `write`: typing, dragging and setting a value.

mod curve;
mod held;
mod table;
#[cfg(test)]
mod tests;
mod write;

use cosmos_planet::{Biome, Color, Layer, Recipe};

use crate::edits;

pub use curve::hidden_points;
pub use table::FIELDS;
pub use write::{Problem, Wrote, pull, read_text, write};

/// The part of the inspector a value is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// The name and what belongs to it, at the top.
    Name,
    Land,
    Climate,
    Air,
    /// The seed and the size.
    Origin,
    /// Where a special biome grows.
    Rules,
    Shape,
    Layer,
}

/// What a value belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Whose {
    Planet,
    /// By its slot.
    Biome(u8),
    /// A biome's slot, and which of its ground layers.
    Layer(u8, u8),
}

impl Whose {
    /// The biome it is part of.
    pub fn slot(self) -> Option<u8> {
        match self {
            Self::Planet => None,
            Self::Biome(slot) | Self::Layer(slot, _) => Some(slot),
        }
    }
}

/// Like [`Whose`], without saying which one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Planet,
    Biome,
    Layer,
}

impl Of {
    fn holds(self, whose: Whose) -> bool {
        matches!(
            (self, whose),
            (Self::Planet, Whose::Planet)
                | (Self::Biome, Whose::Biome(_))
                | (Self::Layer, Whose::Layer(..))
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// In the unit that is shown.
    Number(f64),
    /// A number without a unit that has to be exact, such as a seed.
    Whole(u64),
    /// Text, a path, or one of the choices.
    Text(String),
    Color(Color),
    Flag(bool),
}

/// How a number is shown, and what it may be. All in the unit that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub unit: &'static str,
    /// One of the file's unit is this many of the unit that is shown.
    pub times: f64,
    pub least: f64,
    pub most: f64,
    /// How far one pixel of a drag goes.
    pub step: f64,
    /// Large values are dragged faster, so that a hill and a continent both feel
    /// right.
    pub grows: bool,
    pub decimals: usize,
    /// What else it may not pass.
    pub stop: Stop,
}

/// Something in the planet that a number may not pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Nothing,
    /// It may not be more than the value with this key.
    Below(&'static str),
    /// It may not be less than the value with this key.
    Above(&'static str),
    /// It may not be more than there are special biomes.
    Specials,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Number(Number),
    Whole,
    /// One of these. A file can have one that is not among them, which is kept
    /// until another is chosen.
    Choice(&'static [&'static str]),
    Color,
    /// The flag says whether it may be empty.
    Text(bool),
    Flag,
    /// The path of a file in the project.
    Asset,
}

type Read = fn(&Recipe, Whose) -> Option<Value>;
type Write = fn(&mut Recipe, Whose, &Value);

/// One row of the table.
pub struct Field {
    /// Names it in the texts and for the editor. It never changes, and no two
    /// rows have the same.
    pub key: &'static str,
    pub of: Of,
    pub group: Group,
    pub control: Control,
    /// Seldom needed, so it is folded away at first.
    pub advanced: bool,
    read: Read,
    write: Write,
}

impl Field {
    pub fn by_key(key: &str) -> Option<&'static Self> {
        FIELDS.iter().find(|field| field.key == key)
    }

    /// The value, or `None` when there is no such value: a biome on the chart has
    /// no altitude, for example.
    pub fn read(&self, recipe: &Recipe, whose: Whose) -> Option<Value> {
        if !self.of.holds(whose) {
            return None;
        }
        let value = (self.read)(recipe, whose)?;
        Some(match (self.control, value) {
            (Control::Number(number), Value::Number(stored)) => {
                Value::Number(stored * number.times)
            }
            (_, value) => value,
        })
    }

    /// The least and the most a number may be now.
    pub fn limits(&self, recipe: &Recipe, whose: Whose) -> Option<[f64; 2]> {
        let Control::Number(number) = self.control else {
            return None;
        };
        let other = |key: &str| match Self::by_key(key)?.read(recipe, whose)? {
            Value::Number(other) if other.is_finite() => Some(other),
            _ => None,
        };
        let [mut least, mut most] = [number.least, number.most];
        match number.stop {
            Stop::Nothing => {}
            Stop::Below(key) => most = other(key).unwrap_or(most).clamp(least, most),
            Stop::Above(key) => least = other(key).unwrap_or(least).clamp(least, most),
            Stop::Specials => most = (edits::specials(recipe).len() as f64).clamp(least, most),
        }
        Some([least, most])
    }

    /// How a value of this field is shown in its text field, without the unit.
    pub fn text(&self, value: &Value) -> String {
        match (self.control, value) {
            (Control::Number(number), Value::Number(value)) => plain(*value, number.decimals),
            (_, Value::Number(value)) => value.to_string(),
            (_, Value::Whole(value)) => value.to_string(),
            (_, Value::Text(text)) => text.clone(),
            (_, Value::Color(color)) => String::from(*color),
            (_, Value::Flag(on)) => on.to_string(),
        }
    }
}

/// A value of the planet, with the row it is in.
pub struct Row {
    pub field: &'static Field,
    pub value: Value,
}

/// The values there are of a planet, a biome or a layer, in the order of the
/// table.
pub fn rows(recipe: &Recipe, whose: Whose) -> impl Iterator<Item = Row> + '_ {
    FIELDS.iter().filter_map(move |field| {
        let value = field.read(recipe, whose)?;
        Some(Row { field, value })
    })
}

/// A number with no more digits than it needs.
fn plain(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

fn biome(recipe: &Recipe, whose: Whose) -> Option<&Biome> {
    Some(edits::biome(recipe, whose.slot()?)?.1)
}

fn biome_mut(recipe: &mut Recipe, whose: Whose) -> Option<&mut Biome> {
    edits::biome_mut(recipe, whose.slot()?)
}

fn layer(recipe: &Recipe, whose: Whose) -> Option<&Layer> {
    let Whose::Layer(_, which) = whose else {
        return None;
    };
    biome(recipe, whose)?.layers.get(usize::from(which))
}

fn layer_mut(recipe: &mut Recipe, whose: Whose) -> Option<&mut Layer> {
    let Whose::Layer(_, which) = whose else {
        return None;
    };
    biome_mut(recipe, whose)?.layers.get_mut(usize::from(which))
}
