//! A tile's vertices, and the triangles every tile shares.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::{Ground, SLOTS, TileId};

/// Quads along a tile's side.
pub const GRID: u32 = 64;

const SIDE: u32 = GRID + 1;
const PERIMETER: u32 = GRID * 4;

/// Vertices of a tile: its grid, then its skirt.
pub const VERTICES: u32 = SIDE * SIDE + PERIMETER;

/// How far a skirt hangs, in grid spacings.
const SKIRT: f64 = 2.0;

/// Biomes a vertex names, the strongest ones.
pub const NAMED: usize = 4;

/// A vertex as the GPU reads it.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Vertex {
    /// From the tile's centre, in the planet's frame.
    pub offset: [f32; 3],
    /// The way out of the ground, folded onto a square (octahedral), two
    /// signed 16-bit parts.
    pub normal: u32,
    /// The slots of its strongest biomes, a byte each. Of a ground that shows
    /// something else: see [`Shows`](crate::Shows).
    pub slots: [u8; NAMED],
    /// How much there is of each. Together 255, or 0 without a biome.
    pub weights: [u8; NAMED],
}

/// A tile ready to upload.
#[derive(Clone, Debug)]
pub struct TileMesh {
    /// What the offsets are from, in the planet's frame.
    pub centre: DVec3,
    /// Heights that none of its ground is below or above, finer ground than it
    /// shows included.
    pub range: [f64; 2],
    pub vertices: Vec<Vertex>,
}

