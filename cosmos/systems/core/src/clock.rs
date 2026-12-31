//! What time it is in a solar system: a function of a few numbers and the time of
//! the game. Nothing is added up from frame to frame, so whoever gets these
//! numbers late has every body in the same place.
//!
//! Times are whole nanoseconds. Year 1,000 is as exact as day 1.

use crate::constants::SECONDS_PER_DAY;
use crate::BodyId;
use std::collections::BTreeMap;

const SECOND: f64 = 1e9;
/// Nothing goes faster, in times real time: far more than makes sense, and still
/// exact.
const FASTEST: f64 = (1u64 << 53) as f64;

/// The time of the game in nanoseconds, as the engine's `FrameTime` counts it. It
/// stands still while the game is paused.
pub type GameTime = i64;

/// A time in a solar system: nanoseconds after its time zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(pub i128);

impl Moment {
    /// What is not a number is time zero.
    pub fn from_days(days: f64) -> Self {
        Self(libm::round(days * SECONDS_PER_DAY * SECOND) as i128)
    }

    /// For people, and for what need not be exact for ever.
    pub fn days(self) -> f64 {
        self.0 as f64 / (SECONDS_PER_DAY * SECOND)
    }

    /// Which part of a round of `days` has gone by, from 0 up to 1. Whole rounds
    /// are taken out before anything is rounded.
    pub fn part_of(self, days: f64) -> f64 {
        let round = Self::from_days(days).0;
        if round <= 0 {
            return 0.0;
        }
        self.0.rem_euclid(round) as f64 / round as f64
    }

    fn plus(self, more: i128) -> Self {
        Self(self.0.saturating_add(more))
    }
}

/// A time that runs at its own speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// What it was at `started_at`.
    at_start: Moment,
    started_at: GameTime,
    speed: f64,
    runs: bool,
}

impl Default for Pace {
    /// Real time, from time zero.
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl Pace {
    /// `speed` is in times real time.
    pub fn new(speed: f64) -> Self {
        Self {
            at_start: Moment::default(),
            started_at: 0,
            speed: sane(speed),
            runs: true,
        }
    }

    pub fn at(&self, time: GameTime) -> Moment {
        if !self.runs {
            return self.at_start;
        }
        let passed = i128::from(time) - i128::from(self.started_at);
        self.at_start.plus(times(passed, self.speed))
    }

    /// In times real time, also while it stands still.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn runs(&self) -> bool {
        self.runs
    }

    /// Goes on from where it is at `time`, at another speed.
    pub fn set_speed(&mut self, time: GameTime, speed: f64) {
        let speed = sane(speed);
        if speed != self.speed {
            self.start_again(time);
            self.speed = speed;
        }
    }

    /// Stops, or goes on. The speed is remembered.
    pub fn set_running(&mut self, time: GameTime, runs: bool) {
        if runs != self.runs {
            self.start_again(time);
            self.runs = runs;
        }
    }

    fn start_again(&mut self, time: GameTime) {
        (self.at_start, self.started_at) = (self.at(time), time);
    }
}

fn sane(speed: f64) -> f64 {
    if speed.is_nan() {
        0.0
    } else {
        speed.clamp(-FASTEST, FASTEST)
    }
}

/// `passed` times `speed` in whole numbers, rounded down. As a number with a point
/// it would lose nanoseconds after some months.
fn times(passed: i128, speed: f64) -> i128 {
    let bits = speed.abs().to_bits();
    let (power, digits) = ((bits >> 52) as i32, bits & ((1 << 52) - 1));
    if power == 0 {
        // Zero, or so slow that nothing would move in the age of the universe.
        return 0;
    }
    // The speed is `digits` halved `halvings` times.
    let digits = i128::from(digits | (1 << 52));
    let halvings = 1023 + 52 - power;
    let whole = passed * if speed < 0.0 { -digits } else { digits };
    match u32::try_from(halvings) {
        Ok(halvings) => whole >> halvings.min(127),
        Err(_) => whole << halvings.unsigned_abs(),
    }
}

/// How the time of one body differs from that of its system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Own {
    /// How long it stood still so far, in nanoseconds of the system.
    behind: i128,
    held_since: Option<Moment>,
}

/// The one clock of a solar system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    pub orbits: Pace,
    /// How bodies turn round themselves. Apart from the orbits, or a planet at one
    /// day a second would spin once a second.
    pub turning: Pace,
    own: BTreeMap<BodyId, Own>,
}

