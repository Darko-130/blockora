//! Wege: eine Kurve durch gesetzte Punkte, an die sich das Terrain anpasst.

use crate::noise::smoothstep;
use crate::terrain::{GridRect, Terrain};
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Road {
    /// Breite der ebenen Fahrbahn in Metern.
    pub width: f32,
    /// Breite der Böschung auf jeder Seite.
    pub shoulder: f32,
    /// Länge, über die Steigungen ausgeglichen werden.
    pub smoothing: f32,
}

impl Default for Road {
    fn default() -> Self {
        Self { width: 6.0, shoulder: 8.0, smoothing: 40.0 }
    }
}

impl Road {
    /// Mittellinie mit etwa einem Punkt pro Meter. Anfang und Ende bleiben auf
    /// dem Boden, dazwischen gleicht die Höhe Buckel und Senken aus.
    pub fn line(&self, t: &Terrain, points: &[Vec2]) -> Vec<Vec3> {
        let flat = curve(points);
        if flat.is_empty() {
            return Vec::new();
        }
        let mut h: Vec<f32> = flat.iter().map(|p| t.sample(p.x, p.y)).collect();
        for _ in 0..2 {
            h = average(&h, (self.smoothing.max(0.0) * 0.5) as usize);
        }
        flat.into_iter().zip(h).map(|(p, y)| Vec3::new(p.x, y, p.y)).collect()
    }

    fn reach(&self) -> f32 {
        // Ein halber Meter mehr, damit die Fahrbahn auf dem 1-m-Raster bis zum Rand eben ist.
        self.width * 0.5 + 0.5 + self.shoulder.max(0.5)
    }

    /// Bereich, den [`Road::apply`] verändern wird.
    pub fn affected(&self, t: &Terrain, line: &[Vec3]) -> Option<GridRect> {
        let first = line.first()?;
        let (lo, hi) = line.iter().fold((*first, *first), |(a, b), p| (a.min(*p), b.max(*p)));
        let r = Vec2::splat(self.reach() + 1.0);
        t.rect_between(Vec2::new(lo.x, lo.z) - r, Vec2::new(hi.x, hi.z) + r)
    }

    pub fn apply(&self, t: &mut Terrain, line: &[Vec3]) {
        let Some(rect) = self.affected(t, line) else {
            return;
        };
        let (reach, half) = (self.reach(), t.half());
        let w = rect.x1 - rect.x0 + 1;
        // Je Gitterpunkt der nächste Punkt der Mittellinie: Abstand und Höhe.
        let mut near = vec![(f32::INFINITY, 0.0f32); w * (rect.z1 - rect.z0 + 1)];
        for s in line.windows(2) {
            let (a, b) = (Vec2::new(s[0].x, s[0].z), Vec2::new(s[1].x, s[1].z));
            let r = Vec2::splat(reach);
            let Some(part) = t.rect_between(a.min(b) - r, a.max(b) + r) else {
                continue;
            };
            let len2 = a.distance_squared(b).max(1e-6);
            for z in part.z0.max(rect.z0)..=part.z1.min(rect.z1) {
                for x in part.x0.max(rect.x0)..=part.x1.min(rect.x1) {
                    let p = Vec2::new(x as f32 - half, z as f32 - half);
                    let k = ((p - a).dot(b - a) / len2).clamp(0.0, 1.0);
                    let d = p.distance(a.lerp(b, k));
                    let cell = &mut near[(z - rect.z0) * w + x - rect.x0];
                    if d < cell.0 {
                        *cell = (d, s[0].y + (s[1].y - s[0].y) * k);
                    }
                }
            }
        }
        let inner = self.width * 0.5 + 0.5;
        for (i, (d, y)) in near.into_iter().enumerate() {
            let weight = 1.0 - smoothstep(inner, reach, d);
            if d < reach && weight > 0.0 {
                let (x, z) = (rect.x0 + i % w, rect.z0 + i / w);
                let h = t.height(x, z);
                t.set_height(x, z, h + (y - h) * weight);
            }
        }
    }
}

