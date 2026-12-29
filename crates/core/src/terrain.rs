//! Höhenfeld mit echten Löchern, Raycast und Chunk-Meshes.

use crate::mesh::{TriMesh, ray_triangle};
use glam::{Vec2, Vec3};

/// Kantenlänge eines Chunks in Zellen (= Metern).
pub const CHUNK_CELLS: usize = 64;
/// Erlaubte Weltgrößen in Metern.
pub const WORLD_SIZES: [usize; 4] = [256, 512, 1024, 2048];
pub const MIN_HEIGHT: f32 = -500.0;
pub const MAX_HEIGHT: f32 = 1500.0;

/// Rechteck in Eckpunkt-Koordinaten, Grenzen eingeschlossen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridRect {
    pub x0: usize,
    pub z0: usize,
    pub x1: usize,
    pub z1: usize,
}

/// Quadratisches Höhenfeld mit 1 m Rasterweite, zentriert um den Ursprung.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    cells: usize,
    /// `(cells + 1)²` Höhen, zeilenweise entlang +X, Zeilen entlang +Z.
    pub(crate) heights: Vec<f32>,
    /// Ein Byte je Eckpunkt-Index; genutzt wird `x < cells && z < cells`.
    pub(crate) holes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainHit {
    pub point: Vec3,
    pub distance: f32,
}

impl Terrain {
    pub fn new(cells: usize, height: f32) -> Self {
        let n = (cells + 1) * (cells + 1);
        Self { cells, heights: vec![height; n], holes: vec![0; n] }
    }

    /// Baut ein Terrain aus vorhandenen Daten; `None` bei falscher Größe.
    pub fn from_parts(cells: usize, heights: Vec<f32>, holes: Vec<u8>) -> Option<Self> {
        let n = (cells + 1) * (cells + 1);
        (heights.len() == n && holes.len() == n).then_some(Self { cells, heights, holes })
    }

    /// Kantenlänge in Zellen bzw. Metern.
    pub fn cells(&self) -> usize {
        self.cells
    }

    /// Eckpunkte je Kante.
    pub fn verts(&self) -> usize {
        self.cells + 1
    }

    pub fn half(&self) -> f32 {
        self.cells as f32 * 0.5
    }

    pub fn chunks_per_side(&self) -> usize {
        self.cells.div_ceil(CHUNK_CELLS)
    }

    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    pub(crate) fn idx(&self, x: usize, z: usize) -> usize {
        z * (self.cells + 1) + x
    }

    pub fn height(&self, x: usize, z: usize) -> f32 {
        self.heights[self.idx(x, z)]
    }

    pub fn set_height(&mut self, x: usize, z: usize, h: f32) {
        let i = self.idx(x, z);
        self.heights[i] = h.clamp(MIN_HEIGHT, MAX_HEIGHT);
    }

    pub fn is_hole(&self, x: usize, z: usize) -> bool {
        x < self.cells && z < self.cells && self.holes[self.idx(x, z)] != 0
    }

    pub fn set_hole(&mut self, x: usize, z: usize, hole: bool) {
        if x < self.cells && z < self.cells {
            let i = self.idx(x, z);
            self.holes[i] = hole as u8;
        }
    }

    pub fn has_holes(&self) -> bool {
        self.holes.iter().any(|h| *h != 0)
    }

