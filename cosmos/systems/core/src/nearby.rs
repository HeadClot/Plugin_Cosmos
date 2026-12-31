//! What a system does to the weather of a body besides its warmth: flares of its
//! star, and rubble that falls as meteors.

use crate::model::FieldShape;
use crate::{Body, BodyId, Orbit, OrbitMode, System};
use std::f64::consts::PI;

/// Parents that are followed before a chain counts as endless.
const DEEPEST: usize = 64;
/// Stray rocks that every body meets.
const STRAY: f64 = 0.2;
const COMET_DUST: f64 = 0.6;
const IN_A_BELT: f64 = 1.0;
/// Dust lies this far beside the path of a comet, as a share of the distance to
/// the star. Halley's comes a little nearer than that to the Earth.
const DUST_REACHES: f64 = 0.07;
/// Points that are looked at on each of the two ways a comet comes past an orbit.
const STEPS: u32 = 512;
/// How lively stars are by their temperature. Red dwarfs flare most, and hot
/// stars hardly at all: they do not boil at the surface.
const LIVELY: [(f64, f64); 4] = [(3500.0, 0.9), (5000.0, 0.45), (5800.0, 0.3), (7500.0, 0.1)];

/// All three are what the weather rules ask for. Shares are from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearby {
    /// One side always looks at the star.
    pub one_face: bool,
    pub star_activity: f64,
    pub rubble: f64,
}

impl System {
    /// What is around `id`, `days` after time zero. `None` when it is not there.
    pub fn nearby(&self, id: &BodyId, days: f64) -> Option<Nearby> {
        let body = self.body(id)?;
        let sun = self.sun(id, days).and_then(|sun| self.body(&sun.star));
        let star = sun.and_then(|body| body.star.as_ref());
        Some(Nearby {
            one_face: self.turning(id).is_some_and(|turning| turning.one_face),
            star_activity: star.map_or(0.0, |star| lively(star.temperature_k)),
            rubble: self.rubble(body),
        })
    }

    /// The most rubble that `body`, or what carries it, comes through.
    fn rubble(&self, body: &Body) -> f64 {
        let mut most = STRAY;
        let mut at = body;
        for _ in 0..DEEPEST {
            let (Some(parent), Some(orbit)) = (&at.parent, &at.orbit) else {
                break;
            };
            let others = self.children(Some(parent)).into_iter();
            for other in others.filter(|other| other.id != at.id) {
                if in_belt(orbit, other) {
                    return IN_A_BELT;
                }
                if most < COMET_DUST && other.kind.leaves_dust() {
                    let comet = other.orbit.as_ref();
                    if comet.is_some_and(|comet| crosses(comet, orbit)) {
                        most = COMET_DUST;
                    }
                }
            }
            let Some(next) = self.body(parent) else {
                break;
            };
            at = next;
        }
        most
    }
}

pub(crate) fn lively(temperature_k: f64) -> f64 {
    let (first, last) = (LIVELY[0], LIVELY[LIVELY.len() - 1]);
    if temperature_k.is_nan() || temperature_k >= last.0 {
        return last.1;
    }
    let pairs = LIVELY.iter().zip(&LIVELY[1..]);
    let mut between = pairs.filter(|(_, next)| temperature_k < next.0);
    between.next().map_or(first.1, |(one, next)| {
        let way = ((temperature_k - one.0) / (next.0 - one.0)).max(0.0);
        one.1 + (next.1 - one.1) * way
    })
}

/// Whether the orbit comes through a belt or ring round the same body.
fn in_belt(orbit: &Orbit, other: &Body) -> bool {
    let Some(field) = &other.field else {
        return false;
    };
    if field.shape == FieldShape::Cluster || orbit.mode == OrbitMode::Fixed {
        return false;
    }
    let near = orbit.closest_km().max(field.inner_km);
    let far = orbit.farthest_km().min(field.outer_km);
    let clear = |gap: &[f64; 2]| gap[0] <= near && far <= gap[1];
    near <= far && !field.gaps_km.iter().any(clear)
}

