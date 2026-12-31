//! Which tiles a view draws.

use glam::{DVec3, DVec4};

use crate::{TileBounds, TileId, finest_level};

/// A node splits when the camera is nearer than this many of its sides.
pub const SPLIT: f64 = 2.5;
/// [`SPLIT`] for a planet that is being changed: about a quarter of the tiles.
pub const COARSE_SPLIT: f64 = 1.25;

/// What the view sees from, in the planet's frame.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: DVec3,
    /// Planes `n·p + w >= 0` inside, `n` of unit length; a zero plane passes
    /// everything.
    pub frustum: [DVec4; 6],
    /// How many of its sides away a node splits, such as [`SPLIT`].
    pub split: f64,
}

/// The planet as [`select`] needs to know it.
#[derive(Clone, Copy, Debug)]
pub struct Globe {
    pub radius: f64,
    /// Heights that no ground is below or above.
    pub range: [f64; 2],
}

/// The tiles there are.
pub trait Tiles {
    /// The lowest and highest ground of `tile`, if it can be drawn now. Asking
    /// keeps it.
    fn ready(&mut self, tile: TileId) -> Option<[f64; 2]>;
}

/// What [`select`] found.
#[derive(Debug, Default)]
pub struct Selection {
    /// Tiles to draw.
    pub draw: Vec<TileId>,
    /// Tiles to build, with how much each is needed (more is sooner).
    pub wanted: Vec<(TileId, f64)>,
}

impl Selection {
    fn clear(&mut self) {
        self.draw.clear();
        self.wanted.clear();
    }
}

/// Whether the planet itself, or the view's edge, hides all of a tile.
fn hidden(view: &View, globe: &Globe, bounds: &TileBounds) -> bool {
    let outside = view
        .frustum
        .iter()
        .any(|plane| plane.truncate().dot(bounds.centre) + plane.w < -bounds.radius);
    if outside {
        return true;
    }
    // Only the ball under the lowest ground surely hides what is behind it.
    let radius = globe.radius + globe.range[0];
    let distance = view.eye.length();
    if distance <= radius || radius <= 0.0 {
        return false;
    }
    // The angle from under the eye to the horizon, how much farther the
    // highest ground shows over it, and what the tile reaches past its middle.
    let over = radius / (globe.radius + globe.range[1]);
    let horizon = (radius / distance).acos() + over.min(1.0).acos();
    let reach = 2.0 * (bounds.radius / (2.0 * radius)).min(1.0).asin();
    let away = (view.eye / distance).angle_between(bounds.centre);
    away > horizon + reach
}

/// How urgently a tile is needed: how large it looks.
fn need(view: &View, bounds: &TileBounds) -> f64 {
    bounds.edge / (view.eye.distance(bounds.centre) - bounds.radius).max(1.0)
}

/// The tiles of a planet for `view`. A node is drawn until every child in view
/// is ready, so there are no holes.
pub fn select(globe: &Globe, view: &View, tiles: &mut impl Tiles, out: &mut Selection) {
    out.clear();
    let finest = finest_level(globe.radius);
    for face in 0..6 {
        let root = TileId::root(face);
        if let Some(range) = tiles.ready(root) {
            visit(globe, finest, view, root, range, tiles, out);
        } else {
            out.wanted.push((root, f64::MAX));
        }
    }
}

