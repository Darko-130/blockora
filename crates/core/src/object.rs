//! Graybox-Objekte. „Skalieren“ ändert echte Maße in Metern, das Mesh wird
//! neu erzeugt. So behalten Treppen begehbare Stufen in jeder Größe.

use crate::mesh::TriMesh;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub const MIN_SIZE: f32 = 0.05;
pub const MAX_SIZE: f32 = 1000.0;
/// Größte Stufenhöhe; niedrig genug für übliche Charakter-Controller.
pub const STEP_HEIGHT: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObjectKind {
    Cube,
    Ramp,
    Stairs,
    Cylinder,
    Wall,
    Arch,
    Bridge,
}

impl ObjectKind {
    pub const ALL: [Self; 7] =
        [Self::Cube, Self::Ramp, Self::Stairs, Self::Cylinder, Self::Wall, Self::Arch, Self::Bridge];

    pub fn default_size(self) -> Vec3 {
        match self {
            Self::Cube => Vec3::splat(2.0),
            Self::Ramp => Vec3::new(3.0, 2.0, 5.0),
            Self::Stairs => Vec3::new(3.0, 3.0, 5.0),
            Self::Cylinder => Vec3::new(2.0, 4.0, 2.0),
            Self::Wall => Vec3::new(8.0, 3.0, 0.5),
            Self::Arch => Vec3::new(6.0, 5.0, 1.0),
            Self::Bridge => Vec3::new(4.0, 4.0, 20.0),
        }
    }

    /// Englischer Bezeichner für Export-Namen.
    pub fn export_name(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Ramp => "Ramp",
            Self::Stairs => "Stairs",
            Self::Cylinder => "Cylinder",
            Self::Wall => "Wall",
            Self::Arch => "Arch",
            Self::Bridge => "Bridge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrayObject {
    pub kind: ObjectKind,
    /// Mitte der Unterseite.
    pub position: Vec3,
    pub rotation: Quat,
    /// Maße in Metern (X, Y, Z).
    pub size: Vec3,
    /// Gruppe, 0 = keine.
    #[serde(default)]
    pub group: u32,
}

impl GrayObject {
    pub fn new(kind: ObjectKind, position: Vec3) -> Self {
        Self { kind, position, rotation: Quat::IDENTITY, size: kind.default_size(), group: 0 }
    }

    pub fn to_world(&self, p: Vec3) -> Vec3 {
        self.rotation * p + self.position
    }

    pub fn center(&self) -> Vec3 {
        self.to_world(Vec3::Y * self.size.y * 0.5)
    }

    pub fn mesh(&self) -> TriMesh {
        build_mesh(self.kind, self.size)
    }

    /// Entfernung eines Welt-Strahls zum Objekt. `mesh` ist das lokale Mesh.
    pub fn raycast(&self, mesh: &TriMesh, origin: Vec3, dir: Vec3) -> Option<f32> {
        let inv = self.rotation.inverse();
        mesh.raycast(inv * (origin - self.position), inv * dir)
    }

