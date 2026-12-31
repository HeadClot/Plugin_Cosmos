//! The types of weather: what each needs, and what it does to who is in it.

use crate::conditions::{Conditions, Gas};
use crate::need::Need::{self, *};

macro_rules! kinds {
    ($($(#[$about:meta])* $kind:ident = $key:literal: [$($need:expr),* $(,)?], $effects:expr;)*) => {
        /// A type of weather. Its key is in files and never changes.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Kind { $($(#[$about])* $kind),* }

        impl Kind {
            pub const ALL: [Self; [$($key),*].len()] = [$(Self::$kind),*];

            pub fn key(self) -> &'static str {
                match self { $(Self::$kind => $key),* }
            }

            /// Everything it needs. All of it, not some.
            pub fn needs(self) -> &'static [Need] {
                match self { $(Self::$kind => { const NEEDS: &[Need] = &[$($need),*]; NEEDS })* }
            }

            /// What it does at full strength.
            fn full(self) -> Effects {
                match self { $(Self::$kind => $effects),* }
            }
        }
    };
}

/// What a game can use. Everything is 0 in fair weather.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effects {
    /// How much of the sight is lost, 0 to 1.
    pub blind: f64,
    /// How much of the grip on the ground is lost, 0 to 1.
    pub slip: f64,
    /// Gusts and pushes, in m/s.
    pub push_m_s: f64,
    /// Hurts or wears down, 0 to 1. What that means is up to the game.
    pub damage: f64,
    /// Radiation, 0 to 1, that only a roof keeps off.
    pub radiation: f64,
}

const NONE: Effects = Effects {
    blind: 0.0,
    slip: 0.0,
    push_m_s: 0.0,
    damage: 0.0,
    radiation: 0.0,
};

/// Under this pressure there is no weather to speak of, only haze.
const REAL_AIR: Need = Air(0.05);

/// Below this a giant's clouds are methane, above it ammonia. One number for both,
/// so that no giant is without clouds.
const GIANT_C: f64 = -175.0;