fn pack(normal: DVec3) -> u32 {
    let n = normal / (normal.x.abs() + normal.y.abs() + normal.z.abs());
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    let (x, y) = if n.z < 0.0 {
        ((1.0 - n.y.abs()) * sign(n.x), (1.0 - n.x.abs()) * sign(n.y))
    } else {
        (n.x, n.y)
    };
    let part = |v: f64| u32::from((v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16);
    part(x) | part(y) << 16
}

/// The strongest of `biomes`, and how much of each: together 255, or 0 without
/// a biome.
pub fn strongest(biomes: &[f64; SLOTS]) -> ([u8; NAMED], [u8; NAMED]) {
    let mut named = [(0usize, 0.0f64); NAMED];
    for (slot, &share) in biomes.iter().enumerate() {
        if share <= named[NAMED - 1].1 {
            continue;
        }
        let at = named
            .iter()
            .position(|&(_, other)| share > other)
            .unwrap_or(NAMED - 1);
        named[at..].rotate_right(1);
        named[at] = (slot, share);
    }
    let total: f64 = named.iter().map(|(_, share)| share).sum();
    let mut weights = [0u8; NAMED];
    if total > 0.0 {
        for (weight, (_, share)) in weights.iter_mut().zip(named).skip(1) {
            *weight = (share / total * 255.0) as u8;
        }
        // What rounding leaves goes to the strongest.
        weights[0] = 255 - weights[1..].iter().sum::<u8>();
    }
    (named.map(|(slot, _)| slot as u8), weights)
}

/// The grid index of perimeter vertex `n`, walking the edge counter-clockwise
/// seen from outside.
fn rim(n: u32) -> u32 {
    let (side, step) = (n / GRID, n % GRID);
    let (x, y) = match side {
        0 => (step, 0),
        1 => (GRID, step),
        2 => (GRID - step, GRID),
        _ => (0, GRID - step),
    };
    y * SIDE + x
}

/// Places along a side that are worked out: the vertices, and one more past
/// each edge for the slopes there.
const ROW: usize = SIDE as usize + 2;

impl TileMesh {
    pub fn build(ground: &Ground, tile: TileId) -> Self {
        let radius = ground.radius();
        let spacing = radius * tile.span() / f64::from(GRID);
        let middle = tile.up([0.5, 0.5]);
        let corner = middle.distance(tile.up([0.0, 0.0]));
        let across = middle.distance(tile.up([1.0, 0.0]));
        // A little more, for the places past the edges.
        let patch = ground.near(middle, corner.max(across) * 1.1);

        let mut places = Vec::with_capacity(ROW * ROW);
        let mut samples = Vec::with_capacity(ROW * ROW);
        for y in 0..ROW {
            for x in 0..ROW {
                let up = tile.up([x, y].map(|v| (v as f64 - 1.0) / f64::from(GRID)));
                let sample = patch.sample(up, spacing);
                places.push(up * (radius + sample.height_m));
                samples.push(sample);
            }
        }
        let index = |x: u32, y: u32| (y as usize + 1) * ROW + x as usize + 1;
        let centre = places[index(GRID / 2, GRID / 2)];
        let vertex = |x: u32, y: u32, drop: f64| {
            let at = index(x, y);
            let along = places[at + 1] - places[at - 1];
            let up = places[at + ROW] - places[at - ROW];
            let way = tile.up([x, y].map(|v| f64::from(v) / f64::from(GRID)));
            let (slots, weights) = strongest(&patch.named(way, &samples[at]));
            let place = places[at];
            Vertex {
                offset: (place - centre - place.normalize() * drop)
                    .as_vec3()
                    .to_array(),
                normal: pack(along.cross(up).normalize()),
                slots,
                weights,
            }
        };
        let mut vertices = Vec::with_capacity(VERTICES as usize);
        for y in 0..SIDE {
            vertices.extend((0..SIDE).map(|x| vertex(x, y, 0.0)));
        }
        for n in 0..PERIMETER {
            let at = rim(n);
            vertices.push(vertex(at % SIDE, at / SIDE, spacing * SKIRT));
        }

        let heights = samples.iter().map(|sample| sample.height_m);
        let low = heights.clone().fold(f64::MAX, f64::min);
        let high = heights.fold(f64::MIN, f64::max);
        // Ground between the vertices, and detail that this tile is too coarse
        // for, is about as high as they are apart at most.
        let [lowest, highest] = ground.range();
        Self {
            centre,
            range: [(low - spacing).max(lowest), (high + spacing).min(highest)],
            vertices,
        }
    }

    pub fn offset(&self, index: u32) -> Vec3 {
        Vec3::from(self.vertices[index as usize].offset)
    }
}

/// The triangles of any tile, counter-clockwise seen from outside.
pub fn indices() -> Vec<u32> {
    let mut out = Vec::with_capacity(((GRID * GRID + PERIMETER) * 6) as usize);
    for y in 0..GRID {
        for x in 0..GRID {
            let a = y * SIDE + x;
            let (b, c, d) = (a + 1, a + SIDE + 1, a + SIDE);
            out.extend([a, b, c, a, c, d]);
        }
    }
    let below = SIDE * SIDE;
    for n in 0..PERIMETER {
        let next = (n + 1) % PERIMETER;
        let (p0, p1) = (rim(n), rim(next));
        let (s0, s1) = (below + n, below + next);
        out.extend([p0, s0, s1, p0, s1, p1]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Recipe, from_text};

    fn smooth(radius: f64) -> Ground {
        Ground::new(&Recipe::bare(), radius, None)
    }

    fn hilly(radius: f64) -> Ground {
        let text = include_str!("../starts/temperate.planet");
        Ground::new(&from_text(text).expect("reads").recipe, radius, None)
    }

    fn unpack(normal: u32) -> DVec3 {
        let part = |v: u32| f64::from(v as u16 as i16) / 32767.0;
        let (x, y) = (part(normal), part(normal >> 16));
        let z = 1.0 - x.abs() - y.abs();
        let t = (-z).max(0.0);
        let toward = |v: f64| if v >= 0.0 { v - t } else { v + t };
        DVec3::new(toward(x), toward(y), z).normalize()
    }

    #[test]
    fn normals_come_back() {
        for i in 0..1000 {
            let t = f64::from(i);
            let way = DVec3::new((t * 0.7).sin(), (t * 1.3).cos(), (t * 0.37).sin()).normalize();
            assert!(unpack(pack(way)).distance(way) < 1.0e-4, "{way}");
        }
    }

    #[test]
    fn the_strongest_biomes_are_named_and_add_up() {
        let mut biomes = [0.0; SLOTS];
        for (slot, share) in [(3, 0.1), (31, 0.4), (7, 0.05), (9, 0.3), (12, 0.15)] {
            biomes[slot] = share;
        }
        let (slots, weights) = strongest(&biomes);
        assert_eq!(slots, [31, 9, 12, 3]);
        assert_eq!(weights.iter().map(|&w| u32::from(w)).sum::<u32>(), 255);
        assert_eq!(strongest(&[0.0; SLOTS]).1, [0; NAMED]);
    }

    #[test]
    fn a_smooth_planet_is_a_ball() {
        let mesh = TileMesh::build(&smooth(1000.0), TileId::root(3));
        for (i, vertex) in mesh.vertices[..(SIDE * SIDE) as usize].iter().enumerate() {
            let place = mesh.centre + mesh.offset(i as u32).as_dvec3();
            assert!((place.length() - 1000.0).abs() < 1.0e-3);
            assert!(unpack(vertex.normal).distance(place / 1000.0) < 1.0e-3);
        }
    }

    /// What a tile says of its heights holds for the tiles inside it, which is
    /// what decides whether they are drawn at all.
    #[test]
    fn a_tiles_heights_hold_its_childrens() {
        let ground = hilly(1_200_000.0);
        let mut tile = TileId::root(2);
        for step in 0..14 {
            let ours = TileMesh::build(&ground, tile).range;
            for child in tile.children() {
                let mesh = TileMesh::build(&ground, child);
                for i in 0..SIDE * SIDE {
                    let place = mesh.centre + mesh.offset(i).as_dvec3();
                    let height = place.length() - ground.radius();
                    assert!(
                        height >= ours[0] - 0.01 && height <= ours[1] + 0.01,
                        "{height} is outside {ours:?} of {tile:?}"
                    );
                }
            }
            tile = tile.children()[step % 4];
        }
    }

    #[test]
    fn surface_triangles_face_out_on_every_face() {
        let indices = indices();
        for face in 0..6 {
            let tile = TileId::root(face).children()[1];
            let mesh = TileMesh::build(&smooth(1000.0), tile);
            for t in indices[..(GRID * GRID * 6) as usize].chunks(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.offset(i).as_dvec3());
                let out = mesh.centre + (a + b + c) / 3.0;
                assert!((b - a).cross(c - a).dot(out) > 0.0);
            }
        }
    }

    #[test]
    fn skirt_triangles_face_away_from_the_tile() {
        let tile = TileId::root(2).children()[0].children()[3];
        let mesh = TileMesh::build(&smooth(1000.0), tile);
        for t in indices()[(GRID * GRID * 6) as usize..].chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.offset(i).as_dvec3());
            let away = (a + b + c) / 3.0;
            assert!((b - a).cross(c - a).dot(away) > 0.0);
        }
    }

    #[test]
    fn neighbours_share_their_edge_vertices_at_earth_size() {
        let ground = hilly(6_371_000.0);
        let left = TileId {
            face: 0,
            level: 18,
            x: 1000,
            y: 77,
        };
        let right = TileId { x: 1001, ..left };
        let (a, b) = (
            TileMesh::build(&ground, left),
            TileMesh::build(&ground, right),
        );
        for y in 0..SIDE {
            let ours = a.centre + a.offset(y * SIDE + GRID).as_dvec3();
            let theirs = b.centre + b.offset(y * SIDE).as_dvec3();
            assert!(ours.distance(theirs) < 1.0e-4, "{}", ours.distance(theirs));
        }
    }
}
