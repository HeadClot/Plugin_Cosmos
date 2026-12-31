//! What counts for the weather of a planet, or of one place on it.

/// The broad type of a planet. The names are those in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ground {
    Barren,
    Rocky,
    Desert,
    Ocean,
    Earthlike,
    Ice,
    Lava,
    GasGiant,
    IceGiant,
    Dwarf,
    WaterWorld,
    City,
}

impl Ground {
    pub const ALL: [Self; 12] = [
        Self::Barren,
        Self::Rocky,
        Self::Desert,
        Self::Ocean,
        Self::Earthlike,
        Self::Ice,
        Self::Lava,
        Self::GasGiant,
        Self::IceGiant,
        Self::Dwarf,
        Self::WaterWorld,
        Self::City,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Barren => "barren",
            Self::Rocky => "rocky",
            Self::Desert => "desert",
            Self::Ocean => "ocean",
            Self::Earthlike => "earthlike",
            Self::Ice => "ice",
            Self::Lava => "lava",
            Self::GasGiant => "gas_giant",
            Self::IceGiant => "ice_giant",
            Self::Dwarf => "dwarf",
            Self::WaterWorld => "water_world",
            Self::City => "city",
        }
    }

    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ground| ground.key() == key)
    }
}

/// What the air is mostly made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gas {
    Nitrogen,
    CarbonDioxide,
    Hydrogen,
    /// Vapour of the ground itself, on worlds that melt.
    Rock,
}

/// Shares go from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    /// The coldest and the warmest it gets.
    pub coldest_c: f64,
    pub warmest_c: f64,
    /// At the ground, or at the depth where a giant's clouds are. 0: no air.
    pub pressure_bar: f64,
    pub gas: Gas,
    /// Water in the air, compared with what it can hold: where it is driest and
    /// where it is wettest. Earth has its Sahara and its Amazon.
    pub moisture: [f64; 2],
    /// How much of the ground is under a sea.
    pub sea: f64,
    /// How much of the ground is dust or sand that wind can lift.
    pub loose_ground: f64,
    /// How strong the wind usually gets.
    pub wind_m_s: f64,
    pub radius_km: f64,
    /// How large the storms are.
    pub storm_size_km: f64,
    /// The same side always looks at the star.
    pub one_face: bool,
    pub volcanoes: f64,
    /// Ice above something warmer, kneaded by tides or warmed by the star.
    pub ice_over_water: f64,
    pub magnetic_field: f64,
    pub star_activity: f64,
    /// Rubble in the path of the planet: a belt, or what a comet left.
    pub rubble: f64,
    /// How much of the ground is built over.
    pub city: f64,
}

