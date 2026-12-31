//! What the orbit does to the weather of a planet or moon: how high the sun
//! stands, how much light arrives today, and which season that makes.
//!
//! Everything is a function of the system and a time. Nothing here moves the
//! ground or the climate: whoever shows them asks once in a while.

use crate::constants::AU_KM;
use crate::{Body, BodyId, OrbitMode, System};
use glam::DVec3;

/// With the sun never farther than this from the equator nobody notices seasons.
const LEAST_DEG: f64 = 1.0;
/// Parents that are followed before a chain counts as endless.
const DEEPEST: usize = 64;

/// A season of the northern half. In the south it is the opposite one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    /// The one at the same time on the other half.
    pub fn opposite(self) -> Self {
        match self {
            Self::Spring => Self::Autumn,
            Self::Summer => Self::Winter,
            Self::Autumn => Self::Spring,
            Self::Winter => Self::Summer,
        }
    }
}

/// The star that gives a body most of its light, as it is seen from there.
#[derive(Clone, Debug, PartialEq)]
pub struct Sun {
    pub star: BodyId,
    /// Where it stands straight overhead at noon. North is above 0.
    pub latitude_deg: f64,
    /// The light of all stars together, compared with the Earth's.
    pub light: f64,
    /// `None` where the axis hardly leans, or nothing goes round.
    pub season: Option<Season>,
}

/// How a body turns under its sun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    /// One side always looks at the star.
    pub one_face: bool,
    /// One turn. 0 where it does not turn.
    pub day_hours: f64,
}

impl System {
    /// The sun of `id`, `days` after time zero. `None` for a star, and where no
    /// star shines.
    pub fn sun(&self, id: &BodyId, days: f64) -> Option<Sun> {
        let body = self.body(id).filter(|body| body.star.is_none())?;
        let mut light = 0.0;
        let mut main: Option<(&BodyId, f64, DVec3)> = None;
        for (star, suns) in self.shining() {
            let Some(seen) = self.state_seen_from(&star.id, id, days) else {
                continue;
            };
            let km = seen.position_km.length();
            let from_it = suns * (AU_KM / km) * (AU_KM / km);
            if !(km > 0.0 && from_it.is_finite()) {
                continue;
            }
            light += from_it;
            if main.is_none_or(|(_, most, _)| from_it > most) {
                main = Some((&star.id, from_it, seen.position_km / km));
            }
        }
        let (star, _, towards) = main?;
        let north = north(body);
        let latitude = libm::asin(north.dot(towards).clamp(-1.0, 1.0));
        Some(Sun {
            star: star.clone(),
            latitude_deg: latitude.to_degrees(),
            light,
            season: self.season(id, star, north, days),
        })
    }

    /// The light of all stars at `id` when everything is at its average distance,
    /// compared with the Earth's.
    pub fn average_light(&self, id: &BodyId) -> f64 {
        let own = self.way_up(id);
        let stars = self.shining().filter(|(star, _)| star.id != *id);
        let light = stars.filter_map(|(star, suns)| {
            let square = apart(&own, &self.way_up(&star.id))?;
            (square > 0.0).then(|| suns * AU_KM * AU_KM / square)
        });
        light.sum()
    }

    /// How much warmer than on average a body is today, for its distance alone,
    /// when it is `mean_c` on average. The ground follows this slowly.
    pub fn warmer_today_c(&self, id: &BodyId, mean_c: f64, days: f64) -> Option<f64> {
        const ZERO_C_K: f64 = 273.15;
        let (now, usual) = (self.sun(id, days)?.light, self.average_light(id));
        let kelvin = (mean_c + ZERO_C_K).max(0.0);
        let warmer = kelvin * (libm::pow(now / usual, 0.25) - 1.0);
        warmer.is_finite().then_some(warmer)
    }

    /// How long a year is on `id`: once round the star that gives most light.
    /// On a moon that is the year of its planet. `None` when nothing goes round.
    pub fn year_days(&self, id: &BodyId, days: f64) -> Option<f64> {
        let star = self.sun(id, days)?.star;
        self.round_days(self.goes_round(id, &star)?).map(f64::abs)
    }

    /// How long a body needs once round. `None` for one that stands still, which
    /// has an orbit time in the file all the same.
    fn round_days(&self, body: &Body) -> Option<f64> {
        let orbit = body.orbit.as_ref()?;
        let time = self.orbit_time_days(body);
        let moves = orbit.mode == OrbitMode::Moving && time != 0.0 && time.is_finite();
        moves.then_some(time)
    }

    /// How `id` turns under its star. A moon that always shows its planet the same
    /// side does turn under the star: once a month, if it moves.
    pub fn turning(&self, id: &BodyId) -> Option<Turning> {
        let body = self.body(id)?;
        let spin = body.spin.as_ref()?;
        if !spin.tidally_locked {
            let turns = spin.day_hours.is_finite();
            return Some(Turning {
                one_face: false,
                day_hours: if turns { spin.day_hours } else { 0.0 },
            });
        }
        let parent = body.parent.as_ref().and_then(|parent| self.body(parent));
        let one_face = parent.is_some_and(|parent| parent.star.is_some());
        let month = self.round_days(body).filter(|_| !one_face);
        Some(Turning {
            one_face,
            day_hours: month.map_or(0.0, |days| 24.0 * days),
        })
    }