impl Clock {
    /// Stops one body on its orbit where it is at `time`, or lets it go on from
    /// there. What goes round it is not stopped.
    pub fn hold(&mut self, time: GameTime, body: &BodyId, held: bool) {
        let now = self.orbits.at(time);
        let own = self.own.entry(body.clone()).or_default();
        match (held, own.held_since) {
            (true, None) => own.held_since = Some(now),
            (false, Some(since)) => {
                own.behind = own.behind.saturating_add(now.0.saturating_sub(since.0));
                own.held_since = None;
            }
            _ => {}
        }
        if *own == Own::default() {
            self.own.remove(body);
        }
    }

    /// What time it is for the orbits of all bodies.
    pub fn at(&self, time: GameTime) -> Now<'_> {
        Now {
            moment: self.orbits.at(time),
            own: &self.own,
        }
    }
}

/// One moment of a system, with what is different for single bodies.
#[derive(Clone, Copy, Debug)]
pub struct Now<'a> {
    pub moment: Moment,
    own: &'a BTreeMap<BodyId, Own>,
}

impl Now<'_> {
    /// The moment for the orbit of `body`.
    pub fn of(&self, body: &BodyId) -> Moment {
        match self.own.get(body) {
            Some(own) => own
                .held_since
                .unwrap_or(self.moment)
                .plus(own.behind.saturating_neg()),
            None => self.moment,
        }
    }

    pub fn is_held(&self, body: &BodyId) -> bool {
        self.own
            .get(body)
            .is_some_and(|own| own.held_since.is_some())
    }
}

/// How fast time goes in a level, as designers set it there. `None`: it stands
/// still.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speeds {
    /// Days of the orbits in one second of the game.
    pub days: Option<f64>,
    /// Hours of the bodies' own days in one second of the game.
    pub turn_hours: Option<f64>,
}

/// The clock of a system in a level that is played. The level opens at time zero,
/// however long the game has run by then.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelClock {
    clock: Clock,
    began: GameTime,
    /// The time of the last step. Questions between two steps get this one, for
    /// the bodies in the level are still there.
    now: GameTime,
}

impl LevelClock {
    pub fn new(time: GameTime, speeds: Speeds) -> Self {
        let pace = |speed: Option<f64>, second: f64| Pace {
            started_at: time,
            runs: speed.is_some(),
            ..Pace::new(speed.unwrap_or(0.0) * second)
        };
        Self {
            clock: Clock {
                orbits: pace(speeds.days, SECONDS_PER_DAY),
                turning: pace(speeds.turn_hours, 3600.0),
                ..Clock::default()
            },
            began: time,
            now: time,
        }
    }

    /// It is `time` now. Another speed counts from the last step on.
    pub fn step(&mut self, time: GameTime, speeds: Speeds) {
        let last = self.now;
        let set = |pace: &mut Pace, speed: Option<f64>, second: f64| {
            if let Some(speed) = speed {
                pace.set_speed(last, speed * second);
            }
            pace.set_running(last, speed.is_some());
        };
        set(&mut self.clock.orbits, speeds.days, SECONDS_PER_DAY);
        set(&mut self.clock.turning, speeds.turn_hours, 3600.0);
        self.now = time;
    }

    /// It is `time` now, and nothing else changes: another machine decides about the
    /// speeds, or they are not known yet.
    pub fn wait(&mut self, time: GameTime) {
        self.now = time;
    }

    /// The numbers it follows from, as saved games keep them and as players hear them
    /// from the server. They change only when a speed does. No single body is held in
    /// a level yet, so nothing is said of one.
    pub fn numbers(&self) -> String {
        let pace = |pace: &Pace| {
            let (at, since) = (pace.at_start.0, pace.started_at);
            // The bits of the speed: as digits it might come back as another one.
            let speed = pace.speed.to_bits();
            format!("{at} {since} {speed:x} {}", u8::from(pace.runs))
        };
        let (orbits, turning) = (pace(&self.clock.orbits), pace(&self.clock.turning));
        format!("1 {} {orbits} {turning}", self.began)
    }

