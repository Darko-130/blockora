//! Flächen: Wasser, Lava, Sumpf und Eis als ebene Gebiete mit Höhe und Tag.

use crate::mesh::TriMesh;
use crate::terrain::Terrain;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SurfaceKind {
    Water,
    Lava,
    Swamp,
    Ice,
}

impl SurfaceKind {
    pub const ALL: [Self; 4] = [Self::Water, Self::Lava, Self::Swamp, Self::Ice];

    /// Englischer Bezeichner für Export-Namen.
    pub fn export_name(self) -> &'static str {
        match self {
            Self::Water => "Water",
            Self::Lava => "Lava",
            Self::Swamp => "Swamp",
            Self::Ice => "Ice",
        }
    }

    pub fn default_tag(self) -> &'static str {
        match self {
            Self::Water => "water",
            Self::Lava => "lava",
            Self::Swamp => "swamp",
            Self::Ice => "ice",
        }
    }

    pub fn default_color(self) -> [u8; 3] {
        match self {
            Self::Water => [52, 120, 196],
            Self::Lava => [240, 104, 28],
            Self::Swamp => [92, 112, 62],
            Self::Ice => [176, 212, 228],
        }
    }

    /// Eis trägt die Spielfigur, in alle anderen Flächen sinkt sie ein.
    pub fn is_solid(self) -> bool {
        self == Self::Ice
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceShape {
    Ellipse,
    Rect,
    /// Freier Umriss aus [`Surface::points`], etwa See oder Meer.
    Outline,
    /// Band entlang der Mittellinie aus [`Surface::points`], von der Quelle zur Mündung.
    River,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub kind: SurfaceKind,
    pub shape: SurfaceShape,
    pub tag: String,
    pub color: [u8; 3],
    /// Mittelpunkt; `y` ist die Höhe der Oberfläche.
    pub position: Vec3,
    /// Ausdehnung in X und Z, in Metern.
    pub size: Vec2,
    /// Drehung um Y in Grad.
    pub yaw: f32,
    /// Gruppe, 0 = keine.
    #[serde(default)]
    pub group: u32,
    /// Nur Umriss und Fluss: X und Z als Anteil von `size` (-0,5..0,5), dazwischen
    /// die Höhe über `position.y` in Metern, zuletzt die halbe Breite als Anteil
    /// von [`Surface::width_scale`]. Höhe und Breite gelten nur für Flüsse.
    #[serde(default)]
    pub points: Vec<[f32; 4]>,
}

/// Mehr Punkte erzeugt kein Werkzeug; schützt vor präparierten Dateien.
const MAX_POINTS: usize = 20_000;

impl Surface {
    pub fn new(kind: SurfaceKind, position: Vec3, size: Vec2) -> Self {
        Self {
            kind,
            shape: SurfaceShape::Ellipse,
            tag: kind.default_tag().to_owned(),
            color: kind.default_color(),
            position,
            size,
            yaw: 0.0,
            group: 0,
            points: Vec::new(),
        }
    }

    /// Bezugsgröße für die Breite von Flüssen.
    pub fn width_scale(&self) -> f32 {
        (self.size.x + self.size.y) * 0.5
    }

    pub(crate) fn has_valid_points(&self) -> bool {
        let needed = match self.shape {
            SurfaceShape::Ellipse | SurfaceShape::Rect => 0,
            SurfaceShape::Outline => 3,
            SurfaceShape::River => 2,
        };
        let ok = |p: &[f32; 4]| {
            p[0].abs() <= 0.51 && p[1].abs() < 10_000.0 && p[2].abs() <= 0.51 && (0.0..=1.0).contains(&p[3])
        };
        (needed..=MAX_POINTS).contains(&self.points.len()) && self.points.iter().all(ok)
    }

    /// Mittellinie eines Flusses lokal: Punkt und halbe Breite.
    fn river(&self) -> impl Iterator<Item = (Vec3, f32)> {
        let scale = self.width_scale();
        self.points.iter().map(move |p| (Vec3::new(p[0] * self.size.x, p[1], p[2] * self.size.y), p[3] * scale))
    }

    /// Linkes und rechtes Ufer eines Flusses, in Fließrichtung gesehen, dazu die Strecke.
    fn river_sides(&self) -> Vec<(Vec3, Vec3, f32)> {
        let mut line: Vec<_> = self.river().collect();
        // Beide Enden rund, so wie sie auch gegraben sind.
        let cap = |(end, half): (Vec3, f32), before: Vec3| {
            let out = Vec2::new(end.x - before.x, end.z - before.z).normalize_or_zero() * half;
            [0.4f32, 0.8, 1.15, 1.45].map(|a| (end + Vec3::new(out.x, 0.0, out.y) * a.sin(), half * a.cos()))
        };
        if let [first, second, .., before, last] = line[..] {
            line.extend(cap(last, before.0));
            line.splice(0..0, cap(first, second.0).into_iter().rev());
        }
        let mut along = 0.0;
        (0..line.len())
            .map(|i| {
                let (p, half) = line[i];
                let (a, b) = (line[i.saturating_sub(1)].0, line[(i + 1).min(line.len() - 1)].0);
                along += Vec2::new(p.x - a.x, p.z - a.z).length();
                let dir = Vec2::new(b.x - a.x, b.z - a.z).normalize_or(Vec2::X);
                let side = Vec3::new(dir.y, 0.0, -dir.x) * half;
                (p + side, p - side, along)
            })
            .collect()
    }

    fn to_local(&self, x: f32, z: f32) -> Vec2 {
        let q = glam::Quat::from_rotation_y(-self.yaw.to_radians());
        let p = q * Vec3::new(x - self.position.x, 0.0, z - self.position.z);
        Vec2::new(p.x, p.z)
    }

    /// Nächste Stelle eines Flusses: Höhe über `position.y` und lokale Fließrichtung.
    fn river_at(&self, p: Vec2) -> Option<(f32, Vec2)> {
        let line: Vec<_> = self.river().collect();
        let mut best = (0.0f32, None);
        for s in line.windows(2) {
            let (a, b) = (Vec2::new(s[0].0.x, s[0].0.z), Vec2::new(s[1].0.x, s[1].0.z));
            let k = ((p - a).dot(b - a) / a.distance_squared(b).max(1e-6)).clamp(0.0, 1.0);
            let inside = s[0].1 + (s[1].1 - s[0].1) * k - p.distance(a.lerp(b, k));
            if inside >= best.0 {
                best = (inside, Some((s[0].0.y + (s[1].0.y - s[0].0.y) * k, (b - a).normalize_or_zero())));
            }
        }
        best.1
    }

    /// Höhe der Oberfläche an einer Stelle, `None` außerhalb.
    pub fn level_at(&self, x: f32, z: f32) -> Option<f32> {
        if self.shape == SurfaceShape::River {
            let p = self.to_local(x, z);
            let near = p.abs().cmple(self.size * 0.5 + 0.1).all();
            return near.then(|| self.river_at(p)).flatten().map(|(y, _)| self.position.y + y);
        }
        self.contains(x, z).then_some(self.position.y)
    }

    /// Fließrichtung in der Welt (X, Z), normiert; stehende Gewässer ergeben null.
    pub fn flow_at(&self, x: f32, z: f32) -> Vec2 {
        if self.shape != SurfaceShape::River {
            return Vec2::ZERO;
        }
        let Some((_, d)) = self.river_at(self.to_local(x, z)) else {
            return Vec2::ZERO;
        };
        let v = glam::Quat::from_rotation_y(self.yaw.to_radians()) * Vec3::new(d.x, 0.0, d.y);
        Vec2::new(v.x, v.z)
    }

    /// Umriss lokal um den Mittelpunkt, von oben gesehen gegen den Uhrzeigersinn.
    fn outline(&self) -> Vec<Vec3> {
        let h = self.size * 0.5;
        match self.shape {
            SurfaceShape::Rect => vec![
                Vec3::new(-h.x, 0.0, -h.y),
                Vec3::new(-h.x, 0.0, h.y),
                Vec3::new(h.x, 0.0, h.y),
                Vec3::new(h.x, 0.0, -h.y),
            ],
            SurfaceShape::Ellipse => (0..64)
                .map(|i| {
                    let a = i as f32 / 64.0 * std::f32::consts::TAU;
                    Vec3::new(a.cos() * h.x, 0.0, -a.sin() * h.y)
                })
                .collect(),
            SurfaceShape::Outline => {
                self.points.iter().map(|p| Vec3::new(p[0] * self.size.x, 0.0, p[2] * self.size.y)).collect()
            }
            SurfaceShape::River => {
                let sides = self.river_sides();
                let left = sides.iter().rev().map(|s| s.0);
                sides.iter().map(|s| s.1).chain(left).collect()
            }
        }
    }

    /// Mesh lokal um den Mittelpunkt, ungedreht.
    pub fn mesh(&self) -> TriMesh {
        let mut m = TriMesh::default();
        match self.shape {
            SurfaceShape::Outline => m.push_flat(&self.outline()),
            SurfaceShape::River => {
                let sides = self.river_sides();
                for (i, (l, r, along)) in sides.iter().enumerate() {
                    let (a, b) = (sides[i.saturating_sub(1)], sides[(i + 1).min(sides.len() - 1)]);
                    let slope = (b.0 + b.1 - a.0 - a.1).cross(*l - *r).normalize_or(Vec3::Y);
                    let n = if slope.y < 0.0 { -slope } else { slope };
                    // UV: quer zum Fluss und flussabwärts, beides in Metern.
                    let half = l.distance(*r) * 0.5;
                    m.push_vertex(*l, n, Vec2::new(-half, *along));
                    m.push_vertex(*r, n, Vec2::new(half, *along));
                }
                for i in 0..sides.len().saturating_sub(1) as u32 {
                    let k = i * 2;
                    m.indices.extend([k, k + 1, k + 2, k + 2, k + 1, k + 3]);
                }
            }
            _ => m.push_polygon(&self.outline()),
        }
        m
    }

    /// Umriss in Weltkoordinaten.
    pub fn world_outline(&self) -> Vec<Vec3> {
        let q = glam::Quat::from_rotation_y(self.yaw.to_radians());
        self.outline().into_iter().map(|p| q * p + self.position).collect()
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        let p = self.to_local(x, z);
        let (u, v) = (2.0 * p.x / self.size.x.max(0.01), 2.0 * p.y / self.size.y.max(0.01));
        match self.shape {
            SurfaceShape::Rect => u.abs() <= 1.0 && v.abs() <= 1.0,
            SurfaceShape::Ellipse => u * u + v * v <= 1.0,
            SurfaceShape::Outline => {
                let (u, v) = (u * 0.5, v * 0.5);
                if u.abs().max(v.abs()) > 0.51 {
                    return false;
                }
                let next = self.points.iter().cycle().skip(1);
                self.points
                    .iter()
                    .zip(next)
                    .filter(|(a, b)| (a[2] > v) != (b[2] > v) && u < a[0] + (v - a[2]) / (b[2] - a[2]) * (b[0] - a[0]))
                    .count()
                    % 2
                    == 1
            }
            SurfaceShape::River => self.level_at(x, z).is_some(),
        }
    }

    /// Höhe, bei der die Fläche eine Senke bis knapp unter den tiefsten Punkt
    /// ihres Randes füllt. `None`, wenn der Boden darunter keine Senke bildet.
    pub fn basin_level(&self, t: &Terrain) -> Option<f32> {
        if self.shape == SurfaceShape::River {
            return None;
        }
        // Rand nur innerhalb der Welt betrachten, dicht genug für schmale Rinnen.
        let outline = self.world_outline();
        let mut rim = f32::INFINITY;
        for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            let n = (a.distance(*b).ceil() as usize).clamp(1, 4096);
            for i in 0..n {
                let p = a.lerp(*b, i as f32 / n as f32);
                if t.contains(p.x, p.z) {
                    rim = rim.min(t.sample(p.x, p.z));
                }
            }
        }
        let center = Vec2::new(self.position.x, self.position.z);
        let area = t.rect_around(center, self.size.length() * 0.5)?;
        let mut low = f32::INFINITY;
        for z in area.z0..=area.z1 {
            for x in area.x0..=area.x1 {
                let v = t.vertex(x, z);
                if v.y < low && self.contains(v.x, v.z) {
                    low = v.y;
                }
            }
        }
        (rim.is_finite() && rim - low > 0.75).then_some(rim - 0.25)
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        if self.shape == SurfaceShape::River {
            let q = glam::Quat::from_rotation_y(-self.yaw.to_radians());
            return self.mesh().raycast(q * (origin - self.position), q * dir);
        }
        if dir.y.abs() < 1e-6 {
            return None;
        }
        let t = (self.position.y - origin.y) / dir.y;
        let p = origin + dir * t;
        (t > 0.0 && self.contains(p.x, p.z)).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_faces_up_and_contains_matches_rotation() {
        let mut s = Surface::new(SurfaceKind::Lava, Vec3::new(10.0, 2.0, 0.0), Vec2::new(20.0, 4.0));
        for shape in [SurfaceShape::Rect, SurfaceShape::Ellipse] {
            s.shape = shape;
            assert!(s.mesh().normals.iter().all(|n| n[1] > 0.99));
            s.yaw = 0.0;
            assert!(s.contains(19.0, 0.0) && !s.contains(10.0, 5.0));
            s.yaw = 90.0;
            assert!(!s.contains(19.0, 0.0) && s.contains(10.0, 5.0));
        }
        assert_eq!(s.tag, "lava");
        assert_eq!(s.raycast(Vec3::new(10.0, 12.0, 0.0), Vec3::NEG_Y), Some(10.0));
    }

    #[test]
    fn basin_fills_to_lowest_rim() {
        let mut t = Terrain::new(256, 0.0);
        let s = Surface::new(SurfaceKind::Water, Vec3::ZERO, Vec2::splat(60.0));
        assert_eq!(s.basin_level(&t), None);
        let mut crater = crate::Landform::preset(crate::LandformKind::Crater);
        crater.radius = 60.0;
        crater.variation = 0.0;
        crater.apply(&mut t, Vec2::ZERO);
        let level = s.basin_level(&t).expect("Senke");
        assert!((level + 0.25 - t.sample(30.0, 0.0)).abs() < 0.2 && level > t.sample(0.0, 0.0));
        // Ein Hügel ist keine Senke.
        let mut t = Terrain::new(256, 0.0);
        crate::Landform::preset(crate::LandformKind::Hill).apply(&mut t, Vec2::ZERO);
        assert_eq!(s.basin_level(&t), None);
    }
}