kinds! {
    /// Bright, with a thin veil high up.
    Haze = "haze": [Air(0.000_1)], NONE;
    FairClouds = "fair_clouds": [REAL_AIR, NotGas(Gas::Hydrogen), Moisture(0.05), WaterClouds],
        NONE;
    Rain = "rain": [REAL_AIR, NotGas(Gas::Hydrogen), LiquidWater, Moisture(0.2)],
        Effects { blind: 0.3, slip: 0.3, ..NONE };
    Thunderstorm = "thunderstorm": [REAL_AIR, NotGas(Gas::Hydrogen), LiquidWater, Moisture(0.4), Warmth { from: 15.0, to: 60.0 }, RoomForStorms(1.0)],
        Effects { blind: 0.4, slip: 0.4, push_m_s: 20.0, damage: 0.3, ..NONE };
    Snow = "snow": [REAL_AIR, NotGas(Gas::Hydrogen), Moisture(0.15), Warmth { from: -60.0, to: 0.0 }],
        Effects { blind: 0.4, slip: 0.5, ..NONE };
    Blizzard = "blizzard": [REAL_AIR, NotGas(Gas::Hydrogen), Moisture(0.25), Warmth { from: -60.0, to: -5.0 }, Wind(10.0)],
        Effects { blind: 0.9, slip: 0.6, push_m_s: 20.0, damage: 0.2, ..NONE };
    Hail = "hail": [Air(0.3), NotGas(Gas::Hydrogen), LiquidWater, Moisture(0.5), Warmth { from: 20.0, to: 60.0 }, RoomForStorms(1.0)],
        Effects { blind: 0.3, slip: 0.4, damage: 0.5, ..NONE };
    /// Grows over warm seas.
    Hurricane = "hurricane": [Air(0.3), NotGas(Gas::Hydrogen), LiquidWater, Moisture(0.5), Sea(0.4), Warmth { from: 26.0, to: 60.0 }, RoomForStorms(2.0)],
        Effects { blind: 0.8, slip: 0.6, push_m_s: 60.0, damage: 0.7, ..NONE };
    Fog = "fog": [REAL_AIR, NotGas(Gas::Hydrogen), Moisture(0.4), Warmth { from: -30.0, to: 25.0 }],
        Effects { blind: 0.9, ..NONE };
    /// Thin air is enough, as on Mars.
    DustStorm = "dust_storm": [Air(0.004), LooseGround(0.3), Dry(0.35), Land(0.05), Wind(12.0)],
        Effects { blind: 0.7, push_m_s: 8.0, damage: 0.1, ..NONE };
    DustDevils = "dust_devils": [Air(0.004), LooseGround(0.2), Dry(0.35), Land(0.05), Warmth { from: 0.0, to: 80.0 }],
        Effects { blind: 0.2, push_m_s: 10.0, ..NONE };
    Sandstorm = "sandstorm": [Air(0.3), LooseGround(0.5), Dry(0.25), Land(0.05), Wind(16.0)],
        Effects { blind: 0.9, push_m_s: 25.0, damage: 0.4, ..NONE };
    /// Large slow drops, as on Titan.
    MethaneRain = "methane_rain": [Air(0.8), Gas(Gas::Nitrogen), Warmth { from: -185.0, to: -170.0 }],
        Effects { blind: 0.3, slip: 0.3, ..NONE };
    /// Acid that dries up before it reaches the ground, as on Venus.
    AcidClouds = "acid_clouds": [Air(1.5), Gas(Gas::CarbonDioxide), Warmth { from: 100.0, to: 600.0 }],
        Effects { blind: 0.6, damage: 0.6, ..NONE };
    /// Like dust, it falls in thin air too.
    AshFall = "ash_fall": [Air(0.004), Volcanoes(0.3)],
        Effects { blind: 0.7, slip: 0.2, damage: 0.2, ..NONE };
    /// Contested. For looks more than for science.
    RockRain = "rock_rain": [Gas(Gas::Rock), Warmth { from: 1500.0, to: 4000.0 }],
        Effects { blind: 0.8, damage: 1.0, ..NONE };
    /// Bands, a great storm, and lightning in ammonia.
    GiantBands = "giant_bands": [Gas(Gas::Hydrogen), Air(0.5), Warmth { from: GIANT_C, to: 1500.0 }, RoomForStorms(2.0)],
        Effects { blind: 0.5, push_m_s: 80.0, damage: 0.4, ..NONE };
    MethaneBands = "methane_bands": [Gas(Gas::Hydrogen), Air(0.5), Warmth { from: -260.0, to: GIANT_C }, RoomForStorms(2.0)],
        Effects { blind: 0.4, push_m_s: 150.0, damage: 0.3, ..NONE };
    /// A steady wind to the hot side, and a ring of storms between the two.
    TwilightStorms = "twilight_storms": [REAL_AIR, OneFace],
        Effects { blind: 0.5, push_m_s: 30.0, damage: 0.2, ..NONE };
    Geysers = "geysers": [IceOverWater(0.2), Warmth { from: -240.0, to: -20.0 }],
        Effects { blind: 0.5, push_m_s: 15.0, ..NONE };
    /// Layers of frost in next to no air, as on Pluto.
    FrostHaze = "frost_haze": [ThinAir(0.001), Warmth { from: -260.0, to: -150.0 }], NONE;
    Aurora = "aurora": [Air(0.000_1), MagneticField(0.2), ActiveStar(0.2)], NONE;
    /// Its radiation is what air and a magnetic field let through ([`let_through`]).
    Flare = "flare": [ActiveStar(0.2)],
        Effects { radiation: 1.0, ..NONE };
    Meteors = "meteors": [Rubble(0.1)],
        Effects { damage: 0.6, ..NONE };
    Smog = "smog": [REAL_AIR, City(0.2), NotGas(Gas::Hydrogen)],
        Effects { blind: 0.6, damage: 0.05, ..NONE };
}

impl Kind {
    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// Comes from space, or out of the ground: it needs no air.
    pub fn needs_no_air(self) -> bool {
        matches!(self, Self::Geysers | Self::Flare | Self::Meteors)
    }

    /// What it does there at this strength.
    pub fn effects(self, strength: f64, at: &Conditions) -> Effects {
        let (full, strength) = (self.full(), strength.max(0.0));
        let share = |share: f64| (share * strength).min(1.0);
        Effects {
            blind: share(full.blind),
            slip: share(full.slip),
            push_m_s: full.push_m_s * strength,
            damage: share(full.damage),
            radiation: share(full.radiation) * let_through(at),
        }
    }
}

/// The share of a flare's radiation that reaches the ground. As much air as on
/// Mars hardly helps, as much as on Earth keeps nearly all of it off.
fn let_through(at: &Conditions) -> f64 {
    /// Each time this much more air leaves about a third of it.
    const THIRD_BAR: f64 = 0.15;
    /// What even the strongest field lets in, at the poles.
    const LEAK: f64 = 0.2;
    let air = libm::exp(-at.pressure_bar.max(0.0) / THIRD_BAR);
    let field = 1.0 - (1.0 - LEAK) * at.magnetic_field.clamp(0.0, 1.0);
    air * field
}
