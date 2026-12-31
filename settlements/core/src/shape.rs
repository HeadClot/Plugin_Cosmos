//! Flat shapes on the plan.

/// Metres from the middle: right, then forward.
pub type Point = [f64; 2];

pub(crate) fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn distance(a: Point, b: Point) -> f64 {
    let way = minus(a, b);
    libm::sqrt(dot(way, way))
}

/// The lowest and the highest corner of the box round them.
pub fn bounds(points: impl Iterator<Item = Point>) -> Option<[Point; 2]> {
    points.fold(None, |found: Option<[Point; 2]>, it| {
        let [low, high] = found.unwrap_or([it, it]);
        Some([
            [low[0].min(it[0]), low[1].min(it[1])],
            [high[0].max(it[0]), high[1].max(it[1])],
        ])
    })
}

/// The sides of an outline, with the one that closes it.
fn sides(outline: &[Point]) -> impl Iterator<Item = [Point; 2]> + '_ {
    let next = outline.iter().cycle().skip(1);
    outline.iter().zip(next).map(|(a, b)| [*a, *b])
}

/// In square metres, whichever way round it was drawn.
pub fn area(outline: &[Point]) -> f64 {
    let twice: f64 = sides(outline).map(|[a, b]| cross(a, b)).sum();
    twice.abs() / 2.0
}

pub fn contains(outline: &[Point], at: Point) -> bool {
    let crossed = sides(outline).filter(|[a, b]| {
        (a[1] > at[1]) != (b[1] > at[1])
            && at[0] < (b[0] - a[0]) * (at[1] - a[1]) / (b[1] - a[1]) + a[0]
    });
    crossed.count() % 2 == 1
}

/// Whether two sides that are not neighbours meet.
pub fn crosses_itself(outline: &[Point]) -> bool {
    // Two corners on one spot have no side between them.
    let sides: Vec<_> = sides(outline).filter(|[a, b]| a != b).collect();
    let last = sides.len().saturating_sub(1);
    sides.iter().enumerate().any(|(first, a)| {
        let others = sides.iter().enumerate().skip(first + 2);
        let mut others = others.filter(|(second, _)| !(first == 0 && *second == last));
        others.any(|(_, b)| meet(*a, *b))
    })
}

fn meet([a, b]: [Point; 2], [c, d]: [Point; 2]) -> bool {
    let side = |from, to, at| cross(minus(to, from), minus(at, from));
    let on = |from: Point, to: Point, at: Point| {
        side(from, to, at) == 0.0 && dot(minus(at, from), minus(at, to)) <= 0.0
    };
    let apart = |x: f64, y: f64| (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0);
    (apart(side(a, b, c), side(a, b, d)) && apart(side(c, d, a), side(c, d, b)))
        || on(a, b, c)
        || on(a, b, d)
        || on(c, d, a)
        || on(c, d, b)
}