    /// The clock with these [`numbers`](Self::numbers) at `time`. `None`: they are of
    /// no clock.
    pub fn from_numbers(numbers: &str, time: GameTime) -> Option<Self> {
        fn pace<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<Pace> {
            Some(Pace {
                at_start: Moment(words.next()?.parse().ok()?),
                started_at: words.next()?.parse().ok()?,
                speed: sane(f64::from_bits(u64::from_str_radix(words.next()?, 16).ok()?)),
                runs: words.next()? == "1",
            })
        }
        let mut words = numbers.split(' ');
        if words.next()? != "1" {
            return None;
        }
        let began = words.next()?.parse().ok()?;
        let clock = Clock {
            orbits: pace(&mut words)?,
            turning: pace(&mut words)?,
            ..Clock::default()
        };
        words.next().is_none().then_some(Self {
            clock,
            began,
            now: time,
        })
    }

    /// What it will be `more` nanoseconds of the game later, at the speeds of now.
    pub fn ahead(&self, more: GameTime) -> Self {
        Self {
            now: self.now.saturating_add(more),
            ..self.clone()
        }
    }

    /// Days after time zero, for the orbits.
    pub fn days(&self) -> f64 {
        self.clock.orbits.at(self.now).days()
    }

    /// How many hours of their own days have gone by for bodies that turn.
    pub fn turn_hours(&self) -> f64 {
        self.clock.turning.at(self.now).days() * 24.0
    }

    /// Seconds of the game since the level opened, whatever the speeds are.
    pub fn seconds(&self) -> f64 {
        (i128::from(self.now) - i128::from(self.began)) as f64 / SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_text, Orbit, System};
    use glam::DVec3;

    const S: i64 = 1_000_000_000;
    const DAY: i128 = 86_400 * S as i128;

    fn halcyon() -> System {
        let text = include_str!("../../samples/halcyon.starsystem");
        from_text(text).unwrap().system
    }

    #[test]
    fn real_time_is_real_time() {
        assert_eq!(Pace::default().at(5 * S + 7), Moment(5 * S as i128 + 7));
        // As levels write it: days in a second.
        let pace = Pace::new(SECONDS_PER_DAY);
        assert_eq!(pace.at(3 * S), Moment(3 * DAY));
        assert_eq!(pace.at(3 * S).days(), 3.0);
        assert_eq!(Moment::from_days(2.5).days(), 2.5);
        assert_eq!(Pace::new(0.5).at(-3), Moment(-2));
        assert_eq!(Pace::new(-2.0).at(3), Moment(-6));
    }

    #[test]
    fn year_1000_is_as_exact_as_day_1() {
        let mut orbit = Orbit::circle(1.5e8, 77.0);
        orbit.roundness = 0.3;
        let year = 365.25;
        for part in [0.0, 1.0, 100.3, 364.9] {
            let first = Moment::from_days(part);
            let later = Moment(first.0 + 1_000 * Moment::from_days(year).0);
            let a = orbit.state_at_moment(year, first);
            assert_eq!(a, orbit.state_at_moment(year, later));
            // And it is the place that days give.
            let b = orbit.state_at(year, part);
            assert!(a.position_km.distance(b.position_km) < 1e-3, "{part}");
        }
        // One nanosecond more is one nanosecond more, after a game of 290 years.
        let long = 290 * 365 * 86_400 * S;
        let pace = Pace::new(1.0);
        assert_eq!(pace.at(long + 1).0 - pace.at(long).0, 1);
    }

    #[test]
    fn another_speed_goes_on_from_where_it_is() {
        let mut pace = Pace::new(1_000.0);
        let before = pace.at(7 * S);
        pace.set_speed(7 * S, 0.25);
        assert_eq!(pace.at(7 * S), before);
        assert_eq!(pace.at(11 * S).0 - before.0, i128::from(S));
        pace.set_running(11 * S, false);
        let stopped = pace.at(11 * S);
        assert_eq!((pace.at(99 * S), pace.speed()), (stopped, 0.25));
        pace.set_running(99 * S, true);
        assert_eq!(pace.at(103 * S).0 - stopped.0, i128::from(S));
        // The same again changes nothing, not even the numbers that are sent.
        let same = pace;
        pace.set_speed(200 * S, 0.25);
        pace.set_running(200 * S, true);
        assert_eq!(pace, same);
    }

