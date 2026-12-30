//! Pinsel: verändern das Terrain rund um den Mauszeiger.

use crate::noise::{fbm, smoothstep};
use crate::terrain::{GridRect, Terrain};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrushKind {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Noise,
    CutHole,
    FillHole,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brush {
    pub kind: BrushKind,
    /// Radius in Metern.
    pub radius: f32,
    /// 0..1
    pub strength: f32,
    /// Anteil des weichen Rands am Radius, 0..1.
    pub softness: f32,
    /// Zielhöhe für „Einebnen“.
    pub target: f32,
    pub seed: u32,
}

/// Gewicht 0..1 abhängig vom Abstand zur Pinselmitte.
pub fn falloff(distance: f32, radius: f32, softness: f32) -> f32 {
    let inner = radius * (1.0 - softness.clamp(0.0, 1.0));
    1.0 - smoothstep(inner, radius.max(inner + 1e-3), distance)
}

impl Brush {
    /// Hebe-Geschwindigkeit in Metern pro Sekunde, fein dosierbar im unteren Bereich.
    pub fn rate(&self) -> f32 {
        let s = self.strength.clamp(0.0, 1.0);
        0.5 + s * s * 40.0
    }

    /// Bereich, den [`Brush::stroke`] verändern wird.
    pub fn affected(&self, t: &Terrain, from: Vec2, to: Vec2) -> Option<GridRect> {
        let r = Vec2::splat(self.radius + 1.0);
        t.rect_between(from.min(to) - r, from.max(to) + r)
    }

    /// Zieht den Pinsel von `from` nach `to`. `dt` ist die vergangene Zeit in
    /// Sekunden; sie verteilt sich auf den Weg, sodass schnelle Bewegungen
    /// keine Lücken lassen.
    pub fn stroke(&self, t: &mut Terrain, from: Vec2, to: Vec2, dt: f32) {
        let spacing = (self.radius * 0.25).max(0.5);
        let steps = ((from.distance(to) / spacing).ceil() as usize).clamp(1, 64);
        for i in 1..=steps {
            let c = from.lerp(to, i as f32 / steps as f32);
            self.dab(t, c, dt / steps as f32);
        }
    }

    /// Führt den Pinsel einmal gleichmäßig entlang der Punkte. `amount` ist die
    /// Höhenänderung in Metern bei Heben, Senken und Rauschen.
    pub fn along(&self, t: &mut Terrain, points: &[Vec2], amount: f32) {
        let Some(first) = points.first() else {
            return;
        };
        let legs = || {
            let single = (points.len() == 1).then_some((*first, *first));
            points.windows(2).map(|w| (w[0], w[1])).chain(single)
        };
        if matches!(self.kind, BrushKind::Smooth | BrushKind::CutHole | BrushKind::FillHole) {
            let step = (self.radius * 0.25).max(0.5);
            for (a, b) in legs() {
                let n = ((a.distance(b) / step).ceil() as usize).max(1);
                for i in 0..=n {
                    self.dab(t, a.lerp(b, i as f32 / n as f32), 0.2);
                }
            }
            return;
        }
        let (lo, hi) = points.iter().fold((*first, *first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let Some(r) = self.affected(t, lo, hi) else {
            return;
        };
        let half = t.half();
        for z in r.z0..=r.z1 {
            for x in r.x0..=r.x1 {
                let p = Vec2::new(x as f32 - half, z as f32 - half);
                let distance = legs().map(|(a, b)| {
                    let ab = b - a;
                    let k = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                    p.distance(a + ab * k)
                });
                let w = falloff(distance.fold(f32::INFINITY, f32::min), self.radius, self.softness);
                if w <= 0.0 {
                    continue;
                }
                let h = t.height(x, z);
                let new = match self.kind {
                    BrushKind::Raise => h + amount * w,
                    BrushKind::Lower => h - amount * w,
                    BrushKind::Flatten => h + (self.target - h) * w,
                    _ => h + fbm(self.seed, p.x / 14.0, p.y / 14.0, 4, 0.55) * amount * w,
                };
                t.set_height(x, z, new);
            }
        }
    }

    fn dab(&self, t: &mut Terrain, c: Vec2, dt: f32) {
        if matches!(self.kind, BrushKind::CutHole | BrushKind::FillHole) {
            return self.dab_hole(t, c);
        }
        let Some(r) = t.rect_around(c, self.radius) else {
            return;
        };
        let half = t.half();
        // Glätten liest Nachbarn und braucht deshalb den Stand vor dem Tupfer.
        let blur = (self.kind == BrushKind::Smooth).then(|| Blur::new(t, r, self.radius));
        for z in r.z0..=r.z1 {
            for x in r.x0..=r.x1 {
                let p = Vec2::new(x as f32 - half, z as f32 - half);
                let w = falloff(p.distance(c), self.radius, self.softness);
                if w <= 0.0 {
                    continue;
                }
                let h = t.height(x, z);
                let ease = |speed: f32| 1.0 - (-speed * self.strength.max(0.02) * w * dt).exp();
                let new = match self.kind {
                    BrushKind::Raise => h + self.rate() * w * dt,
                    BrushKind::Lower => h - self.rate() * w * dt,
                    BrushKind::Flatten => h + (self.target - h) * ease(14.0),
                    BrushKind::Smooth => match &blur {
                        Some(b) => h + (b.average(x, z) - h) * ease(25.0),
                        None => h,
                    },
                    BrushKind::Noise => h + fbm(self.seed, p.x / 14.0, p.y / 14.0, 4, 0.55) * self.rate() * w * dt,
                    BrushKind::CutHole | BrushKind::FillHole => h,
                };
                t.set_height(x, z, new);
            }
        }
    }

    fn dab_hole(&self, t: &mut Terrain, c: Vec2) {
        let half = t.half();
        let r = self.radius.max(0.5);
        let Some(rect) = t.rect_around(c, r + 1.0) else {
            return;
        };
        for z in rect.z0..=rect.z1 {
            for x in rect.x0..=rect.x1 {
                let p = Vec2::new(x as f32 + 0.5 - half, z as f32 + 0.5 - half);
                if p.distance(c) <= r {
                    t.set_hole(x, z, self.kind == BrushKind::CutHole);
                }
            }
        }
    }
}

/// Mittelwert über ein quadratisches Fenster per Summentabelle.
struct Blur {
    x0: usize,
    z0: usize,
    w: usize,
    d: usize,
    k: usize,
    sums: Vec<f64>,
}

impl Blur {
    fn new(t: &Terrain, r: GridRect, radius: f32) -> Self {
        let k = ((radius / 10.0) as usize).clamp(1, 5);
        let x0 = r.x0.saturating_sub(k);
        let z0 = r.z0.saturating_sub(k);
        let w = (r.x1 + k).min(t.cells()) - x0 + 1;
        let d = (r.z1 + k).min(t.cells()) - z0 + 1;
        let mut sums = vec![0.0; (w + 1) * (d + 1)];
        for z in 0..d {
            let mut row = 0.0;
            for x in 0..w {
                row += t.height(x0 + x, z0 + z) as f64;
                sums[(z + 1) * (w + 1) + x + 1] = sums[z * (w + 1) + x + 1] + row;
            }
        }
        Self { x0, z0, w, d, k, sums }
    }

    fn average(&self, x: usize, z: usize) -> f32 {
        let (x, z) = (x - self.x0, z - self.z0);
        let (xa, xb) = (x.saturating_sub(self.k), (x + self.k + 1).min(self.w));
        let (za, zb) = (z.saturating_sub(self.k), (z + self.k + 1).min(self.d));
        let s = |x: usize, z: usize| self.sums[z * (self.w + 1) + x];
        let sum = s(xb, zb) - s(xa, zb) - s(xb, za) + s(xa, za);
        (sum / ((xb - xa) * (zb - za)) as f64) as f32
    }
}

/// Bereich, den [`ramp`] verändern wird.
pub fn ramp_rect(t: &Terrain, a: Vec3, b: Vec3, width: f32) -> Option<GridRect> {
    let (a, b) = (Vec2::new(a.x, a.z), Vec2::new(b.x, b.z));
    let r = Vec2::splat(width * 0.5 + 1.0);
    t.rect_between(a.min(b) - r, a.max(b) + r)
}

/// Gleichmäßige Rampe zwischen zwei Punkten, `width` Meter breit.
pub fn ramp(t: &mut Terrain, a: Vec3, b: Vec3, width: f32, softness: f32) {
    let (pa, pb) = (Vec2::new(a.x, a.z), Vec2::new(b.x, b.z));
    let len2 = pa.distance_squared(pb);
    let Some(r) = ramp_rect(t, a, b, width) else {
        return;
    };
    if len2 < 0.01 {
        return;
    }
    let half = t.half();
    for z in r.z0..=r.z1 {
        for x in r.x0..=r.x1 {
            let p = Vec2::new(x as f32 - half, z as f32 - half);
            let s = ((p - pa).dot(pb - pa) / len2).clamp(0.0, 1.0);
            let w = falloff(p.distance(pa.lerp(pb, s)), width * 0.5, softness);
            if w > 0.0 {
                let h = t.height(x, z);
                t.set_height(x, z, h + (a.y + (b.y - a.y) * s - h) * w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brush(kind: BrushKind) -> Brush {
        Brush { kind, radius: 10.0, strength: 0.5, softness: 0.5, target: 5.0, seed: 1 }
    }

    fn roughness(t: &Terrain) -> f32 {
        (100..150).map(|x| (t.height(x + 1, 128) - t.height(x, 128)).abs()).sum()
    }

    #[test]
    fn raise_and_lower_cancel_out() {
        let mut t = Terrain::new(256, 0.0);
        brush(BrushKind::Raise).stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 1.0);
        assert!((t.sample(0.0, 0.0) - 10.5).abs() < 1e-3);
        assert_eq!(t.sample(10.5, 0.0), 0.0);
        brush(BrushKind::Lower).stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 1.0);
        assert!(t.heights().iter().all(|h| h.abs() < 1e-4));
    }

    #[test]
    fn fast_strokes_leave_no_gaps() {
        let mut t = Terrain::new(256, 0.0);
        brush(BrushKind::Raise).stroke(&mut t, Vec2::new(-50.0, 0.0), Vec2::new(50.0, 0.0), 1.0);
        let hs: Vec<f32> = (-40..40).map(|x| t.sample(x as f32, 0.0)).collect();
        let (lo, hi) = hs.iter().fold((9e9f32, 0.0f32), |a, h| (a.0.min(*h), a.1.max(*h)));
        assert!(lo > 0.0 && hi / lo < 1.3, "{lo} {hi}");
    }

    #[test]
    fn flatten_noise_smooth() {
        let mut t = Terrain::new(256, 0.0);
        for _ in 0..200 {
            brush(BrushKind::Flatten).stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 0.05);
        }
        assert!((t.sample(0.0, 0.0) - 5.0).abs() < 0.01);
        let mut b = brush(BrushKind::Noise);
        b.radius = 40.0;
        b.stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 1.0);
        let before = roughness(&t);
        b.kind = BrushKind::Smooth;
        for _ in 0..30 {
            b.stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 0.05);
        }
        assert!(roughness(&t) < before * 0.6);
    }

    #[test]
    fn holes_cut_and_fill() {
        let mut t = Terrain::new(256, 0.0);
        brush(BrushKind::CutHole).stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 0.0);
        assert!(t.hole_at(0.0, 0.0) && t.hole_at(-9.0, 0.0) && !t.hole_at(11.0, 0.0));
        brush(BrushKind::FillHole).stroke(&mut t, Vec2::ZERO, Vec2::ZERO, 0.0);
        assert!(!t.has_holes());
    }

    #[test]
    fn ramp_is_linear() {
        let mut t = Terrain::new(256, 0.0);
        ramp(&mut t, Vec3::new(-20.0, 0.0, 0.0), Vec3::new(20.0, 10.0, 0.0), 6.0, 0.2);
        for x in [-20.0f32, -10.0, 0.0, 10.0, 20.0] {
            assert!((t.sample(x, 0.0) - (x + 20.0) / 4.0).abs() < 1e-3);
        }
        assert_eq!(t.sample(0.0, 5.0), 0.0);
    }

    #[test]
    fn stays_inside_reported_rect() {
        let base = Terrain::new(256, 0.0);
        for kind in [BrushKind::Raise, BrushKind::Smooth, BrushKind::Noise, BrushKind::CutHole] {
            let b = brush(kind);
            let (from, to) = (Vec2::new(-120.0, 3.0), Vec2::new(-140.0, 30.0));
            let r = b.affected(&base, from, to).expect("innerhalb");
            let mut t = base.clone();
            b.stroke(&mut t, from, to, 1.0);
            for z in 0..=256 {
                for x in 0..=256 {
                    let inside = x >= r.x0 && x <= r.x1 && z >= r.z0 && z <= r.z1;
                    assert!(inside || (t.height(x, z) == 0.0 && !t.is_hole(x, z)));
                }
            }
        }
    }

    #[test]
    fn along_is_even_and_exact() {
        let mut t = Terrain::new(256, 0.0);
        let line = [Vec2::new(-40.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(40.0, 0.0)];
        let mut b = Brush { kind: BrushKind::Raise, radius: 10.0, strength: 1.0, softness: 0.5, target: 0.0, seed: 1 };
        b.along(&mut t, &line, 6.0);
        // Auch am Knick und am Ende genau einmal gehoben.
        for x in [-40.0, -17.0, 0.0, 40.0] {
            assert_eq!(t.sample(x, 0.0), 6.0);
        }
        assert_eq!(t.sample(0.0, 11.0), 0.0);
        (b.kind, b.target) = (BrushKind::Flatten, 2.0);
        b.along(&mut t, &line[..1], 0.0);
        assert_eq!(t.sample(-40.0, 0.0), 2.0);
        b.kind = BrushKind::CutHole;
        b.along(&mut t, &line, 0.0);
        assert!(t.hole_at(20.0, 0.0) && !t.hole_at(20.0, 20.0));
    }
}