    /// Die acht Ecken der Hüllbox in Weltkoordinaten.
    pub fn corners(&self) -> [Vec3; 8] {
        let h = self.size * 0.5;
        std::array::from_fn(|i| {
            self.to_world(Vec3::new(
                if i & 1 == 0 { -h.x } else { h.x },
                if i & 2 == 0 { 0.0 } else { self.size.y },
                if i & 4 == 0 { -h.z } else { h.z },
            ))
        })
    }
}

/// Lokales Mesh: X/Z zentriert, Unterseite auf Y = 0. Rampe und Treppe steigen
/// nach -Z an („vorwärts“).
pub fn build_mesh(kind: ObjectKind, size: Vec3) -> TriMesh {
    let size = size.abs().clamp(Vec3::splat(MIN_SIZE), Vec3::splat(MAX_SIZE));
    let mut m = TriMesh::default();
    let (x, y, z) = (size.x * 0.5, size.y, size.z * 0.5);
    match kind {
        ObjectKind::Cube | ObjectKind::Wall => {
            prism(&mut m, &[Vec2::new(-z, 0.0), Vec2::new(z, 0.0), Vec2::new(z, y), Vec2::new(-z, y)], x)
        }
        ObjectKind::Ramp => prism(&mut m, &[Vec2::new(-z, 0.0), Vec2::new(z, 0.0), Vec2::new(-z, y)], x),
        ObjectKind::Stairs => stairs(&mut m, x, y, z),
        ObjectKind::Cylinder => cylinder(&mut m, x, y, z),
        ObjectKind::Arch => arch(&mut m, size, ArchSpec { pillar: 0.18, crown: 0.22 }, false),
        ObjectKind::Bridge => arch(&mut m, size, ArchSpec { pillar: 0.06, crown: 0.0 }, true),
    }
    m
}

/// Konvexes Profil in der ZY-Ebene (gegen den Uhrzeigersinn, von -X gesehen
/// nach rechts = +Z), entlang X von -x bis x extrudiert.
fn prism(m: &mut TriMesh, profile: &[Vec2], x: f32) {
    let at = |p: Vec2, x: f32| Vec3::new(x, p.y, p.x);
    let left: Vec<Vec3> = profile.iter().map(|p| at(*p, -x)).collect();
    let right: Vec<Vec3> = profile.iter().rev().map(|p| at(*p, x)).collect();
    m.push_polygon(&left);
    m.push_polygon(&right);
    for (a, b) in profile.iter().zip(profile.iter().cycle().skip(1)) {
        m.push_polygon(&[at(*a, -x), at(*a, x), at(*b, x), at(*b, -x)]);
    }
}

fn stairs(m: &mut TriMesh, x: f32, y: f32, z: f32) {
    let n = (y / STEP_HEIGHT - 1e-3).ceil().clamp(1.0, 2000.0) as usize;
    let (rise, run) = (y / n as f32, 2.0 * z / n as f32);
    for i in 0..n {
        let (z0, z1) = (z - run * i as f32, z - run * (i + 1) as f32);
        let (y0, y1) = (rise * i as f32, rise * (i + 1) as f32);
        // Setzstufe, Trittfläche und beide Wangen.
        m.push_polygon(&[Vec3::new(-x, y0, z0), Vec3::new(x, y0, z0), Vec3::new(x, y1, z0), Vec3::new(-x, y1, z0)]);
        m.push_polygon(&[Vec3::new(-x, y1, z0), Vec3::new(x, y1, z0), Vec3::new(x, y1, z1), Vec3::new(-x, y1, z1)]);
        m.push_polygon(&[Vec3::new(-x, 0.0, z1), Vec3::new(-x, 0.0, z0), Vec3::new(-x, y1, z0), Vec3::new(-x, y1, z1)]);
        m.push_polygon(&[Vec3::new(x, 0.0, z0), Vec3::new(x, 0.0, z1), Vec3::new(x, y1, z1), Vec3::new(x, y1, z0)]);
    }
    m.push_polygon(&[Vec3::new(x, 0.0, -z), Vec3::new(-x, 0.0, -z), Vec3::new(-x, y, -z), Vec3::new(x, y, -z)]);
    m.push_polygon(&[Vec3::new(-x, 0.0, -z), Vec3::new(x, 0.0, -z), Vec3::new(x, 0.0, z), Vec3::new(-x, 0.0, z)]);
}

fn cylinder(m: &mut TriMesh, x: f32, y: f32, z: f32) {
    const N: usize = 32;
    let dir = |i: usize| {
        let a = (i % N) as f32 / N as f32 * std::f32::consts::TAU;
        Vec2::new(a.cos(), -a.sin())
    };
    let at = |i: usize, h: f32| Vec3::new(dir(i).x * x, h, dir(i).y * z);
    m.push_polygon(&(0..N).map(|i| at(i, y)).collect::<Vec<_>>());
    m.push_polygon(&(0..N).rev().map(|i| at(i, 0.0)).collect::<Vec<_>>());
    let base = m.positions.len() as u32;
    let around = std::f32::consts::PI * (x + z);
    for i in 0..=N {
        let d = dir(i);
        let n = Vec3::new(d.x / x, 0.0, d.y / z).normalize();
        let u = i as f32 / N as f32 * around;
        m.push_vertex(at(i, 0.0), n, Vec2::new(u, 0.0));
        m.push_vertex(at(i, y), n, Vec2::new(u, y));
    }
    for i in 0..N as u32 {
        let a = base + i * 2;
        m.indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
    }
}

struct ArchSpec {
    /// Pfeilerbreite als Anteil der Spannweite.
    pillar: f32,
    /// Dicke über dem Scheitel als Anteil der Höhe (0 = feste Fahrbahndicke).
    crown: f32,
}

/// Block mit Bogenöffnung. Der Bogen spannt entlang X, bei `along_z` entlang Z.
fn arch(m: &mut TriMesh, size: Vec3, spec: ArchSpec, along_z: bool) {
    const N: usize = 24;
    let (span, depth) = if along_z { (size.z, size.x) } else { (size.x, size.z) };
    let (half, h, d) = (span * 0.5, size.y, depth * 0.5);
    let open = half - span * spec.pillar;
    let top = if spec.crown > 0.0 { h * (1.0 - spec.crown) } else { h - (h * 0.4).min(0.5) };
    // Hohe Bögen bekommen senkrechte Pfeiler und oben einen Halbkreis.
    let spring = (top - open).max(0.0);
    let rise = top - spring;
    // u entlang der Spannweite, v quer. Beide Achsenbelegungen bleiben rechtshändig.
    let at = |u: f32, y: f32, v: f32| {
        if along_z { Vec3::new(-v, y, u) } else { Vec3::new(u, y, v) }
    };
    let mut both_sides = |poly: &[(f32, f32)]| {
        let front: Vec<Vec3> = poly.iter().map(|p| at(p.0, p.1, d)).collect();
        let back: Vec<Vec3> = poly.iter().rev().map(|p| at(p.0, p.1, -d)).collect();
        m.push_polygon(&front);
        m.push_polygon(&back);
    };
    both_sides(&[(-half, 0.0), (-open, 0.0), (-open, h), (-half, h)]);
    both_sides(&[(open, 0.0), (half, 0.0), (half, h), (open, h)]);
    let curve: Vec<(f32, f32)> = (0..=N)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 - i as f32 / N as f32);
            (open * a.cos(), spring + rise * a.sin().max(0.0))
        })
        .collect();
    for w in curve.windows(2) {
        both_sides(&[w[0], w[1], (w[1].0, h), (w[0].0, h)]);
    }
    let mut strip = |a: (f32, f32), b: (f32, f32)| {
        m.push_polygon(&[at(a.0, a.1, d), at(a.0, a.1, -d), at(b.0, b.1, -d), at(b.0, b.1, d)]);
    };
    strip((-half, 0.0), (-open, 0.0));
    if spring > 0.0 {
        strip((-open, 0.0), (-open, spring));
        strip((open, spring), (open, 0.0));
    }
    for w in curve.windows(2) {
        strip(w[0], w[1]);
    }
    strip((open, 0.0), (half, 0.0));
    strip((half, 0.0), (half, h));
    strip((half, h), (-half, h));
    strip((-half, h), (-half, 0.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshes_are_closed_outward_and_fit_size() {
        for kind in ObjectKind::ALL {
            for size in [kind.default_size(), Vec3::new(7.0, 1.3, 9.0), Vec3::new(0.5, 6.0, 0.4)] {
                let m = build_mesh(kind, size);
                let (lo, hi) = m.bounds().expect("nicht leer");
                assert!((hi - lo - size).abs().max_element() < 1e-3, "{kind:?} {:?}", hi - lo);
                assert!(lo.y.abs() < 1e-5);
                let vol = m.signed_volume();
                assert!(vol > 0.0 && vol <= size.element_product() * 1.001, "{kind:?} {vol}");
                // Geschlossen und einheitlich gewickelt: Flächenvektoren heben sich auf.
                let v = |i: u32| Vec3::from_array(m.positions[i as usize]);
                let mut sum = Vec3::ZERO;
                for t in m.indices.as_chunks::<3>().0 {
                    let c = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
                    sum += c;
                    let n = Vec3::from_array(m.normals[t[0] as usize]);
                    assert!(c.dot(n) >= -1e-6, "{kind:?}: Normale zeigt nach innen");
                }
                assert!(sum.length() < 1e-2, "{kind:?} offen: {sum}");
            }
        }
    }

    #[test]
    fn known_volumes() {
        let s = Vec3::new(2.0, 3.0, 4.0);
        assert!((build_mesh(ObjectKind::Cube, s).signed_volume() - 24.0).abs() < 1e-3);
        assert!((build_mesh(ObjectKind::Ramp, s).signed_volume() - 12.0).abs() < 1e-3);
        // 15 Stufen: Volumen (n + 1) / 2n des Quaders.
        assert!((build_mesh(ObjectKind::Stairs, s).signed_volume() - 24.0 * 16.0 / 30.0).abs() < 1e-2);
    }

    #[test]
    fn arch_is_open_and_bridge_carries() {
        let mut o = GrayObject::new(ObjectKind::Arch, Vec3::ZERO);
        let m = o.mesh();
        let z = Vec3::NEG_Z;
        assert!(o.raycast(&m, Vec3::new(0.0, 1.0, 9.0), z).is_none());
        assert!(o.raycast(&m, Vec3::new(2.8, 1.0, 9.0), z).is_some());
        o.rotation = Quat::from_rotation_y(90f32.to_radians());
        assert!(o.raycast(&m, Vec3::new(9.0, 1.0, 0.0), Vec3::NEG_X).is_none());
        let b = GrayObject::new(ObjectKind::Bridge, Vec3::ZERO);
        let m = b.mesh();
        for z in [-9.9, 0.0, 9.9] {
            let t = b.raycast(&m, Vec3::new(0.0, 10.0, z), Vec3::NEG_Y).expect("Fahrbahn");
            assert!((t - 6.0).abs() < 1e-3);
        }
        assert!(b.raycast(&m, Vec3::new(9.0, 1.0, 0.0), Vec3::NEG_X).is_none());
    }
}