    #[test]
    fn whoever_joins_late_sees_the_same() {
        let system = halcyon();
        let mut host = Clock {
            orbits: Pace::new(60.0),
            ..Clock::default()
        };
        // The host asked every frame, at odd steps; the other one never did.
        let mut time = 0;
        for frame in 0..5_000 {
            time += 16_666_667 + frame % 97;
            host.at(time);
        }
        host.orbits.set_speed(time, 3_600.0);
        let late = host.clone();
        for id in system.bodies.keys() {
            let there = |clock: &Clock| system.state_now(id, &clock.at(time + 77 * S));
            assert!(there(&host).is_some());
            assert_eq!(there(&host), there(&late));
        }
    }

    #[test]
    fn a_body_that_is_held_stops_and_goes_on_without_a_jump() {
        let system = halcyon();
        let moon = system.bodies.values().find(|it| {
            let parent = it.parent.as_ref().and_then(|id| system.body(id));
            parent.is_some_and(|it| it.parent.is_some()) && system.orbit_time_days(it) > 0.0
        });
        let moon = moon.unwrap();
        let planet = moon.parent.clone().unwrap();
        let mut clock = Clock {
            orbits: Pace::new(SECONDS_PER_DAY),
            ..Clock::default()
        };
        let beside = |clock: &Clock, time, id: &BodyId| {
            system.state_beside_parent_now(system.body(id).unwrap(), &clock.at(time))
        };
        let start = beside(&clock, 5 * S, &planet);
        assert!(start.velocity_km_s.length() > 0.0);
        clock.hold(5 * S, &planet, true);
        clock.hold(6 * S, &planet, true);
        let held = beside(&clock, 9 * S, &planet);
        assert_eq!(
            (held.position_km, held.velocity_km_s),
            (start.position_km, DVec3::ZERO)
        );
        // Its moon goes on round it.
        assert_ne!(
            beside(&clock, 9 * S, &moon.id),
            beside(&clock, 5 * S, &moon.id)
        );
        clock.hold(12 * S, &planet, false);
        assert_eq!(beside(&clock, 12 * S, &planet), start);
        // From now on it is seven days behind, also after a second stop.
        let free = Clock {
            orbits: Pace::new(SECONDS_PER_DAY),
            ..Clock::default()
        };
        assert_eq!(
            beside(&clock, 20 * S, &planet),
            beside(&free, 13 * S, &planet)
        );
        clock.hold(20 * S, &planet, true);
        clock.hold(23 * S, &planet, false);
        assert_eq!(
            beside(&clock, 30 * S, &planet),
            beside(&free, 20 * S, &planet)
        );
    }

    #[test]
    fn turning_does_not_follow_the_orbits() {
        let mut clock = Clock::default();
        clock.orbits.set_speed(0, 1.0e6);
        clock.orbits.set_running(S, false);
        assert_eq!(clock.turning.at(9 * S), Moment(9 * S as i128));
    }

    fn speeds(days: f64, turn_hours: f64) -> Speeds {
        Speeds {
            days: Some(days),
            turn_hours: Some(turn_hours),
        }
    }

