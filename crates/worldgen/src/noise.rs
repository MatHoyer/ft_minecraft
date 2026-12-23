//! Gradient noise: smooth randomness that is always the same for a given seed.

/// Mixes numbers into one that looks random.
pub fn hash(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for n in [x, y, z] {
        h = (h ^ n as u32).wrapping_mul(0xcc9e_2d51);
        h = (h ^ (h >> 15)).wrapping_mul(0x1b87_3593);
        h ^= h >> 13;
    }
    h
}

fn smooth(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Splits into a grid cell and a position in it. Done in f64: far from the
/// origin, f32 would lose the position.
fn cell(n: f64) -> (i32, f32) {
    let floor = n.floor();
    (floor as i32, (n - floor) as f32)
}

/// About -1 to 1. Zero on whole numbers.
pub fn noise2(seed: u32, x: f64, z: f64) -> f32 {
    let ((cx, x), (cz, z)) = (cell(x), cell(z));
    let corner = |dx: i32, dz: i32| {
        let (x, z) = (x - dx as f32, z - dz as f32);
        const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;
        match hash(seed, cx + dx, 0, cz + dz) >> 29 {
            0 => x,
            1 => -x,
            2 => z,
            3 => -z,
            4 => (x + z) * DIAGONAL,
            5 => (x - z) * DIAGONAL,
            6 => (z - x) * DIAGONAL,
            _ => (-x - z) * DIAGONAL,
        }
    };
    let (u, v) = (smooth(x), smooth(z));
    1.5 * mix(
        mix(corner(0, 0), corner(1, 0), u),
        mix(corner(0, 1), corner(1, 1), u),
        v,
    )
}

/// About -1 to 1. Zero on whole numbers.
pub fn noise3(seed: u32, x: f64, y: f64, z: f64) -> f32 {
    let ((cx, x), (cy, y), (cz, z)) = (cell(x), cell(y), cell(z));
    let corner = |dx: i32, dy: i32, dz: i32| {
        let (x, y, z) = (x - dx as f32, y - dy as f32, z - dz as f32);
        let h = hash(seed, cx + dx, cy + dy, cz + dz) >> 28;
        // The 12 directions from the center of a cube to its edges.
        let a = if h < 8 { x } else { y };
        let b = match h {
            0..4 => y,
            12 | 14 => x,
            _ => z,
        };
        (if h & 1 == 0 { a } else { -a }) + (if h & 2 == 0 { b } else { -b })
    };
    let (u, v, w) = (smooth(x), smooth(y), smooth(z));
    let layer = |dy| {
        mix(
            mix(corner(0, dy, 0), corner(1, dy, 0), u),
            mix(corner(0, dy, 1), corner(1, dy, 1), u),
            w,
        )
    };
    mix(layer(0), layer(1), v)
}

/// Adds smaller and smaller details. About -1 to 1.
pub fn fractal2(seed: u32, x: f64, z: f64, octaves: u32) -> f32 {
    let (mut sum, mut total) = (0.0, 0.0);
    let (mut size, mut scale) = (1.0, 1.0);
    for octave in 0..octaves {
        sum += size * noise2(seed.wrapping_add(octave * 7919), x * scale, z * scale);
        total += size;
        size *= 0.5;
        scale *= 2.03;
    }
    sum / total
}

/// 0 below `from`, 1 above `to`, smooth in between.
pub fn smoothstep(from: f32, to: f32, n: f32) -> f32 {
    let t = ((n - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_smooth_and_in_range_everywhere() {
        for start in [0.0, -300.0, 4_999_000.0] {
            let mut previous = None;
            let (mut low, mut high) = (0.0f32, 0.0f32);
            for i in 0..20_000 {
                let x = start + i as f64 * 0.01;
                for n in [noise2(1, x, 0.4), noise3(1, x, 0.3, 0.6)] {
                    assert!(n.abs() <= 1.3, "{n}");
                    low = low.min(n);
                    high = high.max(n);
                }
                let n = noise2(1, x, 0.4);
                assert!((n - previous.unwrap_or(n)).abs() < 0.06);
                previous = Some(n);
            }
            assert!(low < -0.5 && high > 0.5);
        }
    }
}
