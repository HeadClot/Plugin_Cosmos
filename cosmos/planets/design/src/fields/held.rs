//! What a value of the file is as a [`Value`].

use cosmos_planet::{Color, LandStyle, ShapeKind};

use super::Value;

/// A value of the file that one row of the table shows.
pub(super) trait Held {
    fn value(&self) -> Value;
    /// Does nothing with a value of another type, which `write` lets nobody set.
    fn set(&mut self, value: &Value);
}

impl Held for f64 {
    fn value(&self) -> Value {
        Value::Number(*self)
    }

    fn set(&mut self, value: &Value) {
        if let Value::Number(value) = value {
            *self = *value;
        }
    }
}

impl Held for u64 {
    fn value(&self) -> Value {
        Value::Whole(*self)
    }

    fn set(&mut self, value: &Value) {
        if let Value::Whole(value) = value {
            *self = *value;
        }
    }
}

impl Held for String {
    fn value(&self) -> Value {
        Value::Text(self.clone())
    }

    fn set(&mut self, value: &Value) {
        if let Value::Text(value) = value {
            self.clone_from(value);
        }
    }
}

impl Held for Color {
    fn value(&self) -> Value {
        Value::Color(*self)
    }

    fn set(&mut self, value: &Value) {
        if let Value::Color(value) = value {
            *self = *value;
        }
    }
}

/// The looks of the land, by the name the file has for them.
pub(super) const STYLES: [&str; 4] = ["continent", "continents", "islands", "dry"];

impl Held for LandStyle {
    fn value(&self) -> Value {
        let name = match self {
            Self::Continent => "continent",
            Self::Continents => "continents",
            Self::Islands => "islands",
            Self::Dry => "dry",
            Self::Other(name) => name,
        };
        Value::Text(name.to_owned())
    }

    fn set(&mut self, value: &Value) {
        if let Value::Text(name) = value {
            *self = match name.as_str() {
                "continent" => Self::Continent,
                "continents" => Self::Continents,
                "islands" => Self::Islands,
                "dry" => Self::Dry,
                _ => Self::Other(name.clone()),
            };
        }
    }
}

/// The shapes of the ground, by the name the file has for them.
pub(super) const SHAPES: [&str; 6] = ["flat", "rolling", "dunes", "mesas", "craters", "cracked"];

impl Held for ShapeKind {
    fn value(&self) -> Value {
        let name = match self {
            Self::Flat => "flat",
            Self::Rolling => "rolling",
            Self::Dunes => "dunes",
            Self::Mesas => "mesas",
            Self::Craters => "craters",
            Self::Cracked => "cracked",
            Self::Other(name) => name,
        };
        Value::Text(name.to_owned())
    }

    fn set(&mut self, value: &Value) {
        if let Value::Text(name) = value {
            *self = match name.as_str() {
                "flat" => Self::Flat,
                "rolling" => Self::Rolling,
                "dunes" => Self::Dunes,
                "mesas" => Self::Mesas,
                "craters" => Self::Craters,
                "cracked" => Self::Cracked,
                _ => Self::Other(name.clone()),
            };
        }
    }
}