    #[test]
    fn a_level_opens_at_time_zero_and_goes_as_fast_as_it_says() {
        // The game ran for an hour before, in a menu.
        let opened = 3_600 * S;
        let mut level = LevelClock::new(opened, speeds(1.0, 0.25));
        assert_eq!(
            (level.days(), level.turn_hours(), level.seconds()),
            (0.0, 0.0, 0.0)
        );
        level.step(opened + 8 * S, speeds(1.0, 0.25));
        assert_eq!((level.days(), level.seconds()), (8.0, 8.0));
        assert!((level.turn_hours() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn the_length_of_the_frames_does_not_matter() {
        let speeds = speeds(0.1, 0.01);
        let mut often = LevelClock::new(5, speeds);
        let mut time = 5;
        for frame in 0..100_000 {
            time += 16_666_667 + frame % 97;
            often.step(time, speeds);
        }
        let mut once = LevelClock::new(5, speeds);
        once.step(time, speeds);
        assert_eq!(often, once);
    }

    #[test]
    fn a_game_can_change_speeds_and_stop_time_without_a_jump() {
        let mut level = LevelClock::new(0, speeds(10.0, 1.0));
        level.step(4 * S, speeds(10.0, 1.0));
        // Set by a script after that step, so it counts from there.
        level.step(5 * S, speeds(2.0, 3.0));
        assert_eq!(level.days(), 42.0);
        assert!((level.turn_hours() - 7.0).abs() < 1e-12);
        level.step(9 * S, Speeds::default());
        assert_eq!((level.days(), level.seconds()), (42.0, 9.0));
        assert!((level.turn_hours() - 7.0).abs() < 1e-12);
        level.step(10 * S, speeds(2.0, 3.0));
        assert_eq!(level.days(), 44.0);
        assert!((level.turn_hours() - 10.0).abs() < 1e-12);
    }

    #[test]
    fn a_level_whose_planets_stand_still_can_start_them_later() {
        let mut level = LevelClock::new(7, Speeds::default());
        level.step(7 + 100 * S, Speeds::default());
        assert_eq!((level.days(), level.seconds()), (0.0, 100.0));
        level.step(7 + 101 * S, speeds(1.0, 0.0));
        assert_eq!(level.days(), 1.0);
    }

    #[test]
    fn a_clock_comes_back_from_its_numbers() {
        let mut level = LevelClock::new(3 * S, speeds(0.1, 1.0 / 3.0));
        let first = level.numbers();
        level.step(1_000 * S + 7, speeds(0.1, 1.0 / 3.0));
        assert_eq!(level.numbers(), first, "nothing to send while time goes by");
        level.step(1_001 * S, speeds(1_000.0, -0.7));
        level.step(9_000_000 * S, speeds(1_000.0, -0.7));
        level.step(9_000_001 * S, Speeds::default());
        level.step(9_000_002 * S, speeds(1_000.0, -0.7));
        assert_ne!(level.numbers(), first);
        let again = LevelClock::from_numbers(&level.numbers(), 9_000_002 * S);
        assert_eq!(again.as_ref(), Some(&level));
        // Whoever joins later has the same, and only waits.
        let mut late = LevelClock::from_numbers(&level.numbers(), 9_000_050 * S).unwrap();
        level.step(9_000_060 * S, speeds(1_000.0, -0.7));
        late.wait(9_000_060 * S);
        assert_eq!(late, level);
    }

    #[test]
    fn numbers_of_no_clock_are_refused() {
        let good = LevelClock::new(5, speeds(1.0, 1.0)).numbers();
        assert!(LevelClock::from_numbers(&good, 5).is_some());
        let (half, _) = good.rsplit_once(' ').unwrap();
        let other = good.replacen('1', "2", 1);
        for bad in [
            "",
            "1",
            half,
            &other,
            &format!("{good} 1"),
            "1 a b c d e f g h i",
        ] {
            assert_eq!(LevelClock::from_numbers(bad, 5), None, "{bad}");
        }
        // The largest there are do no harm.
        let huge = format!(
            "1 {0} {1} {0} {2:x} 1 0 0 0 0",
            i64::MIN,
            i128::MAX,
            u64::MAX
        );
        let huge = LevelClock::from_numbers(&huge, i64::MAX).unwrap();
        assert!(huge.days().is_finite() && huge.seconds().is_finite());
    }

    #[test]
    fn numbers_that_make_no_sense_do_no_harm() {
        for speed in [
            f64::NAN,
            f64::INFINITY,
            -f64::INFINITY,
            1e-320,
            1e-300,
            1e300,
            0.0,
        ] {
            let mut pace = Pace::new(speed);
            for time in [i64::MIN, -1, 0, 1, i64::MAX] {
                pace.at(time);
                pace.set_speed(time, -speed);
            }
        }
        assert_eq!(Pace::new(f64::NAN).at(S), Moment(0));
        let orbit = Orbit::circle(100.0, 30.0);
        for days in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-30] {
            let state = orbit.state_at_moment(days, Moment(5));
            assert!(state.position_km.is_finite() && state.velocity_km_s.is_finite());
        }
        assert_eq!(Moment::from_days(f64::NAN), Moment(0));
        assert_eq!(Moment(i128::MIN).part_of(1.0).floor(), 0.0);
    }

    #[test]
    fn a_look_ahead_is_what_the_next_step_brings() {
        let speeds = Speeds {
            days: Some(2.0),
            turn_hours: None,
        };
        let mut clock = LevelClock::new(5, speeds);
        clock.step(1_000_000_005, speeds);
        let ahead = clock.ahead(500_000_000);
        assert_eq!((clock.days(), ahead.days()), (2.0, 3.0));
        assert_eq!(ahead.turn_hours(), 0.0);
        clock.step(1_500_000_005, speeds);
        assert_eq!(clock.days(), ahead.days());
        assert_eq!(clock.seconds(), ahead.seconds());
    }
}