/// Glatte Kurve durch alle Punkte, etwa ein Punkt pro Meter.
pub(crate) fn curve(points: &[Vec2]) -> Vec<Vec2> {
    let mut flat: Vec<Vec2> = Vec::new();
    for i in 1..points.len() {
        let (b, c) = (points[i - 1], points[i]);
        let len = b.distance(c);
        if len < 0.01 {
            continue;
        }
        let a = if i > 1 { points[i - 2] } else { b * 2.0 - c };
        let d = points.get(i + 1).copied().unwrap_or(c * 2.0 - b);
        // Tangenten auf die Streckenlänge begrenzt, damit enge Punkte keine Schleifen werfen.
        let tangent = |p: Vec2, q: Vec2| ((q - p) * 0.5).clamp_length_max(len);
        let (tb, tc) = (tangent(a, c), tangent(b, d));
        let n = (len.ceil() as usize).clamp(1, 4000);
        flat.extend((0..n).map(|k| {
            let s = k as f32 / n as f32;
            let (s2, s3) = (s * s, s * s * s);
            b * (2.0 * s3 - 3.0 * s2 + 1.0) + tb * (s3 - 2.0 * s2 + s) + c * (3.0 * s2 - 2.0 * s3) + tc * (s3 - s2)
        }));
    }
    match points.last() {
        Some(last) if !flat.is_empty() => flat.push(*last),
        _ => return Vec::new(),
    }
    flat
}

/// Länge in Metern und größte Steigung in Grad.
pub fn measure(line: &[Vec3]) -> (f32, f32) {
    line.windows(2).fold((0.0, 0.0f32), |(len, steep), s| {
        let run = Vec2::new(s[1].x - s[0].x, s[1].z - s[0].z).length();
        (len + s[0].distance(s[1]), steep.max((s[1].y - s[0].y).abs().atan2(run.max(1e-3)).to_degrees()))
    })
}

/// Gleitender Mittelwert, dessen Fenster zu den Enden hin schrumpft.
fn average(h: &[f32], k: usize) -> Vec<f32> {
    let mut sums = vec![0.0f64];
    for v in h {
        sums.push(sums[sums.len() - 1] + *v as f64);
    }
    (0..h.len())
        .map(|i| {
            let k = k.min(i).min(h.len() - 1 - i);
            ((sums[i + k + 1] - sums[i - k]) / (2 * k + 1) as f64) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Landform, LandformKind};

    fn hilly() -> Terrain {
        let mut t = Terrain::new(256, 0.0);
        let mut hill = Landform::preset(LandformKind::Hill);
        (hill.radius, hill.height) = (60.0, 20.0);
        hill.apply(&mut t, Vec2::ZERO);
        t
    }

    const POINTS: [Vec2; 3] = [Vec2::new(-90.0, 10.0), Vec2::new(0.0, -10.0), Vec2::new(90.0, 20.0)];

    #[test]
    fn line_passes_through_points_and_softens_slopes() {
        let t = hilly();
        let road = Road::default();
        let line = road.line(&t, &POINTS);
        for p in POINTS {
            assert!(line.iter().any(|l| Vec2::new(l.x, l.z).distance(p) < 0.01));
        }
        let raw = Road { smoothing: 0.0, ..road }.line(&t, &POINTS);
        assert!(measure(&line).1 < measure(&raw).1);
        assert_eq!((line[0].y, line[line.len() - 1].y), (raw[0].y, raw[raw.len() - 1].y));
        assert!((180.0..230.0).contains(&measure(&line).0));
    }

    #[test]
    fn roadway_is_level_across_and_the_rest_untouched() {
        let before = hilly();
        let mut t = before.clone();
        let road = Road::default();
        let line = road.line(&t, &POINTS);
        let rect = road.affected(&t, &line).expect("innerhalb");
        road.apply(&mut t, &line);
        for s in line[5..line.len() - 5].windows(2) {
            let dir = Vec2::new(s[1].x - s[0].x, s[1].z - s[0].z).normalize();
            for off in [-3.0, 0.0, 3.0] {
                let p = Vec2::new(s[0].x, s[0].z) + dir.perp() * off;
                assert!((t.sample(p.x, p.y) - s[0].y).abs() < 0.35, "{off}: {} {}", t.sample(p.x, p.y), s[0].y);
            }
        }
        for z in 0..=256 {
            for x in 0..=256 {
                let p = before.vertex(x, z);
                let d = line.iter().map(|l| Vec2::new(l.x - p.x, l.z - p.z).length()).fold(f32::INFINITY, f32::min);
                if d > road.reach() + 0.5 {
                    assert_eq!(t.height(x, z), before.height(x, z));
                }
                let inside = x >= rect.x0 && x <= rect.x1 && z >= rect.z0 && z <= rect.z1;
                assert!(inside || t.height(x, z) == before.height(x, z));
            }
        }
    }

    #[test]
    fn odd_input_is_harmless() {
        let mut t = Terrain::new(256, 0.0);
        let road = Road::default();
        assert!(road.line(&t, &[]).is_empty() && road.line(&t, &[Vec2::ONE; 3]).is_empty());
        road.apply(&mut t, &[]);
        let far = road.line(&t, &[Vec2::splat(-400.0), Vec2::splat(400.0)]);
        road.apply(&mut t, &far);
        assert!(t.heights().iter().all(|h| *h == 0.0));
    }
}
