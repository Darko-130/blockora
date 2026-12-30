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
}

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
        }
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
        }
    }

    /// Mesh lokal um den Mittelpunkt, ungedreht.
    pub fn mesh(&self) -> TriMesh {
        let mut m = TriMesh::default();
        m.push_polygon(&self.outline());
        m
    }

    /// Umriss in Weltkoordinaten.
    pub fn world_outline(&self) -> Vec<Vec3> {
        let q = glam::Quat::from_rotation_y(self.yaw.to_radians());
        self.outline().into_iter().map(|p| q * p + self.position).collect()
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        let q = glam::Quat::from_rotation_y(-self.yaw.to_radians());
        let p = q * Vec3::new(x - self.position.x, 0.0, z - self.position.z);
        let (u, v) = (2.0 * p.x / self.size.x.max(0.01), 2.0 * p.z / self.size.y.max(0.01));
        match self.shape {
            SurfaceShape::Rect => u.abs() <= 1.0 && v.abs() <= 1.0,
            SurfaceShape::Ellipse => u * u + v * v <= 1.0,
        }
    }

    /// Höhe, bei der die Fläche eine Senke bis knapp unter den tiefsten Punkt
    /// ihres Randes füllt. `None`, wenn der Boden darunter keine Senke bildet.
    pub fn basin_level(&self, t: &Terrain) -> Option<f32> {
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
