//! What a planet's tiles carry for the eye besides their biomes, so that an
//! editor can show a value of the climate on the ground itself.
//!
//! A vertex names four slots and how much there is of each, and a planet has a
//! colour for each slot. A value fits in there too: the slots are then steps of
//! a scale, and a vertex names the two its value lies between. So a planet that
//! shows temperature is drawn exactly like one that shows biomes.

use crate::{Ground, SLOTS, Sample};

/// What a ground's tiles name in their vertices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shows {
    #[default]
    Biomes,
    Temperature,
    Moisture,
    /// Above the sea.
    Height,
    /// See [`Paint`]: the slot is its place in [`Paint::ALL`].
    Painted,
}

/// What brushes did to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Nothing,
    Warmer,
    Colder,
    Wetter,
    Drier,
    Biome,
}

impl Paint {
    pub const ALL: [Self; 6] = [
        Self::Nothing,
        Self::Warmer,
        Self::Colder,
        Self::Wetter,
        Self::Drier,
        Self::Biome,
    ];
}

/// Degrees at the ends of the temperature scale. What is past them looks like
/// them.
const DEGREES: [f64; 2] = [-50.0, 50.0];

impl Shows {
    /// The values at both ends of its scale on `ground`. `None` for what has no
    /// scale.
    pub fn scale(self, ground: &Ground) -> Option<[f64; 2]> {
        match self {
            Self::Biomes | Self::Painted => None,
            Self::Temperature => Some(DEGREES),
            Self::Moisture => Some([0.0, 100.0]),
            Self::Height => {
                let sea = ground.sea_level();
                let [low, high] = ground.range().map(|height| height - sea);
                // A smooth ball has no heights to tell apart.
                Some([low.min(-1.0), high.max(1.0)])
            }
        }
    }

    /// Where `sample` is on the scale, 0 to 1.
    pub fn at(self, ground: &Ground, sample: &Sample) -> Option<f64> {
        let [low, high] = self.scale(ground)?;
        let value = match self {
            Self::Temperature => sample.temperature_c,
            Self::Moisture => sample.moisture,
            _ => sample.height_m - ground.sea_level(),
        };
        // The coast is in the middle of the scale of heights, however much
        // deeper the sea is than the land is high.
        let at = match self {
            Self::Height if value < 0.0 => 0.5 - 0.5 * value / low,
            Self::Height => 0.5 + 0.5 * value / high,
            _ => (value - low) / (high - low),
        };
        Some(at.clamp(0.0, 1.0))
    }
}

/// A place on a scale as how much there is of each of its steps.
pub(crate) fn steps(at: f64) -> [f64; SLOTS] {
    let at = at * (SLOTS - 1) as f64;
    let below = (at as usize).min(SLOTS - 2);
    let mut out = [0.0; SLOTS];
    out[below + 1] = at - below as f64;
    out[below] = 1.0 - out[below + 1];
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_a_scale_is_between_two_steps() {
        for (at, first) in [(0.0, 0), (0.5, 15), (1.0, 30)] {
            let steps = steps(at);
            let sum: f64 = steps.iter().sum();
            let mean = steps.iter().zip(0u32..).map(|(s, i)| s * f64::from(i));
            assert!((sum - 1.0).abs() < 1.0e-12);
            assert!((mean.sum::<f64>() / 31.0 - at).abs() < 1.0e-12);
            assert!(steps[first] + steps[first + 1] > 0.999);
        }
    }
}
