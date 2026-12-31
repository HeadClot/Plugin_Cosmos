//! How large the system is in the level: distances and sizes by one number.

use crate::fields::round_to;
use cosmos_system::System;

/// The digits that are kept of the speed, so that going there and back again gives
/// the same number.
const DIGITS: usize = 9;

/// Sets both scales. Ships cruise slower in a smaller system, so that trips take
/// as long as before.
pub fn set_scales(system: &mut System, distance: f64, size: f64) {
    let times = distance / system.distance_scale;
    if times.is_finite() && times > 0.0 {
        system.cruise_speed_km_s = round_to(system.cruise_speed_km_s * times, DIGITS);
    }
    (system.distance_scale, system.size_scale) = (distance, size);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelScale {
    Real,
    Tenth,
    Hundredth,
}

impl LevelScale {
    pub const ALL: [Self; 3] = [Self::Real, Self::Tenth, Self::Hundredth];

    pub fn factor(self) -> f64 {
        match self {
            Self::Real => 1.0,
            Self::Tenth => 0.1,
            Self::Hundredth => 0.01,
        }
    }

    /// `None` for other numbers, or when distances and sizes differ.
    pub fn of(system: &System) -> Option<Self> {
        let is = |scale: &Self| [system.distance_scale, system.size_scale] == [scale.factor(); 2];
        Self::ALL.into_iter().find(is)
    }

    pub fn set(self, system: &mut System) {
        set_scales(system, self.factor(), self.factor());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simple::place::Travel;

    #[test]
    fn a_choice_sets_both_numbers_and_is_found_again() {
        let mut system = System::empty("Here");
        for scale in LevelScale::ALL {
            scale.set(&mut system);
            assert_eq!(LevelScale::of(&system), Some(scale));
        }
        system.size_scale = 1.0;
        assert_eq!(LevelScale::of(&system), None);
    }

    #[test]
    fn trips_take_as_long_at_any_scale() {
        let mut system = System::empty("Here");
        Travel::Normal.set(&mut system);
        let (speed, seconds) = (system.cruise_speed_km_s, system.travel_seconds(1e8));
        let seconds = seconds.unwrap();
        for scale in [LevelScale::Tenth, LevelScale::Hundredth, LevelScale::Real] {
            scale.set(&mut system);
            let now = system.travel_seconds(1e8).unwrap();
            assert!((now / seconds - 1.0).abs() < 1e-6, "{scale:?}: {now}");
            assert_eq!(Travel::of(&system), Some(Travel::Normal));
            for travel in Travel::ALL {
                travel.set(&mut system);
                assert_eq!(Travel::of(&system), Some(travel));
            }
            Travel::Normal.set(&mut system);
        }
        assert_eq!(system.cruise_speed_km_s, speed);
    }

    #[test]
    fn a_scale_without_sense_leaves_the_speed_alone() {
        let mut system = System::empty("Here");
        let speed = system.cruise_speed_km_s;
        system.distance_scale = 0.0;
        LevelScale::Tenth.set(&mut system);
        assert_eq!(system.cruise_speed_km_s, speed);
    }
}