    /// The stars that give light, and how much.
    fn shining(&self) -> impl Iterator<Item = (&Body, f64)> {
        self.bodies.values().filter_map(|body| {
            let suns = body.star.as_ref()?.brightness_suns;
            (suns.is_finite() && suns > 0.0).then_some((body, suns))
        })
    }

    /// `id`, or the one above it, that carries it round `star` or round something
    /// the star belongs to.
    fn goes_round(&self, id: &BodyId, star: &BodyId) -> Option<&Body> {
        let around: Vec<_> = self.way_up(star).into_iter().map(|(id, _)| id).collect();
        let mut at = self.body(id)?;
        for _ in 0..DEEPEST {
            let parent = at.parent.as_ref()?;
            if around.iter().any(|id| id.as_ref() == Some(parent)) {
                return Some(at);
            }
            at = self.body(parent)?;
        }
        None
    }

    fn season(&self, id: &BodyId, star: &BodyId, north: DVec3, days: f64) -> Option<Season> {
        // By the planet of a moon, or the seasons would change with each month.
        let carrier = self.goes_round(id, star)?;
        let seen = self.state_seen_from(star, &carrier.id, days)?;
        let towards = seen.position_km.try_normalize()?;
        let speed = seen.velocity_km_s;
        let across = speed - towards * towards.dot(speed);
        // How far the axis leans out of the way it goes round.
        let round = towards.cross(across).try_normalize()?;
        let most = libm::asin(north.cross(round).length().min(1.0)).to_degrees();
        if most < LEAST_DEG {
            return None;
        }
        let rises = north.dot(across) > 0.0;
        Some(match (north.dot(towards) >= 0.0, rises) {
            (true, true) => Season::Spring,
            (true, false) => Season::Summer,
            (false, false) => Season::Autumn,
            (false, true) => Season::Winter,
        })
    }

    /// What a body goes round, one after the other up to the middle of the system,
    /// and the square of its average distance from each.
    fn way_up(&self, id: &BodyId) -> Vec<(Option<BodyId>, f64)> {
        let mut way = vec![(Some(id.clone()), 0.0)];
        let mut far = 0.0;
        let mut at = self.body(id);
        while let Some(body) = at.filter(|_| way.len() < DEEPEST) {
            let step = average_km(body);
            far += step * step;
            way.push((body.parent.clone(), far));
            at = body.parent.as_ref().and_then(|id| self.body(id));
        }
        way
    }
}

/// The way north from the middle of a body: the axis it turns round.
fn north(body: &Body) -> DVec3 {
    let tilt = body.spin.as_ref().map_or(0.0, |spin| spin.axial_tilt_deg);
    let tilt = if tilt.is_finite() { tilt } else { 0.0 };
    let (sin, cos) = libm::sincos(tilt.to_radians());
    DVec3::new(0.0, cos, sin)
}

fn average_km(body: &Body) -> f64 {
    match &body.orbit {
        None => 0.0,
        Some(orbit) if orbit.mode == OrbitMode::Fixed => {
            DVec3::from_array(orbit.fixed_position_km.unwrap_or_default()).length()
        }
        Some(orbit) => orbit.average_distance_km.max(0.0),
    }
}

