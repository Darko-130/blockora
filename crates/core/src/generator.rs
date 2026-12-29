//! Zufallswelt aus Seed und wenigen Reglern.

use crate::noise::{fbm, ridged, smoothstep};
use crate::terrain::Terrain;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeneratorParams {
    pub seed: u32,
    /// Höhe und Dichte der Berge, 0..1.
    pub mountains: f32,
    /// Wasseranteil, 0..1 (1 = 85 % der Fläche).
    pub water: f32,
    /// Feine Details, 0..1.
    pub roughness: f32,
    /// Land zum Rand hin im Meer enden lassen.
    pub island: bool,
}

impl Default for GeneratorParams {
    fn default() -> Self {
        Self { seed: 1, mountains: 0.5, water: 0.35, roughness: 0.4, island: true }
    }
}

/// Erzeugt die Höhen. Der Wasserspiegel liegt immer bei Y = 0; bei `water` = 0
/// liegt das gesamte Land darüber.
pub fn generate(cells: usize, p: &GeneratorParams) -> Terrain {
    let mut t = Terrain::new(cells, 0.0);
    let half = t.half();
    let scale = 1.0 / 420.0;
    let gain = 0.36 + 0.2 * p.roughness;
    let s = p.seed.wrapping_mul(7919);
    let row = t.verts();
    t.heights.par_chunks_mut(row).enumerate().for_each(|(z, line)| {
        for (x, h) in line.iter_mut().enumerate() {
            let (wx, wz) = (x as f32 - half, z as f32 - half);
            let (u, v) = (wx * scale, wz * scale);
            // Koordinaten leicht verzerren, damit Küsten und Kämme natürlicher wirken.
            let u2 = u + fbm(s ^ 11, u * 2.0, v * 2.0, 3, 0.5) * 0.18;
            let v2 = v + fbm(s ^ 12, u * 2.0, v * 2.0, 3, 0.5) * 0.18;
            let base = fbm(s, u2, v2, 7, gain) * 38.0;
            let mask = smoothstep(
                0.35 - p.mountains * 0.6,
                0.9 - p.mountains * 0.5,
                fbm(s ^ 21, u * 0.9, v * 0.9, 2, 0.5) + 0.35,
            );
            let peaks = ridged(s ^ 31, u2 * 1.8, v2 * 1.8, 6, gain).powi(2);
            let mut y = base + peaks * mask * p.mountains * 210.0;
            if p.island {
                let e = (wx / half).hypot(wz / half);
                let land = 1.0 - smoothstep(0.55, 0.98, e);
                y = y * land + 22.0 * land - 30.0 * (1.0 - land);
            }
            *h = y;
        }
    });
    let mut sorted: Vec<f32> = t.heights.iter().copied().step_by(7).collect();
    let k = ((sorted.len() - 1) as f32 * p.water.clamp(0.0, 1.0) * 0.85) as usize;
    let (_, level, _) = sorted.select_nth_unstable_by(k, f32::total_cmp);
    let shift = if p.water > 0.0 { *level } else { *level - 1.0 };
    t.heights.par_iter_mut().for_each(|h| *h -= shift);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn below_zero(t: &Terrain) -> f32 {
        t.heights().iter().filter(|h| **h < 0.0).count() as f32 / t.heights().len() as f32
    }

    #[test]
    fn seed_reproduces_world() {
        let p = GeneratorParams::default();
        assert_eq!(generate(256, &p), generate(256, &p));
        assert_ne!(generate(256, &p), generate(256, &GeneratorParams { seed: 2, ..p }));
    }

    #[test]
    fn sliders_do_what_they_say() {
        let p = GeneratorParams { island: false, ..Default::default() };
        let with = |f: fn(&mut GeneratorParams)| {
            let mut q = p;
            f(&mut q);
            generate(512, &q)
        };
        assert!((below_zero(&with(|q| q.water = 0.5)) - 0.425).abs() < 0.02);
        assert_eq!(below_zero(&with(|q| q.water = 0.0)), 0.0);
        let relief = |t: Terrain| t.height_range().1 - t.height_range().0;
        assert!(relief(with(|q| q.mountains = 1.0)) > 1.5 * relief(with(|q| q.mountains = 0.0)));
        let detail = |t: &Terrain| -> f32 { t.heights().windows(2).map(|w| (w[0] - w[1]).abs()).sum() };
        assert!(detail(&with(|q| q.roughness = 1.0)) > 1.2 * detail(&with(|q| q.roughness = 0.0)));
    }

    #[test]
    fn island_is_surrounded_by_water() {
        let t = generate(512, &GeneratorParams::default());
        for i in 0..=512 {
            for (x, z) in [(i, 0), (0, i), (i, 512), (512, i)] {
                assert!(t.height(x, z) < 0.0);
            }
        }
    }
}