    pub fn height_range(&self) -> (f32, f32) {
        self.heights.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), h| (lo.min(*h), hi.max(*h)))
    }

    /// Weltposition eines Eckpunkts.
    pub fn vertex(&self, x: usize, z: usize) -> Vec3 {
        Vec3::new(x as f32 - self.half(), self.height(x, z), z as f32 - self.half())
    }

    /// Höhe an einer Weltposition, exakt auf den Dreiecken; Rand wird fortgesetzt.
    pub fn sample(&self, x: f32, z: f32) -> f32 {
        let max = self.cells as f32;
        let gx = (x + self.half()).clamp(0.0, max);
        let gz = (z + self.half()).clamp(0.0, max);
        let ix = (gx as usize).min(self.cells - 1);
        let iz = (gz as usize).min(self.cells - 1);
        let (fx, fz) = (gx - ix as f32, gz - iz as f32);
        let h00 = self.height(ix, iz);
        let h10 = self.height(ix + 1, iz);
        let h01 = self.height(ix, iz + 1);
        let h11 = self.height(ix + 1, iz + 1);
        if fx + fz <= 1.0 {
            h00 + (h10 - h00) * fx + (h01 - h00) * fz
        } else {
            h11 + (h01 - h11) * (1.0 - fx) + (h10 - h11) * (1.0 - fz)
        }
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        x.abs() <= self.half() && z.abs() <= self.half()
    }

    /// Steht die Position über einem Loch?
    pub fn hole_at(&self, x: f32, z: f32) -> bool {
        self.contains(x, z) && self.is_hole((x + self.half()) as usize, (z + self.half()) as usize)
    }

    /// Eckpunkte im Umkreis `radius`; `None`, wenn komplett außerhalb.
    pub fn rect_around(&self, center: Vec2, radius: f32) -> Option<GridRect> {
        self.rect_between(center - Vec2::splat(radius), center + Vec2::splat(radius))
    }

    pub fn rect_between(&self, min: Vec2, max: Vec2) -> Option<GridRect> {
        if !(min.is_finite() && max.is_finite()) {
            return None;
        }
        let h = Vec2::splat(self.half());
        let lo = (min + h).ceil();
        let hi = (max + h).floor();
        let n = self.cells as f32;
        if hi.x < 0.0 || hi.y < 0.0 || lo.x > n || lo.y > n || lo.x > hi.x || lo.y > hi.y {
            return None;
        }
        Some(GridRect {
            x0: lo.x.max(0.0) as usize,
            z0: lo.y.max(0.0) as usize,
            x1: hi.x.min(n) as usize,
            z1: hi.y.min(n) as usize,
        })
    }

    pub fn full_rect(&self) -> GridRect {
        GridRect { x0: 0, z0: 0, x1: self.cells, z1: self.cells }
    }

    /// Chunks, deren Mesh (inkl. Normalen am Rand) von `rect` abhängt.
    pub fn chunks_touching(&self, r: GridRect) -> impl Iterator<Item = (usize, usize)> + use<> {
        let last = self.chunks_per_side() - 1;
        let lo = |v: usize| (v.saturating_sub(2) / CHUNK_CELLS).min(last);
        let hi = |v: usize| ((v + 1) / CHUNK_CELLS).min(last);
        let (x0, x1, z0, z1) = (lo(r.x0), hi(r.x1), lo(r.z0), hi(r.z1));
        (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x, z)))
    }

    /// Strahl gegen das Terrain. Mit `through_holes` werden Löcher wie eine
    /// Öffnung behandelt, sonst wie geschlossener Boden (zum Wiederauffüllen).
    pub fn raycast(&self, origin: Vec3, dir: Vec3, through_holes: bool) -> Option<TerrainHit> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO || !origin.is_finite() {
            return None;
        }
        let half = self.half();
        // Strahl auf die Grundfläche des Terrains beschneiden.
        let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
        for (o, d) in [(origin.x, dir.x), (origin.z, dir.z)] {
            if d.abs() < 1e-9 {
                if o.abs() > half {
                    return None;
                }
            } else {
                let (a, b) = ((-half - o) / d, (half - o) / d);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        if t0 > t1 {
            return None;
        }
        let start = origin + dir * t0;
        let n = self.cells as i32;
        let cell = |v: f32| (((v + half).floor()) as i32).clamp(0, n - 1);
        let (mut cx, mut cz) = (cell(start.x), cell(start.z));
        let axis = |o: f32, d: f32, c: i32| -> (i32, f32, f32) {
            if d.abs() < 1e-9 {
                return (0, f32::INFINITY, f32::INFINITY);
            }
            let step = if d > 0.0 { 1 } else { -1 };
            let edge = (c + (step > 0) as i32) as f32 - half;
            (step, (edge - o) / d, 1.0 / d.abs())
        };
        let (sx, mut tx, dx) = axis(origin.x, dir.x, cx);
        let (sz, mut tz, dz) = axis(origin.z, dir.z, cz);
        let mut t_enter = t0;
        for _ in 0..(2 * self.cells + 4) {
            if cx < 0 || cz < 0 || cx >= n || cz >= n {
                return None;
            }
            let (x, z) = (cx as usize, cz as usize);
            let t_exit = tx.min(tz).min(t1);
            if !(through_holes && self.is_hole(x, z)) {
                let (a, b, c, d) =
                    (self.vertex(x, z), self.vertex(x + 1, z), self.vertex(x, z + 1), self.vertex(x + 1, z + 1));
                let y0 = origin.y + dir.y * t_enter;
                let y1 = if t_exit.is_finite() { origin.y + dir.y * t_exit } else { dir.y.signum() * f32::INFINITY };
                let lo = a.y.min(b.y).min(c.y).min(d.y) - 0.01;
                let hi = a.y.max(b.y).max(c.y).max(d.y) + 0.01;
                if y0.min(y1) <= hi && y0.max(y1) >= lo {
                    let t = [ray_triangle(origin, dir, a, c, b), ray_triangle(origin, dir, c, d, b)]
                        .into_iter()
                        .flatten()
                        .min_by(f32::total_cmp);
                    if let Some(t) = t {
                        return Some(TerrainHit { point: origin + dir * t, distance: t });
                    }
                }
            }
            if t_exit >= t1 {
                return None;
            }
            t_enter = t_exit;
            if tx < tz {
                cx += sx;
                tx += dx;
            } else {
                cz += sz;
                tz += dz;
            }
        }
        None
    }

    /// Kopiert einen Ausschnitt, damit das Mesh in einem anderen Thread
    /// entstehen kann, ohne das Terrain zu sperren.
    pub fn region(&self, x0: usize, z0: usize, size: usize) -> Region {
        let w = size.min(self.cells - x0);
        let d = size.min(self.cells - z0);
        let stride = w + 3;
        let mut heights = Vec::with_capacity(stride * (d + 3));
        let clamp = |v: isize| v.clamp(0, self.cells as isize) as usize;
        for z in -1..=(d as isize + 1) {
            for x in -1..=(w as isize + 1) {
                heights.push(self.height(clamp(x0 as isize + x), clamp(z0 as isize + z)));
            }
        }
        let mut holes = Vec::with_capacity(w * d);
        for z in 0..d {
            for x in 0..w {
                holes.push(self.is_hole(x0 + x, z0 + z));
            }
        }
        Region {
            w,
            d,
            origin: Vec2::new(x0 as f32 - self.half(), z0 as f32 - self.half()),
            heights,
            holes,
            outer: [z0 == 0, z0 + d == self.cells, x0 == 0, x0 + w == self.cells],
        }
    }

    pub fn chunk_region(&self, cx: usize, cz: usize) -> Region {
        self.region(cx * CHUNK_CELLS, cz * CHUNK_CELLS, CHUNK_CELLS)
    }
}

