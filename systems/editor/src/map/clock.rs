//! Time on the map: which moment is shown, and whether it goes on by itself.
//!
//! The moment is not part of the system. It changes no file and makes no step to
//! undo. Levels that show the same file follow it, so the clock itself is where both
//! find it: [`cosmos_system_component::viewing`].

use super::Map;
use cosmos_system::viewing::ViewClock;
use cosmos_system_component::viewing;
use std::path::PathBuf;

/// The time bar of one system file.
pub struct Clock {
    file: PathBuf,
}

impl Clock {
    pub(super) fn new(file: PathBuf) -> Self {
        Self { file }
    }

    fn ask<T>(&self, ask: impl FnOnce(&mut ViewClock) -> T) -> T {
        viewing::clock(&self.file, ask)
    }

    /// Which way it runs: 1, -1 for back in time, or 0 for not at all.
    pub fn way(&self) -> i8 {
        self.ask(|clock| clock.way())
    }

    /// Days that go by in a second.
    pub fn speed(&self) -> f64 {
        self.ask(|clock| clock.speed())
    }

    pub fn set_speed(&self, days_a_second: f64) {
        self.ask(|clock| clock.set_speed(days_a_second));
    }

    /// Stands still while a body is held, so that it does not run away from the
    /// pointer.
    pub fn hold(&self, held: bool) {
        self.ask(|clock| clock.hold(held));
    }

    /// Whether levels show the bodies at this moment.
    pub fn is_in_levels(&self) -> bool {
        self.ask(|clock| clock.is_in_levels())
    }

    pub(super) fn days(&self) -> f64 {
        self.ask(|clock| clock.days())
    }
}

impl Map {
    /// The moment that is shown, in days after time zero.
    pub fn days(&self) -> f64 {
        self.chart.days()
    }

    /// Goes to a moment. The camera stays with the body it looks at.
    pub fn set_days(&mut self, days: f64) {
        self.clock.ask(|clock| clock.go_to(days));
        self.show_days(self.clock.days());
    }

    fn show_days(&mut self, days: f64) {
        if days != self.days() {
            self.chart.set_days(&self.system, days);
            self.revision += 1;
        }
    }

    /// Lets time run on, back, or not at all.
    pub fn play(&mut self, way: i8) {
        self.clock.ask(|clock| clock.play(way));
    }

    /// Stops at time zero. Levels show their own places again.
    pub fn go_back(&mut self) {
        self.clock.ask(ViewClock::go_back);
        self.show_days(0.0);
    }

    /// Moves time on. `true` while it runs, and once more after a level stopped it, so
    /// that the time bar shows that.
    pub(super) fn run_clock(&mut self) -> bool {
        let (days, runs) = viewing::look(&self.clock.file);
        self.show_days(days);
        std::mem::replace(&mut self.ran, runs) || runs
    }
}
