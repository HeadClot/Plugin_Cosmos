//! Noise that gives the same digits on every platform: whole-number hashing
//! and basic arithmetic only. It belongs to the generator version: a change
//! here moves the ground of finished planets.

use glam::DVec3;

/// Mixes a number so that close ones give unrelated results (SplitMix64's
/// last step).
pub(crate) fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// FNV-1a.
pub(crate) fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// A number from 0 up to 1 from the top bits of `bits`.
pub(crate) fn unit(bits: u64) -> f64 {
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

/// 0 at `from`, 1 at `to`, and smooth between.
pub(crate) fn smooth(from: f64, to: f64, at: f64) -> f64 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One noise: a seed and a name give it, so that adding another never changes
/// it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Noise {
    seed: u64,
}

const AXES: [u64; 3] = [
    0x9E37_79B9_7F4A_7C15,
    0xC2B2_AE3D_27D4_EB4F,
    0x1656_67B1_9E37_79F9,
];

/// The twelve edges of a cube, four of them twice. A table, because the choice
/// is random and a branch on it would be guessed wrong most of the time.
const SLOPES: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
];

/// How far from the axes' planes each octave starts, so that their zeros do
/// not line up.
const STEP: DVec3 = DVec3::new(0.618_033_988_75, 0.754_877_666_25, 0.569_840_290_99);

impl Noise {
    pub fn new(seed: u64, name: &str) -> Self {
        Self {
            seed: mix(seed ^ hash(name.as_bytes())),
        }
    }

    fn corner(seed: u64, cell: [u64; 3]) -> u64 {
        let h = seed ^ cell[0] ^ cell[1].rotate_left(21) ^ cell[2].rotate_left(42);
        let h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        h ^ (h >> 32)
    }

    /// The cell `p` is in and the place inside it.
    fn cell(p: DVec3) -> ([i64; 3], DVec3) {
        let floor = p.floor();
        (floor.to_array().map(|v| v as i64), p - floor)
    }

    /// Gradient noise, about -1 to 1, with features about 1 apart.
    pub fn at(&self, octave: u32, p: DVec3) -> f64 {
        let seed = mix(self.seed.wrapping_add(u64::from(octave) + 1));
        let (cell, f) = Self::cell(p + STEP * f64::from(octave + 1));
        let axis = |i: usize, d: i64| (cell[i].wrapping_add(d) as u64).wrapping_mul(AXES[i]);
        let (x, y, z) = (
            [axis(0, 0), axis(0, 1)],
            [axis(1, 0), axis(1, 1)],
            [axis(2, 0), axis(2, 1)],
        );
        let slope = |i: usize, j: usize, k: usize| {
            let slope = SLOPES[(Self::corner(seed, [x[i], y[j], z[k]]) >> 60) as usize];
            let (a, b, c) = (f.x - i as f64, f.y - j as f64, f.z - k as f64);
            a * slope[0] + b * slope[1] + c * slope[2]
        };
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v, w) = (fade(f.x), fade(f.y), fade(f.z));
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let row = |j, k| mix(slope(0, j, k), slope(1, j, k), u);
        let sheet = |k| mix(row(0, k), row(1, k), v);
        mix(sheet(0), sheet(1), w)
    }

    /// `octaves` of noise, each half the size and strength of the one before,
    /// about -1 to 1.
    pub fn sum(&self, octaves: u32, mut p: DVec3) -> f64 {
        let (mut total, mut strength) = (0.0, 0.5);
        for octave in 0..octaves {
            total += self.at(octave, p) * strength;
            p *= 2.0;
            strength *= 0.5;
        }
        total * 1.4
    }

    /// The cell of `p`: a place in it, `p`'s distance from that place, and
    /// random bits of its own.
    pub fn dot(&self, octave: u32, p: DVec3) -> (f64, u64) {
        let seed = mix(self.seed.wrapping_add(u64::from(octave) + 1));
        let (cell, f) = Self::cell(p + STEP * f64::from(octave + 1));
        let cell: [u64; 3] = std::array::from_fn(|i| (cell[i] as u64).wrapping_mul(AXES[i]));
        let bits = mix(Self::corner(seed, cell));
        // In its middle third, so that what is round it stays in the cell.
        let part = |shift: u32| 0.35 + 0.3 * ((bits >> shift) & 0xFFFF) as f64 / 65536.0;
        (
            f.distance(DVec3::new(part(0), part(16), part(32))),
            mix(bits),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_in_range_and_has_no_steps() {
        let noise = Noise::new(5, "test");
        let (mut low, mut high) = (0.0f64, 0.0f64);
        for i in 0..200_000 {
            let t = f64::from(i);
            let p = DVec3::new(t * 0.013, t * -0.007, t * 0.021);
            let value = noise.at(3, p);
            low = low.min(value);
            high = high.max(value);
            let next = noise.at(3, p + DVec3::splat(1.0e-6));
            assert!((next - value).abs() < 1.0e-5, "a step at {p}");
        }
        assert!(
            (-1.1..-0.6).contains(&low) && (0.6..1.1).contains(&high),
            "{low} {high}"
        );
    }

    #[test]
    fn names_and_seeds_give_other_noise() {
        let p = DVec3::new(0.3, 7.7, -2.4);
        let values = [(1, "a"), (1, "b"), (2, "a")].map(|(s, n)| Noise::new(s, n).at(0, p));
        assert!(values[0] != values[1] && values[0] != values[2]);
    }
}