/// Eigenständiger Terrain-Ausschnitt mit 1 Punkt Rand für nahtlose Normalen.
#[derive(Clone, Debug)]
pub struct Region {
    w: usize,
    d: usize,
    origin: Vec2,
    heights: Vec<f32>,
    holes: Vec<bool>,
    /// Seiten am Weltrand: -Z, +Z, -X, +X.
    outer: [bool; 4],
}

/// Rasterweiten der Detailstufen. Alle treffen sich an Vielfachen der letzten.
pub const LOD_STEPS: [usize; 4] = [1, 2, 4, 8];

impl Region {
    fn h(&self, x: isize, z: isize) -> f32 {
        self.heights[(z + 1) as usize * (self.w + 3) + (x + 1) as usize]
    }

    fn hole(&self, x: usize, z: usize) -> bool {
        self.holes[z * self.w + x]
    }

    /// Mesh in Weltkoordinaten. `step` ist die Rasterweite (1, 2, 4, 8) und
    /// muss die Ausschnittgröße teilen. `skirt` hängt eine Schürze an den Rand,
    /// die Spalten zwischen verschiedenen Detailstufen verdeckt.
    pub fn mesh(&self, step: usize, skirt: bool) -> TriMesh {
        let (nx, nz) = (self.w + 1, self.d + 1);
        // Eckpunkte werden bei Bedarf angelegt, Löcher hinterlassen also keine.
        let mut ids = vec![u32::MAX; nx * nz];
        let mut m = TriMesh::default();
        let vert = |m: &mut TriMesh, ids: &mut Vec<u32>, x: usize, z: usize| -> u32 {
            let slot = z * nx + x;
            if ids[slot] == u32::MAX {
                let (ix, iz) = (x as isize, z as isize);
                let n =
                    Vec3::new(self.h(ix - 1, iz) - self.h(ix + 1, iz), 2.0, self.h(ix, iz - 1) - self.h(ix, iz + 1))
                        .normalize();
                let p = Vec3::new(self.origin.x + x as f32, self.h(ix, iz), self.origin.y + z as f32);
                ids[slot] = m.push_vertex(p, n, Vec2::new(p.x, p.z));
            }
            ids[slot]
        };
        let quad = |m: &mut TriMesh, ids: &mut Vec<u32>, x: usize, z: usize, s: usize| {
            let a = vert(m, ids, x, z);
            let b = vert(m, ids, x + s, z);
            let c = vert(m, ids, x, z + s);
            let d = vert(m, ids, x + s, z + s);
            m.indices.extend([a, c, b, c, d, b]);
        };
        for z in (0..self.d).step_by(step) {
            for x in (0..self.w).step_by(step) {
                let any = step > 1 && (z..z + step).any(|j| (x..x + step).any(|i| self.hole(i, j)));
                if any {
                    // Lochränder bleiben auch in groben Stufen exakt.
                    for j in z..z + step {
                        for i in x..x + step {
                            if !self.hole(i, j) {
                                quad(&mut m, &mut ids, i, j, 1);
                            }
                        }
                    }
                } else if step > 1 || !self.hole(x, z) {
                    quad(&mut m, &mut ids, x, z, step);
                }
            }
        }
        if skirt {
            for side in 0..4 {
                if !self.outer[side] {
                    self.skirt(&mut m, side, step);
                }
            }
        }
        m
    }