impl Conditions {
    /// A planet of this type as people imagine it, to begin from.
    pub fn usual(ground: Ground) -> Self {
        // As on Earth, but without anything special.
        let earth = Self {
            coldest_c: -40.0,
            warmest_c: 38.0,
            pressure_bar: 1.0,
            gas: Gas::Nitrogen,
            moisture: [0.4, 0.8],
            sea: 0.7,
            loose_ground: 0.1,
            wind_m_s: 14.0,
            radius_km: 6371.0,
            storm_size_km: 1000.0,
            one_face: false,
            volcanoes: 0.05,
            ice_over_water: 0.0,
            magnetic_field: 0.6,
            star_activity: 0.3,
            rubble: 0.2,
            city: 0.0,
        };
        let dead = Self {
            pressure_bar: 0.0,
            gas: Gas::CarbonDioxide,
            moisture: [0.0; 2],
            sea: 0.0,
            wind_m_s: 0.0,
            magnetic_field: 0.0,
            ..earth.clone()
        };
        match ground {
            Ground::Earthlike => earth,
            Ground::Barren => Self {
                coldest_c: -170.0,
                warmest_c: 120.0,
                loose_ground: 0.6,
                radius_km: 1800.0,
                volcanoes: 0.0,
                ..dead
            },
            // As on Mars.
            Ground::Rocky => Self {
                coldest_c: -120.0,
                warmest_c: 15.0,
                pressure_bar: 0.007,
                loose_ground: 0.6,
                wind_m_s: 25.0,
                radius_km: 3400.0,
                volcanoes: 0.0,
                ..dead
            },
            Ground::Desert => Self {
                coldest_c: -5.0,
                warmest_c: 55.0,
                moisture: [0.02, 0.12],
                sea: 0.0,
                loose_ground: 0.8,
                wind_m_s: 18.0,
                ..earth
            },
            Ground::Ocean => Self {
                coldest_c: -15.0,
                warmest_c: 34.0,
                moisture: [0.6, 0.9],
                sea: 0.93,
                ..earth
            },
            Ground::WaterWorld => Self {
                coldest_c: 2.0,
                warmest_c: 34.0,
                moisture: [0.8, 1.0],
                sea: 1.0,
                loose_ground: 0.0,
                volcanoes: 0.0,
                ..earth
            },
            Ground::City => Self {
                coldest_c: -20.0,
                warmest_c: 40.0,
                sea: 0.3,
                loose_ground: 0.0,
                volcanoes: 0.0,
                city: 0.8,
                ..earth
            },
            Ground::Ice => Self {
                coldest_c: -90.0,
                warmest_c: -8.0,
                pressure_bar: 0.6,
                moisture: [0.2, 0.5],
                sea: 0.0,
                loose_ground: 0.0,
                volcanoes: 0.0,
                ice_over_water: 0.5,
                ..earth
            },
            Ground::Lava => Self {
                coldest_c: 300.0,
                warmest_c: 1100.0,
                pressure_bar: 2.0,
                gas: Gas::CarbonDioxide,
                moisture: [0.0; 2],
                sea: 0.0,
                loose_ground: 0.05,
                volcanoes: 0.9,
                ..earth
            },
            Ground::GasGiant => Self {
                coldest_c: -140.0,
                warmest_c: -90.0,
                gas: Gas::Hydrogen,
                sea: 0.0,
                loose_ground: 0.0,
                wind_m_s: 100.0,
                radius_km: 70_000.0,
                storm_size_km: 10_000.0,
                volcanoes: 0.0,
                magnetic_field: 1.0,
                ..earth
            },
            Ground::IceGiant => Self {
                coldest_c: -220.0,
                warmest_c: -190.0,
                gas: Gas::Hydrogen,
                sea: 0.0,
                loose_ground: 0.0,
                wind_m_s: 300.0,
                radius_km: 25_000.0,
                storm_size_km: 5000.0,
                volcanoes: 0.0,
                magnetic_field: 0.7,
                ..earth
            },
            // As on Pluto: a breath of nitrogen, and frost.
            Ground::Dwarf => Self {
                coldest_c: -235.0,
                warmest_c: -210.0,
                pressure_bar: 0.000_01,
                gas: Gas::Nitrogen,
                loose_ground: 0.0,
                radius_km: 1200.0,
                volcanoes: 0.0,
                ice_over_water: 0.3,
                star_activity: 0.3,
                ..dead
            },
        }
    }

    pub fn has_air(&self) -> bool {
        self.pressure_bar > 0.0
    }
}

/// Where water boils under this pressure. `None` where it is never liquid.
pub fn boiling_c(pressure_bar: f64) -> Option<f64> {
    /// Below this pressure ice turns straight into vapour.
    const LEAST_BAR: f64 = 0.006_12;
    /// The heat that turns water into vapour, over the gas constant.
    const HEAT_K: f64 = 40_660.0 / 8.314;
    /// Above this there is no difference between the two any more.
    const MOST_C: f64 = 374.0;
    if pressure_bar.is_nan() || pressure_bar < LEAST_BAR {
        return None;
    }
    let inverse = 1.0 / 373.15 - libm::log(pressure_bar) / HEAT_K;
    if inverse <= 1.0 / (MOST_C + 273.15) {
        return Some(MOST_C);
    }
    Some(1.0 / inverse - 273.15)
}
