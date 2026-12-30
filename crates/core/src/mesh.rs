//! Einfaches Dreiecksnetz, gemeinsame Sprache von Ansicht, Kollision und Export.

use glam::{Vec2, Vec3};

/// Dreiecksnetz mit Normalen und UVs in Metern (1 UV-Einheit = 1 m).
/// Vorderseiten sind gegen den Uhrzeigersinn gewickelt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl TriMesh {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn push_vertex(&mut self, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
        let id = self.positions.len() as u32;
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        self.uvs.push(uv.to_array());
        id
    }

    /// Ebenes, konvexes Polygon mit eigener Normale (harte Kanten).
    pub fn push_polygon(&mut self, points: &[Vec3]) {
        if points.len() < 3 {
            return;
        }
        // Newell-Verfahren: robust auch bei kollinearen Randpunkten.
        let normal = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .fold(Vec3::ZERO, |n, (a, b)| n + a.cross(*b))
            .normalize_or_zero();
        if normal == Vec3::ZERO {
            return;
        }
        let base = self.positions.len() as u32;
        for p in points {
            self.push_vertex(*p, normal, planar_uv(*p, normal));
        }
        for i in 1..points.len() as u32 - 1 {
            self.indices.extend([base, base + i, base + i + 1]);
        }
    }

    /// Waagerechtes Polygon beliebiger Form, von oben gesehen gegen den
    /// Uhrzeigersinn, ohne Löcher. Zerlegt durch Abschneiden von Ohren.
    pub fn push_flat(&mut self, points: &[Vec3]) {
        let base = self.positions.len() as u32;
        for p in points {
            self.push_vertex(*p, Vec3::Y, Vec2::new(p.x, p.z));
        }
        let at = |i: usize| Vec2::new(points[i].x, points[i].z);
        // Positiv, wenn a, b, c von oben gesehen gegen den Uhrzeigersinn liegen.
        let turn = |a: Vec2, b: Vec2, c: Vec2| -(b - a).perp_dot(c - a);
        let mut ring: Vec<usize> = (0..points.len()).collect();
        let mut i = 0;
        let mut tried = 0;
        while ring.len() > 3 {
            let n = ring.len();
            let (ia, ib, ic) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
            let (a, b, c) = (at(ia), at(ib), at(ic));
            let area = turn(a, b, c);
            let blocks = |p: Vec2| {
                p != a && p != b && p != c && turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0
            };
            let ear = area > 0.0 && !ring.iter().any(|k| blocks(at(*k)));
            // Nach einer Runde ohne Fund ist der Umriss entartet; dann geht es trotzdem weiter.
            if ear || area == 0.0 || tried > n {
                if area > 0.0 {
                    self.indices.extend([ia, ib, ic].map(|k| base + k as u32));
                }
                ring.remove(i % n);
                tried = 0;
                // Versetzt weitersuchen, damit keine langen, dünnen Fächer entstehen.
                i = (i + 1) % ring.len();
            } else {
                tried += 1;
                i = (i + 1) % n;
            }
        }
        if let [a, b, c] = ring[..]
            && turn(at(a), at(b), at(c)) > 0.0
        {
            self.indices.extend([a, b, c].map(|k| base + k as u32));
        }
    }

    /// Fügt ein anderes Netz um `offset` verschoben an.
    pub fn append(&mut self, other: &TriMesh, offset: Vec3) {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions.iter().map(|p| (Vec3::from_array(*p) + offset).to_array()));
        self.normals.extend(&other.normals);
        self.uvs.extend(&other.uvs);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Entfernt Eckpunkte, die kein Dreieck benutzt.
    pub fn compact(&mut self) {
        let mut remap = vec![u32::MAX; self.positions.len()];
        let mut out = TriMesh::default();
        for i in &self.indices {
            let old = *i as usize;
            if remap[old] == u32::MAX {
                remap[old] = out.positions.len() as u32;
                out.positions.push(self.positions[old]);
                out.normals.push(self.normals[old]);
                out.uvs.push(self.uvs[old]);
            }
            out.indices.push(remap[old]);
        }
        *self = out;
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.positions.iter().map(|p| Vec3::from_array(*p));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// Nächster Treffer eines Strahls (Entfernung entlang `dir`).
    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        let v = |i: u32| Vec3::from_array(self.positions[i as usize]);
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|t| ray_triangle(origin, dir, v(t[0]), v(t[1]), v(t[2])))
            .min_by(f32::total_cmp)
    }

    /// Vorzeichenbehaftetes Volumen; positiv bei geschlossenem, nach außen
    /// gewickeltem Netz.
    pub fn signed_volume(&self) -> f32 {
        let v = |i: u32| Vec3::from_array(self.positions[i as usize]);
        self.indices.as_chunks::<3>().0.iter().map(|t| v(t[0]).dot(v(t[1]).cross(v(t[2]))) / 6.0).sum()
    }
}

fn planar_uv(p: Vec3, n: Vec3) -> Vec2 {
    let a = n.abs();
    if a.y >= a.x && a.y >= a.z {
        Vec2::new(p.x, p.z)
    } else if a.x >= a.z {
        Vec2::new(p.z, p.y)
    } else {
        Vec2::new(p.x, p.y)
    }
}

/// Möller-Trumbore, trifft beide Seiten.
pub fn ray_triangle(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    // Kleine Toleranz, damit Strahlen nicht zwischen zwei Dreiecken durchfallen.
    const E: f32 = 1e-5;
    if u < -E || v < -E || u + v > 1.0 + E {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0).then_some(t)
}
