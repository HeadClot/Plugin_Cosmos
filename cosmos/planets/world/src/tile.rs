//! Tiles and where they are.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use glam::DVec3;
use pulsar_solids::round::OnFace;

/// The deepest level any planet uses.
const DEEPEST: u8 = 24;

/// The vertex spacing the finest level comes down to, in metres.
const FINEST_SPACING: f64 = 0.7;

/// A node of a face's quadtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    /// 0 to 5, as [`OnFace::face`].
    pub face: u8,
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

/// Where a tile is: a ball around it, and how long its side is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileBounds {
    /// Halfway between its lowest and highest ground, at its middle.
    pub centre: DVec3,
    /// Metres from `centre` to its farthest point.
    pub radius: f64,
    /// Metres along its side.
    pub edge: f64,
}

impl TileId {
    pub fn root(face: u8) -> Self {
        Self {
            face,
            level: 0,
            x: 0,
            y: 0,
        }
    }

    pub fn children(self) -> [Self; 4] {
        let child = |dx, dy| Self {
            face: self.face,
            level: self.level + 1,
            x: self.x * 2 + dx,
            y: self.y * 2 + dy,
        };
        [child(0, 0), child(1, 0), child(0, 1), child(1, 1)]
    }

    /// The angle its side spans.
    pub fn span(self) -> f64 {
        FRAC_PI_2 / f64::from(1u32 << self.level)
    }

    /// The way out at a place in the tile, `at` running 0 to 1 along each side.
    pub fn up(self, at: [f64; 2]) -> DVec3 {
        let span = self.span();
        let angle = |cell: u32, at: f64| (f64::from(cell) + at) * span - FRAC_PI_4;
        OnFace {
            face: self.face,
            angles: [angle(self.x, at[0]), angle(self.y, at[1])],
        }
        .up()
    }

    /// Around ground that is between the heights `low` and `high`.
    pub fn bounds(self, radius: f64, [low, high]: [f64; 2]) -> TileBounds {
        let centre = self.up([0.5, 0.5]) * (radius + (low + high) * 0.5);
        let mut reach = 0.0f64;
        for at in [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
            [0.5, 0.0],
            [0.5, 1.0],
            [0.0, 0.5],
            [1.0, 0.5],
        ] {
            let up = self.up(at);
            for height in [low, high] {
                reach = reach.max(centre.distance(up * (radius + height)));
            }
        }
        TileBounds {
            centre,
            radius: reach,
            edge: radius * self.span(),
        }
    }
}

/// The level whose vertices are about 0.6 m apart on a planet of `radius`.
pub fn finest_level(radius: f64) -> u8 {
    let mut spacing = radius * FRAC_PI_2 / f64::from(crate::GRID);
    let mut level = 0;
    while spacing > FINEST_SPACING && level < DEEPEST {
        spacing *= 0.5;
        level += 1;
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_and_moon_come_down_to_their_documented_levels() {
        assert_eq!(finest_level(6_371_000.0), 18);
        assert_eq!(finest_level(1_737_000.0), 16);
    }

    #[test]
    fn a_tiles_children_cover_it() {
        let tile = TileId {
            face: 3,
            level: 4,
            x: 5,
            y: 9,
        };
        let [first, second, third, fourth] = tile.children();
        let same = |a: DVec3, b: DVec3| assert!(a.distance(b) < 1.0e-12, "{a} {b}");
        same(first.up([0.0, 0.0]), tile.up([0.0, 0.0]));
        same(second.up([1.0, 0.0]), tile.up([1.0, 0.0]));
        same(third.up([0.0, 1.0]), tile.up([0.0, 1.0]));
        same(fourth.up([1.0, 1.0]), tile.up([1.0, 1.0]));
        same(first.up([1.0, 1.0]), tile.up([0.5, 0.5]));
    }

    #[test]
    fn bounds_hold_the_whole_tile() {
        for tile in [TileId::root(0), TileId::root(5).children()[2]] {
            let bounds = tile.bounds(1000.0, [-40.0, 90.0]);
            for i in 0..=16 {
                for j in 0..=16 {
                    let at = [f64::from(i) / 16.0, f64::from(j) / 16.0];
                    for height in [-40.0, 0.0, 90.0] {
                        let point = tile.up(at) * (1000.0 + height);
                        assert!(bounds.centre.distance(point) <= bounds.radius + 1.0e-9);
                    }
                }
            }
        }
    }
}