    /// Schließt an einer Seite die Lücke zu Nachbarn mit anderer Detailstufe.
    /// Die Schürze reicht nur so tief wie nötig, sonst wäre sie am Weltrand und
    /// durch Löcher zu sehen.
    fn skirt(&self, m: &mut TriMesh, side: usize, step: usize) {
        const BLOCK: usize = LOD_STEPS[LOD_STEPS.len() - 1];
        /// Verdeckt einzelne blitzende Pixel an der Naht.
        const MARGIN: f32 = 0.02;
        let len = if side < 2 { self.w } else { self.d };
        // Punkt am Rand sowie Zelle `inward` Reihen hinter dem Rand.
        let point = |e: usize| match side {
            0 => (e, 0),
            1 => (e, self.d),
            2 => (0, e),
            _ => (self.w, e),
        };
        let cell = |e: usize, inward: usize| match side {
            0 => (e, inward),
            1 => (e, self.d - 1 - inward),
            2 => (inward, e),
            _ => (self.w - 1 - inward, e),
        };
        let height = |e: usize| {
            let (x, z) = point(e);
            self.h(x as isize, z as isize)
        };
        // Randhöhe, wie eine Detailstufe sie zeichnet.
        let at = |e: usize, s: usize| {
            let e0 = e / s * s;
            if e0 == e {
                return height(e);
            }
            height(e0) + (height(e0 + s) - height(e0)) * (e - e0) as f32 / s as f32
        };
        let forward = side == 1 || side == 2;
        for block in (0..len).step_by(BLOCK) {
            let low = |e: usize| LOD_STEPS.iter().map(|s| at(e, *s)).fold(f32::INFINITY, f32::min);
            let gap = (block..=block + BLOCK).any(|e| at(e, step) - low(e) > 0.001 || height(e) - low(e) > 0.001);
            let holes = (block..block + BLOCK).any(|e| {
                (0..step).any(|i| {
                    let (x, z) = cell(e, i);
                    self.hole(x, z)
                })
            });
            let stride = if gap || holes { 1 } else { BLOCK };
            for e in (block..block + BLOCK).step_by(stride) {
                let (x, z) = cell(e, 0);
                if self.hole(x, z) {
                    continue;
                }
                // Blöcke mit Loch zeichnet `mesh` immer fein.
                let first = e / step * step;
                let fine = (first..first + step).any(|e| {
                    (0..step).any(|i| {
                        let (x, z) = cell(e, i);
                        self.hole(x, z)
                    })
                });
                let shown = if fine { 1 } else { step };
                let ids = [e, e + stride].map(|e| {
                    let (x, z) = point(e);
                    let (ix, iz) = (x as isize, z as isize);
                    let n = Vec3::new(
                        self.h(ix - 1, iz) - self.h(ix + 1, iz),
                        2.0,
                        self.h(ix, iz - 1) - self.h(ix, iz + 1),
                    )
                    .normalize();
                    let top = Vec3::new(self.origin.x + x as f32, at(e, shown), self.origin.y + z as f32);
                    let uv = Vec2::new(top.x, top.z);
                    let bottom = Vec3::new(top.x, low(e) - MARGIN, top.z);
                    (m.push_vertex(top, n, uv), m.push_vertex(bottom, n, uv))
                });
                let [a, b] = if forward { ids } else { [ids[1], ids[0]] };
                m.indices.extend([a.0, b.0, a.1, a.1, b.0, b.1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bumpy() -> Terrain {
        let mut t = Terrain::new(256, 0.0);
        for z in 0..=256 {
            for x in 0..=256 {
                t.set_height(x, z, crate::noise::fbm(3, x as f32 / 40.0, z as f32 / 40.0, 4, 0.5) * 20.0);
            }
        }
        t
    }

    #[test]
    fn vertical_ray_matches_sample() {
        let t = bumpy();
        for i in 0..200 {
            let (x, z) = (-120.0 + i as f32 * 1.17, 110.0 - i as f32 * 1.03);
            let hit = t.raycast(Vec3::new(x, 300.0, z), Vec3::NEG_Y, true).expect("Treffer");
            assert!((hit.point.y - t.sample(x, z)).abs() < 0.01);
        }
    }

    #[test]
    fn slanted_ray_hits_surface_and_misses_sky() {
        let t = bumpy();
        let o = Vec3::new(-400.0, 150.0, 30.0);
        let hit = t.raycast(o, Vec3::new(1.0, -0.4, 0.05), true).expect("Treffer");
        assert!((hit.point.y - t.sample(hit.point.x, hit.point.z)).abs() < 0.02);
        assert!(t.raycast(o, Vec3::new(1.0, 0.2, 0.0), true).is_none());
    }

    #[test]
    fn holes_open_ray_and_mesh() {
        let mut t = Terrain::new(256, 1.0);
        t.set_hole(128, 128, true);
        let down = |t: &Terrain, th| t.raycast(Vec3::new(0.5, 10.0, 0.5), Vec3::NEG_Y, th);
        assert!(down(&t, true).is_none());
        assert!(down(&t, false).is_some());
        let r = t.chunk_region(2, 2);
        assert_eq!(r.mesh(1, false).indices.len(), (64 * 64 - 1) * 6);
        // Grobe Stufe: der Block mit Loch wird fein aufgelöst.
        assert_eq!(r.mesh(4, false).indices.len(), (16 * 16 - 1 + 15) * 6);
    }

    #[test]
    fn skirts_are_as_short_as_possible() {
        // Flach: nichts hängt sichtbar unter dem Boden.
        let t = Terrain::new(256, 0.0);
        for step in LOD_STEPS {
            let (lo, _) = t.chunk_region(0, 1).mesh(step, true).bounds().expect("Netz");
            assert!(lo.y > -0.03, "Stufe {step}: {}", lo.y);
        }
        // Am Weltrand gibt es keinen Nachbarn und damit keine Schürze.
        let t = bumpy();
        let m = t.region(0, 0, 256).mesh(2, true);
        assert_eq!(m.indices.len(), t.region(0, 0, 256).mesh(2, false).indices.len());
    }

    #[test]
    fn skirts_cover_every_neighbour_level() {
        let t = bumpy();
        // Rand x = -64 zwischen Kachel 0 und 1; je Punkt zählt der tiefste Wert.
        let lowest = |m: &TriMesh, z: f32| {
            m.positions.iter().filter(|p| p[0] == -64.0 && p[2] == z).map(|p| p[1]).fold(f32::INFINITY, f32::min)
        };
        let level = |z: usize, s: usize| {
            let z0 = z / s * s;
            let h = |z: usize| t.height(64, z.min(256));
            h(z0) + (h(z0 + s) - h(z0)) * (z - z0) as f32 / s as f32
        };
        for step in LOD_STEPS {
            let m = t.chunk_region(0, 1).mesh(step, true);
            for z in 64..=128 {
                let low = lowest(&m, z as f32 - 128.0);
                let edge = LOD_STEPS.map(|s| level(z, s));
                let need = edge.iter().copied().fold(f32::INFINITY, f32::min);
                // Fehlt der Punkt, liegen dort alle Stufen auf einer Geraden.
                let flat = edge.iter().all(|h| (h - need).abs() < 0.002);
                assert!(low <= need || (low.is_infinite() && flat), "Stufe {step}, z {z}: {low} > {need}");
            }
        }
    }

    #[test]
    fn chunk_borders_share_positions_and_normals() {
        let t = bumpy();
        let (a, b) = (t.chunk_region(0, 0).mesh(1, false), t.chunk_region(1, 0).mesh(1, false));
        let edge = |m: &TriMesh| {
            let mut v: Vec<_> =
                m.positions.iter().zip(&m.normals).filter(|(p, _)| p[0] == -64.0).map(|(p, n)| (*p, *n)).collect();
            v.sort_by(|l, r| l.0[2].total_cmp(&r.0[2]));
            v
        };
        assert_eq!(edge(&a).len(), 65);
        assert_eq!(edge(&a), edge(&b));
    }

    #[test]
    fn faces_point_up() {
        let m = bumpy().chunk_region(1, 1).mesh(2, false);
        for t in m.indices.as_chunks::<3>().0 {
            let v = |i: u32| Vec3::from_array(m.positions[i as usize]);
            assert!((v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0])).y > 0.0);
        }
    }

    #[test]
    fn dirty_chunks_include_neighbours_at_border() {
        let t = Terrain::new(256, 0.0);
        let r = GridRect { x0: 64, z0: 10, x1: 64, z1: 10 };
        let c: Vec<_> = t.chunks_touching(r).collect();
        assert_eq!(c, vec![(0, 0), (1, 0)]);
        assert_eq!(t.chunks_touching(t.full_rect()).count(), 16);
    }
}