/// Whether the path of a comet comes near an orbit round the same star.
fn crosses(comet: &Orbit, orbit: &Orbit) -> bool {
    let fixed = [comet, orbit]
        .iter()
        .any(|one| one.mode == OrbitMode::Fixed);
    let apart = 1.0 + DUST_REACHES;
    if fixed
        || comet.closest_km() > orbit.farthest_km() * apart
        || comet.farthest_km() * apart < orbit.closest_km()
    {
        return false;
    }
    let (towards, along) = orbit.directions();
    let narrow = ((1.0 - orbit.roundness) * (1.0 + orbit.roundness)).sqrt();
    // Only the part of the path that is as far out as the orbit. A long path has
    // most of its points far away from everything.
    let angle = |km: f64| {
        if comet.roundness < 1e-9 {
            return None;
        }
        let cos = (1.0 - km / comet.average_distance_km) / comet.roundness;
        Some(libm::acos(cos.clamp(-1.0, 1.0)))
    };
    let first = angle(orbit.closest_km() / apart).unwrap_or(0.0);
    let last = angle(orbit.farthest_km() * apart).unwrap_or(PI);
    let ways = (0..=STEPS).flat_map(|step| {
        let at = first + (last - first) * f64::from(step) / f64::from(STEPS);
        [at, -at]
    });
    ways.into_iter().any(|at| {
        let place = comet.point_at(at);
        // The point of the orbit that lies about the same way from the star.
        let x = place.dot(towards) / orbit.average_distance_km + orbit.roundness;
        let y = place.dot(along) / (orbit.average_distance_km * narrow);
        let beside = orbit.point_at(libm::atan2(y, x));
        place.distance(beside) < DUST_REACHES * beside.length()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::AU_KM;
    use crate::model::Field;
    use crate::Kind;

    fn id(text: &str) -> BodyId {
        BodyId::new(text)
    }

    fn with(other: Kind, orbit: Option<Orbit>, field: Option<Field>) -> System {
        let mut system = System::with_one_star("One", id("star0000"));
        let mut add = |name: &str, parent: &str, kind, orbit, field| {
            let mut body = Body::new(id(name), name, kind);
            body.parent = Some(id(parent));
            body.orbit = orbit;
            body.field = field;
            system.insert(body);
        };
        let circle = |km| Some(Orbit::circle(km, 0.0));
        add("planet00", "star0000", Kind::Planet, circle(AU_KM), None);
        add("moon0000", "planet00", Kind::Moon, circle(400_000.0), None);
        add("other000", "star0000", other, orbit, field);
        system
    }

    fn rubble(system: &System) -> f64 {
        let of = |name| system.nearby(&id(name), 0.0).unwrap().rubble;
        // A moon goes where its planet goes.
        assert_eq!(of("planet00"), of("moon0000"));
        of("planet00")
    }

    fn belt(inner: f64, outer: f64, gaps: &[[f64; 2]]) -> System {
        let text = serde_json::json!({
            "shape": "belt", "inner_km": inner * AU_KM, "outer_km": outer * AU_KM,
            "amount": 10, "smallest_rock_m": 1.0, "largest_rock_m": 2.0, "seed": 1,
            "gaps_km": gaps.iter().map(|gap| gap.map(|au| au * AU_KM)).collect::<Vec<_>>(),
        });
        let field = serde_json::from_value(text).unwrap();
        with(Kind::Field, None, Some(field))
    }

    #[test]
    fn a_belt_in_the_way_brings_meteors() {
        assert_eq!(rubble(&belt(0.9, 1.1, &[])), IN_A_BELT);
        assert_eq!(rubble(&belt(2.0, 3.0, &[])), STRAY);
        assert_eq!(rubble(&belt(0.5, 2.0, &[[0.9, 1.1]])), STRAY);
    }

    #[test]
    fn a_comet_brings_meteors_where_its_path_comes_near() {
        let comet = |closest: f64, tilt_deg: f64, orbit_direction_deg: f64| {
            let mut orbit = Orbit::circle(AU_KM, 0.0);
            orbit.set_ends(closest * AU_KM, 35.0 * AU_KM);
            orbit.tilt_deg = tilt_deg;
            orbit.orbit_direction_deg = orbit_direction_deg;
            rubble(&with(Kind::Comet, Some(orbit), None))
        };
        assert_eq!(comet(0.6, 0.0, 0.0), COMET_DUST);
        assert_eq!(comet(1.5, 0.0, 0.0), STRAY);
        // Straight through, but high over the planet's path where it is as far out.
        assert_eq!(comet(0.6, 90.0, 90.0), STRAY);
        // It goes through the flat plane exactly on the planet's path.
        assert_eq!(comet(1.0, 90.0, 0.0), COMET_DUST);
    }

    #[test]
    fn a_comet_from_very_far_out_is_not_missed() {
        for farthest in [35.0, 600.0, 10_000.0, 100_000.0] {
            for step in 0..24 {
                // From well inside the planet's path to just inside it.
                let mut orbit = Orbit::circle(AU_KM, 0.0);
                orbit.set_ends((0.3 + 0.029 * f64::from(step)) * AU_KM, farthest * AU_KM);
                orbit.orbit_direction_deg = 15.0 * f64::from(step);
                let far = rubble(&with(Kind::Comet, Some(orbit), None));
                assert_eq!(far, COMET_DUST, "{farthest} AU, {step}");
            }
        }
        // One that goes round nearly in a circle.
        let round = |au| {
            rubble(&with(
                Kind::Comet,
                Some(Orbit::circle(au * AU_KM, 0.0)),
                None,
            ))
        };
        assert_eq!([round(1.05), round(1.2)], [COMET_DUST, STRAY]);
    }

    #[test]
    fn red_dwarfs_flare_most() {
        let all: Vec<f64> = [2500.0, 3500.0, 4000.0, 5772.0, 7000.0, 30_000.0]
            .map(lively)
            .into();
        assert!(all.windows(2).all(|two| two[0] >= two[1]), "{all:?}");
        assert!((lively(5772.0) - 0.3).abs() < 0.02);
        assert!((0.0..=1.0).contains(&lively(f64::NAN)));
        let system = belt(2.0, 3.0, &[]);
        assert_eq!(system.nearby(&id("nobody00"), 0.0), None);
        let star = system.nearby(&id("star0000"), 0.0).unwrap();
        assert!(star.star_activity == 0.0 && !star.one_face);
    }
}
