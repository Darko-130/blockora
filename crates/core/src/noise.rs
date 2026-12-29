//! Deterministisches Gradientenrauschen: gleicher Seed, gleiche Welt.

fn hash(seed: u32, x: i32, y: i32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [x as u32, y as u32] {
        h = (h ^ v).wrapping_mul(0x85eb_ca6b);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
    }
    h
}

fn gradient(seed: u32, x: i32, y: i32, dx: f32, dy: f32) -> f32 {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let (gx, gy) = match hash(seed, x, y) & 7 {
        0 => (1.0, 0.0),
        1 => (-1.0, 0.0),
        2 => (0.0, 1.0),
        3 => (0.0, -1.0),
        4 => (D, D),
        5 => (-D, D),
        6 => (D, -D),
        _ => (-D, -D),
    };
    gx * dx + gy * dy
}

/// Perlin-Rauschen, ungefähr im Bereich -1..1.
pub fn perlin(seed: u32, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (dx, dy) = (x - fx, y - fy);
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (fade(dx), fade(dy));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let a = lerp(gradient(seed, ix, iy, dx, dy), gradient(seed, ix + 1, iy, dx - 1.0, dy), u);
    let b = lerp(gradient(seed, ix, iy + 1, dx, dy - 1.0), gradient(seed, ix + 1, iy + 1, dx - 1.0, dy - 1.0), u);
    (lerp(a, b, v) * 1.5).clamp(-1.0, 1.0)
}

/// Fraktales Rauschen aus mehreren Oktaven, normiert auf etwa -1..1.
pub fn fbm(seed: u32, x: f32, y: f32, octaves: u32, gain: f32) -> f32 {
    let (mut sum, mut amp, mut total, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves {
        sum += perlin(seed.wrapping_add(o * 101), x * f, y * f) * amp;
        total += amp;
        amp *= gain;
        f *= 2.0;
    }
    if total > 0.0 { sum / total } else { 0.0 }
}

/// Gratrauschen für Bergkämme, Bereich 0..1.
pub fn ridged(seed: u32, x: f32, y: f32, octaves: u32, gain: f32) -> f32 {
    let (mut sum, mut amp, mut total, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves {
        let n = 1.0 - perlin(seed.wrapping_add(o * 57), x * f, y * f).abs();
        sum += n * n * amp;
        total += amp;
        amp *= gain;
        f *= 2.0;
    }
    if total > 0.0 { sum / total } else { 0.0 }
}

/// Weicher Übergang von 0 nach 1 zwischen `a` und `b`.
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-6 {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_bounded() {
        for i in 0..2000 {
            let (x, y) = (i as f32 * 0.37 - 300.0, i as f32 * 0.21 - 100.0);
            let n = fbm(7, x, y, 5, 0.5);
            assert_eq!(n, fbm(7, x, y, 5, 0.5));
            assert!((-1.0..=1.0).contains(&n));
            assert!((0.0..=1.0).contains(&ridged(7, x, y, 4, 0.5)));
        }
        assert_ne!(fbm(1, 0.3, 0.7, 3, 0.5), fbm(2, 0.3, 0.7, 3, 0.5));
    }
}
