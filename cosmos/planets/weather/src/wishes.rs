//! What a designer wants to be different, as it is kept in the planet's file.

use crate::Kind;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How far "stronger" and "more often" go.
pub const MOST: f64 = 4.0;

/// What is not written is as usual.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub forbidden: bool,
    /// 2: twice as often.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub often: Option<f64>,
    /// 2: twice as strong.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    /// What a newer version wrote and this one does not know.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

fn times(value: Option<f64>) -> f64 {
    let value = value.filter(|value| value.is_finite());
    value.unwrap_or(1.0).clamp(0.0, MOST)
}

impl Wish {
    /// Whether it shall not be at all. Never, or with no strength, is the same.
    pub fn is_never(&self) -> bool {
        self.forbidden || self.often() == 0.0 || self.strength() == 0.0
    }

    pub fn often(&self) -> f64 {
        times(self.often)
    }

    pub fn strength(&self) -> f64 {
        times(self.strength)
    }
}

/// What stands beside a key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Entry {
    Wish(Wish),
    /// Something of a newer version, kept as it is.
    Other(Value),
}

/// By the key of the type. What this version does not know is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Wishes(BTreeMap<String, Entry>);

impl Wishes {
    pub fn of(&self, kind: Kind) -> Wish {
        match self.0.get(kind.key()) {
            Some(Entry::Wish(wish)) => wish.clone(),
            Some(Entry::Other(_)) | None => Wish::default(),
        }
    }

    /// Writes a wish down, or takes the line away when it asks for nothing.
    pub fn set(&mut self, kind: Kind, wish: Wish) {
        if wish == Wish::default() {
            self.0.remove(kind.key());
        } else {
            self.0.insert(kind.key().to_owned(), Entry::Wish(wish));
        }
    }

    /// Whether every number can be written into a file.
    pub fn are_finite(&self) -> bool {
        let numbers = self.0.values().flat_map(|entry| match entry {
            Entry::Wish(wish) => [wish.often, wish.strength],
            Entry::Other(_) => [None; 2],
        });
        numbers
            .into_iter()
            .all(|number| number.is_none_or(f64::is_finite))
    }

    /// How many types have something written down.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