/// The place on the line that is nearest to `at`.
pub fn nearest_on_line(at: Point, [a, b]: [Point; 2]) -> Point {
    let (way, to) = (minus(b, a), minus(at, a));
    let long = dot(way, way);
    let share = if long > 0.0 {
        (dot(to, way) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    [a[0] + way[0] * share, a[1] + way[1] * share]
}

fn from_point_to_line(at: Point, line: [Point; 2]) -> f64 {
    distance(at, nearest_on_line(at, line))
}

/// The shortest way between two lines, 0 where they meet.
pub fn between_lines(one: [Point; 2], two: [Point; 2]) -> f64 {
    if meet(one, two) {
        return 0.0;
    }
    let ends = [
        from_point_to_line(one[0], two),
        from_point_to_line(one[1], two),
        from_point_to_line(two[0], one),
        from_point_to_line(two[1], one),
    ];
    ends.into_iter().fold(f64::INFINITY, f64::min)
}

/// What a building covers of the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    /// In order round it.
    pub corners: [Point; 4],
}

impl Footprint {
    /// `turn` is in degrees to the right.
    pub fn new(at: Point, turn: f64, [width, depth]: [f64; 2]) -> Self {
        let (sin, cos) = libm::sincos(turn.to_radians());
        let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|[x, y]| {
            let (x, y) = (x * width, y * depth);
            [at[0] + x * cos + y * sin, at[1] - x * sin + y * cos]
        });
        Self { corners }
    }

    /// Whether they share ground. Side by side does not count.
    pub fn overlaps(&self, other: &Self) -> bool {
        // They are apart if there is a gap along one of their sides.
        let gap = |sides: &Self| {
            [0, 1].into_iter().any(|side| {
                let along = minus(sides.corners[side + 1], sides.corners[side]);
                let reach = |of: &Self| {
                    let all = of.corners.map(|corner| dot(corner, along));
                    let low = all.into_iter().fold(f64::INFINITY, f64::min);
                    [low, all.into_iter().fold(f64::NEG_INFINITY, f64::max)]
                };
                let ([a, b], [c, d]) = (reach(self), reach(other));
                // A hair, for what was placed side by side by numbers.
                let hair = 1.0e-6 * dot(along, along).max(1.0);
                b <= c + hair || d <= a + hair
            })
        };
        !gap(self) && !gap(other)
    }

    /// Whether all of it is inside an outline.
    pub fn is_within(&self, outline: &[Point]) -> bool {
        contains(outline, self.corners[0]) && !self.meets_sides(outline)
    }

    /// Whether any of it is inside an outline.
    pub fn touches(&self, outline: &[Point]) -> bool {
        contains(outline, self.corners[0])
            || outline
                .first()
                .is_some_and(|at| contains(&self.corners, *at))
            || self.meets_sides(outline)
    }

    fn meets_sides(&self, outline: &[Point]) -> bool {
        sides(outline).any(|theirs| sides(&self.corners).any(|ours| meet(ours, theirs)))
    }

    pub fn distance_to_line(&self, line: [Point; 2]) -> f64 {
        if contains(&self.corners, line[0]) {
            return 0.0;
        }
        let sides = sides(&self.corners).map(|side| between_lines(side, line));
        sides.fold(f64::INFINITY, f64::min)
    }

    pub fn distance(&self, other: &Self) -> f64 {
        if self.overlaps(other) {
            return 0.0;
        }
        let sides = sides(&other.corners).map(|side| self.distance_to_line(side));
        sides.fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Point; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];

    #[test]
    fn an_outline_has_an_area_and_an_inside() {
        assert_eq!(area(&SQUARE), 100.0);
        let mut back = SQUARE;
        back.reverse();
        assert_eq!(area(&back), 100.0);
        assert!(contains(&SQUARE, [5.0, 5.0]) && !contains(&SQUARE, [11.0, 5.0]));
        assert_eq!((area(&[]), contains(&[], [0.0, 0.0])), (0.0, false));
    }

    #[test]
    fn only_a_knot_crosses_itself() {
        assert!(!crosses_itself(&SQUARE));
        assert!(!crosses_itself(&SQUARE[..3]));
        let [a, b, c, d] = SQUARE;
        assert!(crosses_itself(&[a, c, b, d]));
        // Corners on one spot, also where the outline closes.
        assert!(!crosses_itself(&[a, b, b, b, c, d, a]));
        assert!(crosses_itself(&[a, c, c, b, d]));
        // A corner that touches another side.
        assert!(crosses_itself(&[a, b, c, [5.0, 0.0], d]));
    }

    #[test]
    fn a_footprint_is_inside_outside_or_between() {
        let on = |x: f64, side: f64| Footprint::new([x, 5.0], 0.0, [side, side]);
        assert!(on(5.0, 4.0).is_within(&SQUARE) && on(5.0, 4.0).touches(&SQUARE));
        assert!(!on(10.0, 4.0).is_within(&SQUARE) && on(10.0, 4.0).touches(&SQUARE));
        assert!(!on(20.0, 4.0).is_within(&SQUARE) && !on(20.0, 4.0).touches(&SQUARE));
        // Round all of it.
        assert!(!on(5.0, 40.0).is_within(&SQUARE) && on(5.0, 40.0).touches(&SQUARE));
    }

    #[test]
    fn footprints_turn_and_touch() {
        let one = Footprint::new([0.0, 0.0], 0.0, [10.0, 10.0]);
        let beside = Footprint::new([10.0, 0.0], 0.0, [10.0, 10.0]);
        assert!(!one.overlaps(&beside) && one.distance(&beside) < 1.0e-9);
        // Turned by 45 degrees its corner reaches in.
        let turned = Footprint::new([10.0, 0.0], 45.0, [10.0, 10.0]);
        assert!(one.overlaps(&turned));
        let far = Footprint::new([30.0, 0.0], 90.0, [20.0, 10.0]);
        assert!((one.distance(&far) - 20.0).abs() < 1.0e-9);
        // To the right: what was forward is now on the right.
        let long = Footprint::new([0.0, 0.0], 30.0, [0.0, 2.0]);
        assert!(long.corners[2][0] > 0.4 && long.corners[2][1] > 0.8);
        let inside = Footprint::new([0.0, 0.0], 0.0, [1.0, 1.0]);
        assert!(one.overlaps(&inside) && inside.distance(&one) == 0.0);
    }
}
