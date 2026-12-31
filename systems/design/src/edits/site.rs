//! A place on the ground of a body with a level of its own.
//!
//! What is built on a planet goes into such a level, not under the star system in
//! the main one: the regions of a level are squares of flat ground, and an object is
//! in the region of its topmost parent. A level that lies flat at one place of the
//! planet has regions that work. One round its middle would put the two sides of the
//! planet into the same squares.

use super::add;
use cosmos_system::model::{Ground, Structure};
use cosmos_system::{Body, BodyId, Kind, Orbit, Random, System};

/// How far apart new places are, along the equator.
const APART_DEG: f64 = 10.0;

/// Whether something can be built on the ground of `body`.
pub fn can_have_site(body: &Body) -> bool {
    body.kind.can_have_ground() && body.radius_km.is_some() && !body.has_content()
}

/// How what is built on a body gets regions of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// It has a level already.
    Open(String),
    /// A level can be made for a place on its ground.
    Build,
    /// It has no ground, or something else is linked to it.
    Link,
}

/// The way for `body`.
pub fn way(body: &Body) -> Way {
    let link = body.content.as_deref().unwrap_or_default().trim();
    if link.to_ascii_lowercase().ends_with(".level") {
        Way::Open(link.to_owned())
    } else if can_have_site(body) {
        Way::Build
    } else {
        Way::Link
    }
}

/// Puts a place with the level `level` on the ground of `on`, where nothing of ours
/// stands yet. Returns its id, or `None` when nothing can stand there.
pub fn add_site(
    system: &mut System,
    on: &BodyId,
    name: &str,
    level: &str,
    random: &mut Random,
) -> Option<BodyId> {
    system.body(on).filter(|body| can_have_site(body))?;
    let longitude_deg = free_longitude(system, on);
    let mut orbit = Orbit::circle(1.0, 0.0);
    // On the ground it goes nowhere by itself.
    orbit.mode = cosmos_system::OrbitMode::Held;
    let site = Body {
        parent: Some(on.clone()),
        orbit: Some(orbit),
        content: Some(level.to_owned()),
        structure: Some(Structure {
            ground: Some(Ground {
                longitude_deg,
                ..Ground::default()
            }),
            ..Structure::default()
        }),
        ..Body::new(BodyId::new(""), name, Kind::Structure)
    };
    Some(add(system, site, random))
}

/// The first of the places along the equator that has nothing near it.
fn free_longitude(system: &System, on: &BodyId) -> f64 {
    let taken: Vec<DVec> = system
        .bodies
        .values()
        .filter(|body| body.parent.as_ref() == Some(on))
        .filter_map(|body| body.ground())
        .map(|ground| direction(ground.latitude_deg, ground.longitude_deg))
        .collect();
    let near = (0.5 * APART_DEG).to_radians().cos();
    let is_free = |longitude: &f64| {
        let at = direction(0.0, *longitude);
        let dot = |other: &DVec| (0..3).map(|axis| at[axis] * other[axis]).sum::<f64>();
        !taken.iter().any(|other| dot(other) > near)
    };
    let steps = (360.0 / APART_DEG) as u32;
    let places = (0..steps).map(|step| {
        let east = f64::from(step) * APART_DEG;
        if east > 180.0 {
            east - 360.0
        } else {
            east
        }
    });
    places.into_iter().find(is_free).unwrap_or(0.0)
}

type DVec = [f64; 3];

fn direction(latitude_deg: f64, longitude_deg: f64) -> DVec {
    let (up, out) = libm::sincos(latitude_deg.to_radians());
    let (north, east) = libm::sincos(longitude_deg.to_radians());
    [out * east, up, -out * north]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planet() -> (System, BodyId, Random) {
        let star = BodyId::new("star0000");
        let mut system = System::with_one_star("One", star.clone());
        let id = BodyId::new("veyra000");
        let mut veyra = Body::new(id.clone(), "Veyra", Kind::Planet);
        veyra.parent = Some(star);
        veyra.orbit = Some(Orbit::circle(1.5e8, 0.0));
        veyra.radius_km = Some(6000.0);
        system.insert(veyra);
        (system, id, Random::new(7))
    }

    #[test]
    fn a_place_stands_on_the_ground_and_keeps_the_planet_as_it_looks() {
        let (mut system, veyra, mut random) = planet();
        let before = system.body(&veyra).unwrap().clone();
        let level = "scene/veyra_place_1.level";
        let site = add_site(&mut system, &veyra, "Place", level, &mut random).unwrap();
        let place = system.body(&site).unwrap();
        assert_eq!(place.name, "Veyra Place");
        assert_eq!(place.content.as_deref(), Some(level));
        assert_eq!(system.stands_on(place).map(|body| &body.id), Some(&veyra));
        assert_eq!(system.body(&veyra), Some(&before));
        // Its middle is on the ground: no wall or floor of it hangs in the air.
        let away = system.game_position_m(&site, &veyra, 3.0).unwrap().length();
        let ground = 1000.0 * system.game_radius_km(&before).unwrap();
        assert!((away - ground).abs() < 1.0, "{away} {ground}");
    }

    #[test]
    fn every_body_has_a_way_to_regions() {
        let (mut system, veyra, mut random) = planet();
        let star = BodyId::new("star0000");
        assert_eq!(way(system.body(&star).unwrap()), Way::Link);
        assert_eq!(way(system.body(&veyra).unwrap()), Way::Build);
        let level = " scene/P.LEVEL ";
        let site = add_site(&mut system, &veyra, "Place", level, &mut random).unwrap();
        let open = Way::Open("scene/P.LEVEL".to_owned());
        assert_eq!(way(system.body(&site).unwrap()), open);
        let planet = system.bodies.get_mut(&veyra).unwrap();
        planet.content = Some("classes/Moss".to_owned());
        assert_eq!(way(planet), Way::Link);
    }

    #[test]
    fn places_are_not_on_top_of_each_other() {
        let (mut system, veyra, mut random) = planet();
        let mut seen: Vec<f64> = Vec::new();
        for number in 0..36 {
            let level = format!("scene/{number}.level");
            let id = add_site(&mut system, &veyra, "Place", &level, &mut random).unwrap();
            let ground = system.body(&id).unwrap().ground().unwrap().clone();
            assert!((-180.0..=180.0).contains(&ground.longitude_deg));
            assert!(!seen.contains(&ground.longitude_deg), "{number}");
            seen.push(ground.longitude_deg);
        }
    }

    #[test]
    fn nothing_is_built_on_a_star_or_on_a_body_that_a_level_stands_in_for() {
        let (mut system, veyra, mut random) = planet();
        let star = BodyId::new("star0000");
        assert_eq!(
            add_site(&mut system, &star, "P", "a.level", &mut random),
            None
        );
        system.bodies.get_mut(&veyra).unwrap().content = Some("b.level".to_owned());
        assert_eq!(
            add_site(&mut system, &veyra, "P", "a.level", &mut random),
            None
        );
        assert_eq!(system.bodies.len(), 2);
    }
}
