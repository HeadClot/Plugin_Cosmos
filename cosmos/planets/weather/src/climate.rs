//! The climate that the engine's weather runs with on a planet: which of its
//! ready climates comes nearest, and the numbers that are the planet's own.
//!
//! Whoever writes them into the engine takes all numbers of [`Climate::base`]
//! first and these over them. No engine here, so the names are the engine's words.

use crate::conditions::{Conditions, Gas};
use crate::kinds::Kind;
use crate::{Outcome, Wishes, outcome};

/// Under this pressure nothing blows, so there is no weather to simulate.
const LEAST_BAR: f64 = 0.004;
/// Under this it is as on Mars: dust, and no clouds of water.
const THIN_BAR: f64 = 0.05;
/// The smallest planet and the warmth that the engine can take.
const LEAST_RADIUS_KM: f64 = 1000.0;
const MOST_RADIUS_KM: f64 = 1_000_000.0;
const WARMTH_C: [f64; 2] = [-272.0, 5000.0];
const GRAVITY_M_S2: [f64; 2] = [0.01, 1000.0];
const MOST_HOURS: f64 = 1_000_000.0;

/// The engine's ready climates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Earth,
    Desert,
    Methane,
    Acid,
    GasGiant,
    OneFace,
}

impl Base {
    /// What the engine calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Earth => "Earth",
            Self::Desert => "Desert",
            Self::Methane => "Methane",
            Self::Acid => "Acid",
            Self::GasGiant => "GasGiant",
            Self::OneFace => "OneFace",
        }
    }

    fn of(at: &Conditions) -> Self {
        let has = |kind: Kind| kind.needs().iter().all(|need| need.met(at) > 0.0);
        if at.gas == Gas::Hydrogen {
            Self::GasGiant
        } else if has(Kind::MethaneRain) {
            Self::Methane
        } else if has(Kind::AcidClouds) {
            Self::Acid
        } else if at.pressure_bar < THIN_BAR {
            Self::Desert
        } else if at.one_face {
            Self::OneFace
        } else {
            Self::Earth
        }
    }
}

/// What the orbit says, today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Today {
    /// One turn. 0 where it does not turn.
    pub day_hours: f64,
    /// Where the sun stands overhead at noon. North is above 0.
    pub sun_latitude_deg: f64,
    /// How much warmer than usual, for the distance alone.
    pub warmer_c: f64,
}

/// A climate for the engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climate {
    pub base: Base,
    pub radius_km: f64,
    pub gravity_m_s2: f64,
    pub day_hours: f64,
    pub one_face: bool,
    /// This one and `warmest_c` may change while the weather runs. The others begin
    /// it anew.
    pub sun_latitude_deg: f64,
    /// `None` where the weather is far above the ground, as on Venus and on giants:
    /// there the warmth of the base counts.
    pub warmest_c: Option<f64>,
    pub wet_ground: f64,
    pub loose_ground: f64,
    /// The air also carries dust, which only the base `Desert` does by itself.
    pub add_dust: bool,
}

impl Climate {
    /// The climate of a planet. `None` when it has no air to speak of.
    pub fn of(at: &Conditions, wishes: &Wishes, gravity_m_s2: f64, today: &Today) -> Option<Self> {
        if at.pressure_bar.is_nan() || at.pressure_bar < LEAST_BAR {
            return None;
        }
        let base = Base::of(at);
        let is_deep = matches!(base, Base::Acid | Base::GasGiant);
        let share = |value: f64| within(value, [0.0, 1.0], 0.0);
        // Dust does not rise from a sea, nor from ground that is wet.
        let blown = [Kind::DustStorm, Kind::Sandstorm].map(|kind| outcome(kind, at, wishes));
        let dusty = blown.iter().any(|it| matches!(it, Outcome::Happens { .. }));
        // Without loose ground the engine lifts none.
        let unwanted = !dusty && blown.contains(&Outcome::Forbidden);
        Some(Self {
            base,
            radius_km: within(at.radius_km, [LEAST_RADIUS_KM, MOST_RADIUS_KM], 6371.0),
            gravity_m_s2: within(gravity_m_s2, GRAVITY_M_S2, 9.8),
            day_hours: within(today.day_hours, [-MOST_HOURS, MOST_HOURS], 24.0),
            one_face: at.one_face,
            sun_latitude_deg: within(today.sun_latitude_deg, [-90.0, 90.0], 0.0),
            warmest_c: (!is_deep).then(|| within(at.warmest_c + today.warmer_c, WARMTH_C, 27.0)),
            wet_ground: share(at.sea),
            loose_ground: if unwanted {
                0.0
            } else {
                share(at.loose_ground)
            },
            add_dust: dusty && base != Base::Desert,
        })
    }

    /// Whether going from `before` to this one begins the weather anew.
    pub fn begins_anew(&self, before: &Self) -> bool {
        let same_today = Self {
            sun_latitude_deg: before.sun_latitude_deg,
            warmest_c: before.warmest_c,
            ..*self
        };
        same_today != *before || self.warmest_c.is_some() != before.warmest_c.is_some()
    }
}

/// `value` within its limits, or `usual` when it is no number.
fn within(value: f64, [least, most]: [f64; 2], usual: f64) -> f64 {
    if value.is_nan() {
        usual
    } else {
        value.clamp(least, most)
    }
}
