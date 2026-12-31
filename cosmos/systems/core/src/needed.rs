//! Which bodies of a level that runs have to be worked out now. The others stay on
//! their way as they were, until someone could see the difference: a place is a
//! function of the system and a time, so the moment a body is needed it is exact.
//!
//! No orbit is solved here. How far a body can have gone since the last time follows
//! from the fastest it ever goes, and that is held against how far away it is.

use crate::constants::SECONDS_PER_DAY;
use crate::{Body, BodyId, System};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// How far a body may be off in the sky, in radians: half a pixel of a screen with
/// 1080 lines that shows 60 degrees.
pub const OFF: f64 = 0.0005;
/// A body whose radius is a larger share of its distance is always exact. Below that
/// it is a point, one such pixel wide.
pub const LARGE: f64 = 0.0005;

/// The times that a level goes by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    pub days: f64,
    /// Hours of their own days, for planets that turn.
    pub turn_hours: f64,
    /// Seconds of the game.
    pub seconds: f64,
}

/// How a body was left when it was last worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    /// Metres from the body in the middle.
    pub place_m: DVec3,
    /// As it is shown, with everything that belongs to it.
    pub radius_m: f64,
    /// The speed it goes on with by itself, in metres in a second of the game. 0 for
    /// one that stands until it is worked out again.
    pub coasts_m_s: f64,
}

#[derive(Debug)]
struct Watched {
    parent: Option<BodyId>,
    /// It stands on its parent, and is worked out when that is.
    rides: bool,
    always: bool,
    /// The most it can move past the body in the middle.
    fastest_m_per_day: f64,
    seen_within_m: Option<f64>,
    left: Option<(Left, Times)>,
}

/// Keeps an eye on the bodies of one system.
#[derive(Debug)]
pub struct Watch {
    bodies: BTreeMap<BodyId, Watched>,
    /// How fast the ground under the body in the middle carries it: everything else
    /// seems to move by that.
    carried_m_per_hour: f64,
}

impl Watch {
    /// `origin` is the body in the middle, and `turns` says which planets turn.
    pub fn new(system: &System, origin: &Body, turns: impl Fn(&Body) -> bool) -> Self {
        let chain = |body: &Body| -> BTreeMap<BodyId, f64> {
            let above = system.ancestors(&body.id);
            let all = std::iter::once(system.body(&body.id).unwrap_or(body)).chain(above);
            all.map(|one| (one.id.clone(), system.fastest_km_s(one)))
                .collect()
        };
        let middle = chain(origin);
        let watched = |body: &Body| {
            let own = chain(body);
            // What the two have in common moves both.
            let apart = |one: &BTreeMap<BodyId, f64>, other: &BTreeMap<BodyId, f64>| -> f64 {
                let only = one.iter().filter(|(id, _)| !other.contains_key(id));
                only.map(|(_, speed)| speed).sum()
            };
            let km_s = apart(&own, &middle) + apart(&middle, &own);
            let rides = system.stands_on(body).is_some();
            let seen_within_m = system.seen_within_m(&body.id);
            Watched {
                parent: body.parent.clone(),
                rides,
                // Nobody here knows how large linked content is, or what it does.
                always: body.id == origin.id
                    || body.has_content()
                    || (rides && seen_within_m.is_some()),
                fastest_m_per_day: km_s * SECONDS_PER_DAY * system.distance_scale * 1000.0,
                seen_within_m,
                left: None,
            }
        };
        let bodies = system.bodies.values();
        Self {
            bodies: bodies
                .map(|body| (body.id.clone(), watched(body)))
                .collect(),
            carried_m_per_hour: carried_m_per_hour(system, origin, turns),
        }
    }

    /// The bodies that have to be worked out now, with every parent of theirs. `eyes`
    /// are the places that somebody looks from, in metres from the body in the middle:
    /// without one all bodies are needed. `asked` are those that are needed whatever
    /// can be seen.
    pub fn needed(&self, eyes: &[DVec3], now: Times, asked: &BTreeSet<BodyId>) -> BTreeSet<BodyId> {
        if eyes.is_empty() {
            return self.bodies.keys().cloned().collect();
        }
        let mut needed = BTreeSet::new();
        for (id, body) in &self.bodies {
            let is_needed = body.always
                || asked.contains(id)
                || (!body.rides && self.can_be_told(body, eyes, now));
            let mut next = is_needed.then_some(id);
            while let Some(id) = next.filter(|id| !needed.contains(*id)) {
                needed.insert(id.clone());
                let above = self.bodies.get(id).and_then(|body| body.parent.as_ref());
                next = above.filter(|parent| self.bodies.contains_key(*parent));
            }
        }
        for (id, body) in self.bodies.iter().filter(|(_, body)| body.rides) {
            if body.parent.as_ref().is_some_and(|on| needed.contains(on)) {
                needed.insert(id.clone());
            }
        }
        needed
    }

    /// Remembers how a body was left at `now`.
    pub fn worked_out(&mut self, id: &BodyId, left: Left, now: Times) {
        if let Some(body) = self.bodies.get_mut(id) {
            body.left = Some((left, now));
        }
    }

    /// Whether somebody could tell that `body` was not worked out since the last time.
    fn can_be_told(&self, body: &Watched, eyes: &[DVec3], now: Times) -> bool {
        let Some((left, at)) = &body.left else {
            return true;
        };
        let gone = body.fastest_m_per_day * (now.days - at.days).abs()
            + self.carried_m_per_hour * (now.turn_hours - at.turn_hours).abs();
        let off = gone + left.coasts_m_s * (now.seconds - at.seconds).abs();
        let away = eyes.iter().map(|eye| eye.distance(left.place_m));
        let away = away.fold(f64::INFINITY, f64::min) - off;
        // Asked this way round, a number without sense counts as needed.
        let cannot = off <= OFF * away
            && left.radius_m <= LARGE * away
            && body.seen_within_m.is_none_or(|within| within < away);
        !cannot
    }
}

fn carried_m_per_hour(system: &System, origin: &Body, turns: impl Fn(&Body) -> bool) -> f64 {
    let ground = system
        .stands_on(origin)
        .filter(|planet| system.can_turn(planet) && turns(planet));
    let (Some(planet), Some(offset_km)) = (ground, system.ground_offset_km(origin)) else {
        return 0.0;
    };
    match &planet.spin {
        // It turns with its orbit, now slower and now faster.
        Some(spin) if spin.tidally_locked => f64::INFINITY,
        Some(spin) if spin.day_hours != 0.0 => {
            let metres = offset_km.length() * system.size_scale * 1000.0;
            TAU * metres / spin.day_hours.abs()
        }
        _ => 0.0,
    }
}
