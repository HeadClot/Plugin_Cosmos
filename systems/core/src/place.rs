//! Where bodies are, seen from the middle of the system or from another body.

use crate::clock::Now;
use crate::orbit::State;
use crate::{Body, BodyId, Orbit, System};
use glam::DVec3;

impl System {
    /// Place and speed of `body` beside its parent, `days` after time zero.
    pub fn state_beside_parent(&self, body: &Body, days: f64) -> State {
        self.beside_parent(body, |orbit, round| orbit.state_at(round, days))
    }

    /// The same at a moment of the system's clock. One that is held has no speed.
    /// Speeds are for real time: a faster clock makes them that much faster.
    pub fn state_beside_parent_now(&self, body: &Body, now: &Now) -> State {
        let mut state = self.beside_parent(body, |orbit, round| {
            orbit.state_at_moment(round, now.of(&body.id))
        });
        if now.is_held(&body.id) {
            state.velocity_km_s = DVec3::ZERO;
        }
        state
    }

    fn beside_parent(&self, body: &Body, on_orbit: impl Fn(&Orbit, f64) -> State) -> State {
        // On the ground: where it is on a planet that has not turned.
        if let Some(place) = self.ground_offset_km(body) {
            return State {
                position_km: place,
                velocity_km_s: DVec3::ZERO,
            };
        }
        match &body.orbit {
            Some(orbit) => on_orbit(orbit, self.orbit_time_days(body)),
            None => State::default(),
        }
    }

    /// Place and speed of `of` seen from `from`, `days` after time zero. `None`
    /// when either is not in the system.
    ///
    /// Only the orbits below the first parent they share are added up. A moon
    /// seen from its planet keeps every digit, however far out the planet is.
    pub fn state_seen_from(&self, of: &BodyId, from: &BodyId, days: f64) -> Option<State> {
        self.seen_from(of, from, |body| self.state_beside_parent(body, days))
    }

    /// The same at a moment of the system's clock.
    pub fn state_seen_from_now(&self, of: &BodyId, from: &BodyId, now: &Now) -> Option<State> {
        self.seen_from(of, from, |body| self.state_beside_parent_now(body, now))
    }

    fn seen_from(
        &self,
        of: &BodyId,
        from: &BodyId,
        beside_parent: impl Fn(&Body) -> State,
    ) -> Option<State> {
        let up = self.with_ancestors(of)?;
        let down = self.with_ancestors(from)?;
        let shared = up.iter().find(|a| down.iter().any(|b| a.id == b.id));
        let add = |chain: &[&Body]| {
            chain
                .iter()
                .take_while(|body| shared.is_none_or(|stop| stop.id != body.id))
                .map(|body| beside_parent(body))
                .fold(State::default(), |sum, next| State {
                    position_km: sum.position_km + next.position_km,
                    velocity_km_s: sum.velocity_km_s + next.velocity_km_s,
                })
        };
        let (of, from) = (add(&up), add(&down));
        Some(State {
            position_km: of.position_km - from.position_km,
            velocity_km_s: of.velocity_km_s - from.velocity_km_s,
        })
    }

    /// Place and speed of `id` from the middle of the system.
    pub fn state(&self, id: &BodyId, days: f64) -> Option<State> {
        let root = self.with_ancestors(id)?.last()?.id.clone();
        self.state_seen_from(id, &root, days)
    }

    /// The same at a moment of the system's clock.
    pub fn state_now(&self, id: &BodyId, now: &Now) -> Option<State> {
        let root = self.with_ancestors(id)?.last()?.id.clone();
        self.state_seen_from_now(id, &root, now)
    }

    /// Where `id` is, from the middle of the system.
    pub fn position_km(&self, id: &BodyId, days: f64) -> Option<DVec3> {
        self.state(id, days).map(|state| state.position_km)
    }

    /// The distance between two bodies.
    pub fn distance_km(&self, one: &BodyId, other: &BodyId, days: f64) -> Option<f64> {
        let seen = self.state_seen_from(one, other, days)?;
        Some(seen.position_km.length())
    }

    /// `id` and every parent above it, nearest first.
    fn with_ancestors(&self, id: &BodyId) -> Option<Vec<&Body>> {
        let mut chain = vec![self.body(id)?];
        chain.extend(self.ancestors(id));
        Some(chain)
    }
}
