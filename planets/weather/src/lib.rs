//! Which weather a planet has.
//!
//! Nobody switches a sandstorm on for a planet. They make it dry, windy and sandy,
//! and the storm follows. So a type of weather is a line of needs ([`kinds`]), a
//! planet is a set of [`Conditions`], and [`forecast`] tells for each type how
//! strong it gets, or everything that is missing. A designer can still forbid a
//! type or change it ([`Wishes`], kept in the planet's file).

mod climate;
mod conditions;
mod kinds;
mod need;
mod wishes;

pub use climate::{Base, Climate, Today};
pub use conditions::{Conditions, Gas, Ground, boiling_c};
pub use kinds::{Effects, Kind};
pub use need::Need;
pub use wishes::{MOST as MOST_WISHED, Wish, Wishes};

/// What becomes of one type of weather on a planet.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Happens {
        /// From just above 0 to 1, or more where the designer wants it stronger.
        strength: f64,
        /// How often, compared with usual.
        often: f64,
    },
    /// Everything that is missing for it.
    Cannot { missing: Vec<Need> },
    /// It could, but the designer does not want it.
    Forbidden,
}

/// What each type of weather does on a planet, in the order of [`Kind::ALL`].
pub fn forecast(at: &Conditions, wishes: &Wishes) -> Vec<(Kind, Outcome)> {
    let all = Kind::ALL.into_iter();
    all.map(|kind| (kind, outcome(kind, at, wishes))).collect()
}

/// What one type does there. What a planet cannot have cannot be wished for.
pub fn outcome(kind: Kind, at: &Conditions, wishes: &Wishes) -> Outcome {
    let needs = kind.needs();
    let missing: Vec<_> = needs
        .iter()
        .copied()
        .filter(|need| need.met(at) <= 0.0)
        .collect();
    if !missing.is_empty() {
        return Outcome::Cannot { missing };
    }
    let wish = wishes.of(kind);
    if wish.is_never() {
        return Outcome::Forbidden;
    }
    // It is as strong as what it has least of.
    let strength = needs.iter().map(|need| need.met(at)).fold(1.0, f64::min);
    Outcome::Happens {
        strength: strength * wish.strength(),
        often: wish.often(),
    }
}