/// The square of the average distance between two bodies, from the first thing
/// that both go round.
fn apart(one: &[(Option<BodyId>, f64)], other: &[(Option<BodyId>, f64)]) -> Option<f64> {
    one.iter().find_map(|(id, near)| {
        let shared = other.iter().find(|(other, _)| other == id)?;
        Some(near + shared.1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Spin;
    use crate::{Kind, Orbit};

    fn id(text: &str) -> BodyId {
        BodyId::new(text)
    }

    /// A planet as far as the Earth, that leans as much, with a moon.
    fn earth(roundness: f64) -> System {
        let mut system = System::with_one_star("One", id("star0000"));
        let mut planet = Body::new(id("planet00"), "Planet", Kind::Planet);
        planet.parent = Some(id("star0000"));
        planet.mass_kg = Some(crate::constants::EARTH_MASS_KG);
        let mut orbit = Orbit::circle(AU_KM, 0.0);
        orbit.roundness = roundness;
        planet.orbit = Some(orbit);
        planet.spin = Some(Spin {
            day_hours: 24.0,
            axial_tilt_deg: 23.4,
            start_deg: 0.0,
            tidally_locked: false,
            other: Default::default(),
        });
        let mut moon = Body::new(id("moon0000"), "Moon", Kind::Moon);
        moon.parent = Some(id("planet00"));
        moon.orbit = Some(Orbit::circle(384_400.0, 0.0));
        moon.spin = planet.spin.clone().map(|spin| Spin {
            tidally_locked: true,
            ..spin
        });
        system.insert(planet);
        system.insert(moon);
        system
    }

    #[test]
    fn a_leaning_axis_makes_four_seasons_in_a_year() {
        let system = earth(0.0);
        for of in ["planet00", "moon0000"] {
            let year = system.year_days(&id(of), 0.0).unwrap();
            assert!((year - 365.25).abs() < 0.5, "{of}: {year}");
            let suns: Vec<_> = (0..360)
                .map(|k| system.sun(&id(of), year * f64::from(k) / 360.0).unwrap())
                .collect();
            let most = suns.iter().map(|sun| sun.latitude_deg).fold(0.0, f64::max);
            let least = suns.iter().map(|sun| sun.latitude_deg).fold(0.0, f64::min);
            assert!((most - 23.4).abs() < 0.2 && (least + 23.4).abs() < 0.2);
            let mut order: Vec<_> = suns.iter().map(|sun| sun.season.unwrap()).collect();
            order.dedup();
            if order.first() == order.last() {
                order.pop();
            }
            // Each comes once, whatever the moon does meanwhile.
            assert_eq!(order.len(), 4, "{of}: {order:?}");
            for (now, next) in order.iter().zip(order.iter().cycle().skip(1)) {
                use Season::*;
                let follows = match now {
                    Spring => Summer,
                    Summer => Autumn,
                    Autumn => Winter,
                    Winter => Spring,
                };
                assert_eq!(*next, follows);
            }
        }
        assert_eq!(Season::Summer.opposite(), Season::Winter);
    }

    #[test]
    fn an_upright_axis_has_no_seasons() {
        let mut system = earth(0.0);
        let planet = system.bodies.get_mut(&id("planet00")).unwrap();
        planet.spin.as_mut().unwrap().axial_tilt_deg = 0.0;
        let sun = system.sun(&id("planet00"), 40.0).unwrap();
        assert_eq!(sun.season, None);
        assert!(sun.latitude_deg.abs() < 1e-9);
        assert!((sun.light - 1.0).abs() < 1e-3, "{}", sun.light);
    }

    #[test]
    fn an_oval_orbit_is_warm_when_near_and_cold_when_far() {
        let system = earth(0.2);
        let planet = id("planet00");
        let year = system.year_days(&planet, 0.0).unwrap();
        let days = (0..400).map(|k| year * f64::from(k) / 400.0);
        let warmer = days.map(|at| system.warmer_today_c(&planet, 15.0, at).unwrap());
        let all: Vec<f64> = warmer.collect();
        let most = all.iter().copied().fold(f64::MIN, f64::max);
        let least = all.iter().copied().fold(f64::MAX, f64::min);
        // Warmth falls with the root of the distance.
        assert!((most - 288.15 * ((1.0 / 0.8_f64).sqrt() - 1.0)).abs() < 0.1);
        assert!((least - 288.15 * ((1.0 / 1.2_f64).sqrt() - 1.0)).abs() < 0.1);
        let round = earth(0.0).warmer_today_c(&planet, 15.0, 100.0).unwrap();
        assert!(round.abs() < 1e-6, "{round}");
    }

    #[test]
    fn a_locked_planet_shows_one_face_and_a_locked_moon_does_not() {
        let mut system = earth(0.0);
        let turning = system.turning(&id("moon0000")).unwrap();
        assert!(!turning.one_face);
        assert!((turning.day_hours / 24.0 - 27.4).abs() < 0.3, "{turning:?}");
        let planet = system.bodies.get_mut(&id("planet00")).unwrap();
        planet.spin.as_mut().unwrap().tidally_locked = true;
        let turning = system.turning(&id("planet00")).unwrap();
        assert!(turning.one_face && turning.day_hours == 0.0);
    }

    #[test]
    fn what_stands_still_has_no_year_and_no_month() {
        let mut system = earth(0.0);
        let mut hold = |of: &str| {
            let body = system.bodies.get_mut(&id(of)).unwrap();
            body.orbit.as_mut().unwrap().mode = OrbitMode::Held;
            system.clone()
        };
        let moon = hold("moon0000");
        assert_eq!(moon.turning(&id("moon0000")).unwrap().day_hours, 0.0);
        // Its planet still takes it round the star.
        assert!(moon.year_days(&id("moon0000"), 0.0).is_some());
        let both = hold("planet00");
        assert_eq!(both.year_days(&id("planet00"), 0.0), None);
        assert_eq!(both.year_days(&id("moon0000"), 0.0), None);
        assert!(both.sun(&id("planet00"), 0.0).unwrap().season.is_none());
    }

    #[test]
    fn what_has_no_sun_says_so() {
        let mut system = earth(0.0);
        assert_eq!(system.sun(&id("star0000"), 0.0), None);
        assert_eq!(system.sun(&id("nobody00"), 0.0), None);
        let star = system.bodies.get_mut(&id("star0000")).unwrap();
        star.star.as_mut().unwrap().brightness_suns = f64::NAN;
        assert_eq!(system.sun(&id("planet00"), 0.0), None);
        assert_eq!(system.year_days(&id("planet00"), 0.0), None);
        assert_eq!(system.average_light(&id("planet00")), 0.0);
    }
}
