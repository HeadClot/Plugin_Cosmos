//! What a type of weather needs.

use crate::conditions::{Conditions, Gas, boiling_c};

/// The strength with just enough of something. Full strength takes twice as much.
const JUST: f64 = 0.3;

/// One thing without which a type of weather does not happen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// At least this much air, in bar.
    Air(f64),
    /// At most this much air, in bar, but some.
    ThinAir(f64),
    /// Air that is mostly this.
    Gas(Gas),
    /// Air of anything but this.
    NotGas(Gas),
    /// It gets as warm as `from` and as cold as `to` somewhere, some time.
    Warmth {
        from: f64,
        to: f64,
    },
    /// Warm enough for water, and not above its boiling point there.
    LiquidWater,
    /// Not so cold that the air holds no water, and below its boiling point there.
    WaterClouds,
    /// At least this much moisture somewhere.
    Moisture(f64),
    /// At most this much moisture somewhere.
    Dry(f64),
    /// At least this much of the ground under a sea.
    Sea(f64),
    /// At least this much of the ground above it.
    Land(f64),
    LooseGround(f64),
    Wind(f64),
    /// A planet this many storms large. Full strength takes four.
    RoomForStorms(f64),
    OneFace,
    Volcanoes(f64),
    IceOverWater(f64),
    MagneticField(f64),
    ActiveStar(f64),
    Rubble(f64),
    City(f64),
}

/// 0 below `least`, then from [`JUST`] up to 1 at twice as much.
fn enough(has: f64, least: f64) -> f64 {
    if has.is_nan() || has < least || has <= 0.0 {
        return 0.0;
    }
    (JUST + (1.0 - JUST) * (has / least - 1.0)).min(1.0)
}

fn yes(is: bool) -> f64 {
    if is { 1.0 } else { 0.0 }
}

impl Need {
    /// How well it is met: 0 not at all, 1 fully.
    pub fn met(self, at: &Conditions) -> f64 {
        match self {
            // More air makes no storm stronger by itself.
            Self::Air(bar) => yes(at.has_air() && at.pressure_bar >= bar),
            Self::ThinAir(bar) => yes(at.has_air() && at.pressure_bar <= bar),
            Self::Gas(gas) => yes(at.has_air() && at.gas == gas),
            Self::NotGas(gas) => yes(at.has_air() && at.gas != gas),
            Self::Warmth { from, to } => yes(at.warmest_c >= from && at.coldest_c <= to),
            Self::LiquidWater => {
                yes(at.warmest_c > 0.0
                    && boiling_c(at.pressure_bar).is_some_and(|c| at.coldest_c < c))
            }
            Self::WaterClouds => yes(at.warmest_c >= -60.0
                && boiling_c(at.pressure_bar).is_some_and(|c| at.coldest_c < c)),
            Self::Moisture(least) => enough(at.moisture[1], least),
            Self::Dry(most) => yes(at.moisture[0] <= most),
            Self::Sea(least) => enough(at.sea, least),
            Self::Land(least) => yes(1.0 - at.sea >= least),
            Self::LooseGround(least) => enough(at.loose_ground, least),
            Self::Wind(least) => enough(at.wind_m_s, least),
            Self::RoomForStorms(times) => {
                let room = at.radius_km / at.storm_size_km;
                if room >= times {
                    (room / 4.0).min(1.0)
                } else {
                    0.0
                }
            }
            Self::OneFace => yes(at.one_face),
            Self::Volcanoes(least) => enough(at.volcanoes, least),
            Self::IceOverWater(least) => enough(at.ice_over_water, least),
            Self::MagneticField(least) => enough(at.magnetic_field, least),
            Self::ActiveStar(least) => enough(at.star_activity, least),
            Self::Rubble(least) => enough(at.rubble, least),
            Self::City(least) => enough(at.city, least),
        }
    }
}