/// `tile` is ready, and its ground is within `range`.
fn visit(
    globe: &Globe,
    finest: u8,
    view: &View,
    tile: TileId,
    range: [f64; 2],
    tiles: &mut impl Tiles,
    out: &mut Selection,
) {
    let bounds = tile.bounds(globe.radius, range);
    if hidden(view, globe, &bounds) {
        return;
    }
    let gap = view.eye.distance(bounds.centre) - bounds.radius;
    if tile.level >= finest || gap >= bounds.edge * view.split {
        out.draw.push(tile);
        return;
    }
    let mut all = true;
    let children = tile.children().map(|child| {
        // Its own heights are not known before it is there.
        let bounds = child.bounds(globe.radius, range);
        if hidden(view, globe, &bounds) {
            return None;
        }
        let ready = tiles.ready(child);
        if ready.is_none() {
            all = false;
            out.wanted.push((child, need(view, &bounds)));
        }
        ready.map(|range| (child, range))
    });
    if !all {
        out.draw.push(tile);
        return;
    }
    for (child, range) in children.into_iter().flatten() {
        visit(globe, finest, view, child, range, tiles, out);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const EARTH: f64 = 6_371_000.0;

    struct Every;

    impl Tiles for Every {
        fn ready(&mut self, _: TileId) -> Option<[f64; 2]> {
            Some([0.0; 2])
        }
    }

    struct Some_(HashSet<TileId>);

    impl Tiles for Some_ {
        fn ready(&mut self, tile: TileId) -> Option<[f64; 2]> {
            self.0.contains(&tile).then_some([0.0; 2])
        }
    }

    fn all_round(eye: DVec3) -> View {
        View {
            eye,
            frustum: [DVec4::ZERO; 6],
            split: SPLIT,
        }
    }

    fn selected(eye: DVec3, tiles: &mut impl Tiles) -> Selection {
        selected_at(SPLIT, eye, tiles)
    }

    fn selected_at(split: f64, eye: DVec3, tiles: &mut impl Tiles) -> Selection {
        let mut out = Selection::default();
        let globe = Globe {
            radius: EARTH,
            range: [0.0; 2],
        };
        let view = View {
            split,
            ..all_round(eye)
        };
        select(&globe, &view, tiles, &mut out);
        out
    }

    /// Standing on a mountain is as near to the ground as standing on a beach.
    #[test]
    fn it_reaches_the_finest_level_on_a_mountain_too() {
        struct Raised;
        impl Tiles for Raised {
            fn ready(&mut self, _: TileId) -> Option<[f64; 2]> {
                Some([5000.0; 2])
            }
        }
        let globe = Globe {
            radius: EARTH,
            range: [-3000.0, 6000.0],
        };
        let way = DVec3::new(0.3, 0.8, -0.2).normalize();
        let mut out = Selection::default();
        select(
            &globe,
            &all_round(way * (EARTH + 5002.0)),
            &mut Raised,
            &mut out,
        );
        assert!(out.draw.iter().any(|t| t.level == finest_level(EARTH)));
        // More than on a beach: from up here the horizon is far away. This is
        // all the way round, and a view shows about a quarter of it.
        assert!(out.draw.len() < 1500, "{}", out.draw.len());
    }

    /// Each tile takes time to build, and a hand does not wait.
    #[test]
    fn a_planet_that_is_dragged_has_far_fewer_tiles() {
        for height in [2.0, 40_000.0, 2_000_000.0] {
            let eye = DVec3::new(0.3, 0.8, -0.2).normalize() * (EARTH + height);
            let count = |split| selected_at(split, eye, &mut Every).draw.len();
            let (fine, coarse) = (count(SPLIT), count(COARSE_SPLIT));
            assert!(coarse * 2 < fine, "{coarse} of {fine} at {height}");
        }
    }

    #[test]
    fn from_far_away_the_faces_in_sight_are_the_planet() {
        let out = selected(DVec3::X * EARTH * 100.0, &mut Every);
        assert!(
            !out.draw.is_empty() && out.draw.len() <= 5,
            "{:?}",
            out.draw
        );
        assert!(out.draw.iter().all(|t| t.level == 0));
    }

    #[test]
    fn near_the_ground_it_reaches_the_finest_level_under_the_eye() {
        let way = DVec3::new(0.3, 0.8, -0.2).normalize();
        let out = selected(way * (EARTH + 2.0), &mut Every);
        let finest = finest_level(EARTH);
        assert!(out.draw.iter().any(|t| t.level == finest));
        assert!(out.draw.len() < 1000, "{}", out.draw.len());
    }

    /// Drawn tiles that touch are at most one level apart, also across the
    /// cube's edges.
    #[test]
    fn neighbours_differ_by_one_level_at_most() {
        neighbours_at(SPLIT);
    }

    #[test]
    fn neighbours_differ_by_one_level_while_dragged() {
        neighbours_at(COARSE_SPLIT);
    }

    fn neighbours_at(split: f64) {
        for way in [
            DVec3::new(0.3, 0.8, -0.2),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(1.0, 1.0, 1.0),
            DVec3::Z,
        ] {
            for height in [2.0, 500.0, 40_000.0, 2_000_000.0] {
                let eye = way.normalize() * (EARTH + height);
                let out = selected_at(split, eye, &mut Every);
                let drawn: HashSet<_> = out.draw.iter().copied().collect();
                let level_at = |up: DVec3| {
                    let at = pulsar_solids::round::OnFace::toward(up);
                    (0..=finest_level(EARTH)).find(|&level| {
                        let cells = f64::from(1u32 << level);
                        let cell = |a: f64| {
                            (((a + std::f64::consts::FRAC_PI_4) / std::f64::consts::FRAC_PI_2
                                * cells) as u32)
                                .min((1u32 << level) - 1)
                        };
                        drawn.contains(&TileId {
                            face: at.face,
                            level,
                            x: cell(at.angles[0]),
                            y: cell(at.angles[1]),
                        })
                    })
                };
                for tile in &out.draw {
                    // Just past the middle of each side.
                    for at in [[-0.01, 0.5], [1.01, 0.5], [0.5, -0.01], [0.5, 1.01]] {
                        if let Some(other) = level_at(tile.up(at)) {
                            assert!(
                                other.abs_diff(tile.level) <= 1,
                                "{tile:?} beside level {other} at height {height}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_node_is_drawn_until_its_children_are_ready() {
        let eye = DVec3::X * (EARTH + 2.0);
        let mut tiles = Some_((0..6).map(TileId::root).collect());
        let out = selected(eye, &mut tiles);
        assert!(out.draw.contains(&TileId::root(0)));
        assert!(
            TileId::root(0)
                .children()
                .iter()
                .any(|child| out.wanted.iter().any(|(t, _)| t == child))
        );
    }

    #[test]
    fn what_is_behind_the_planet_is_not_drawn() {
        let out = selected(DVec3::X * (EARTH + 2.0), &mut Every);
        assert!(out.draw.iter().all(|t| t.face != 1), "{:?}", out.draw);
    }
}
