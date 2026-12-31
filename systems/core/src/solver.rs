//! Who says where a body is on its orbit. There is one solver, and everything that
//! asks for a place goes through it: the map, the checks, the level and scripts, all
//! by way of [`System::state_beside_parent`] and what is built on that.
//!
//! The engine is to get orbits of its own (Pulsar-Native issue 3531). Whoever links
//! both can then hand its solver to [`choose`], and nothing else has to change.

use crate::clock::Moment;
use crate::orbit::State;
use crate::{Body, System};
use std::sync::OnceLock;

/// When a place is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Time {
    /// Days after time zero: for the map, and for what need not be exact for ever.
    Days(f64),
    /// A moment of the system's clock, exact after any time.
    Moment(Moment),
}

/// Knows where bodies are. The answer may depend on nothing but the system, the body
/// and the time, or bodies would jump.
pub trait Solver: Send + Sync {
    /// Place and speed beside its parent of a `body` that has an orbit. What stands on
    /// the ground, or is held by the clock, is dealt with by whoever asks.
    fn state(&self, system: &System, body: &Body, time: Time) -> State;
}

/// The solver of Cosmos: every body on an ellipse of its own ([`crate::orbit`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Ellipses;

impl Solver for Ellipses {
    fn state(&self, system: &System, body: &Body, time: Time) -> State {
        let Some(orbit) = &body.orbit else {
            return State::default();
        };
        let round = system.orbit_time_days(body);
        match time {
            Time::Days(days) => orbit.state_at(round, days),
            Time::Moment(moment) => orbit.state_at_moment(round, moment),
        }
    }
}

static CHOSEN: OnceLock<&'static dyn Solver> = OnceLock::new();

/// Lets `solver` answer from now on. Only once, and before the first question: bodies
/// would jump otherwise. `false`: there is a solver already.
pub fn choose(solver: &'static dyn Solver) -> bool {
    CHOSEN.set(solver).is_ok()
}

pub(crate) fn chosen() -> &'static dyn Solver {
    *CHOSEN.get_or_init(|| &Ellipses)
}
