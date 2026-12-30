//! Gewässer: Flüsse, Seen, Teiche und Meere samt Bett, Ufer und Grund.
//!
//! Alle Formen tragen Gelände nur ab. So liegt der Wasserspiegel immer unter
//! seinem Ufer, und nichts läuft über.

use crate::document::World;
use crate::noise::{fbm, perlin, smoothstep};
use crate::road::curve;
use crate::surface::{Surface, SurfaceKind, SurfaceShape};
use crate::terrain::{GridRect, Terrain};
use glam::{Vec2, Vec3};
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

/// Steilste Böschung (Höhe je Meter), abseits des flachen Ufers.
const SLOPE: f32 = 1.0;
/// Weiter reicht keine Böschung, auch nicht durch hohe Berge.
const MAX_REACH: f32 = 160.0;
/// So weit ragt die Fläche unter das Ufer, damit am Rand keine Lücke bleibt.
const OVERLAP: f32 = 1.5;

/// Höhe der Böschung im Abstand `d` vom Wasser: erst flach, dann steiler.
fn bank_height(d: f32, bank: f32) -> f32 {
    0.05 * d.min(1.0) + SLOPE * d * d / (d + bank.max(0.5))
}

/// Abstand, in dem die Böschung um `h` gestiegen ist.
fn bank_reach(h: f32, bank: f32) -> f32 {
    let h = h.max(0.0);
    ((h + (h * h + 4.0 * SLOPE * h * bank.max(0.5)).sqrt()) / (2.0 * SLOPE)).min(MAX_REACH) + 1.0
}

/// Neue Bodenhöhe außerhalb des Wassers, im Abstand `d` vom Rand.
fn cut_bank(h: f32, level: f32, d: f32, bank: f32) -> f32 {
    let cut = h.min(level + bank_height(d, bank));
    // Sehr hohe Hänge laufen am Ende der Reichweite sanft aus.
    cut + (h - cut) * smoothstep(MAX_REACH * 0.7, MAX_REACH, d)
}

fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

impl World {
    /// Höchster Flüssigkeitsspiegel über dem Boden an einer Stelle.
    pub fn liquid_level(&self, x: f32, z: f32) -> Option<f32> {
        let ground = self.terrain.sample(x, z);
        self.surfaces.values().filter_map(|s| s.level_at(x, z)).filter(|y| *y > ground).max_by(f32::total_cmp)
    }
}

/// Fläche mit freiem Umriss in Weltkoordinaten.
pub fn outlined(kind: SurfaceKind, level: f32, outline: &[Vec2]) -> Option<Surface> {
    let first = *outline.first().filter(|_| outline.len() > 2)?;
    let (lo, hi) = outline.iter().fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)));
    let (mid, size) = ((lo + hi) * 0.5, (hi - lo).max(Vec2::splat(0.1)));
    let mut s = Surface::new(kind, Vec3::new(mid.x, level, mid.y), size);
    s.shape = SurfaceShape::Outline;
    s.points = outline.iter().map(|p| (*p - mid) / size).map(|p| [p.x, 0.0, p.y, 0.0]).collect();
    // Von oben gesehen gegen den Uhrzeigersinn, sonst zeigte das Netz nach unten.
    let next = outline.iter().cycle().skip(1);
    if outline.iter().zip(next).map(|(a, b)| (*a - mid).perp_dot(*b - mid)).sum::<f32>() > 0.0 {
        s.points.reverse();
    }
    Some(s)
}

// --- Fluss ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct River {
    /// Breite an der Mündung in Metern.
    pub width: f32,
    /// Anteil der Breite, mit dem der Fluss an der Quelle beginnt.
    pub source: f32,
    pub depth: f32,
    /// Breite des flachen Ufers.
    pub bank: f32,
    /// Windungen und wechselnde Breite, 0..1.
    pub winding: f32,
    pub seed: u32,
}

impl Default for River {
    fn default() -> Self {
        Self { width: 10.0, source: 0.4, depth: 2.0, bank: 5.0, winding: 0.4, seed: 1 }
    }
}

/// Stelle auf der Mittellinie; `pos.y` ist der Wasserspiegel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverPoint {
    pub pos: Vec3,
    pub half: f32,
}

impl River {
    /// Mittellinie von der Quelle zur Mündung. Der Spiegel steigt nie an; liegt
    /// der letzte Punkt höher als der erste, fließt der Fluss andersherum.
    pub fn line(&self, w: &World, points: &[Vec2]) -> Vec<RiverPoint> {
        let t = &w.terrain;
        let ground = |p: Vec2| w.liquid_level(p.x, p.y).unwrap_or_else(|| t.sample(p.x, p.y));
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let mut points = points.to_vec();
        if ground(*last) > ground(*first) {
            points.reverse();
        }
        let raw = curve(&points);
        if raw.len() < 3 {
            return Vec::new();
        }
        let (width, winding) = (self.width.max(1.0), self.winding.clamp(0.0, 1.0));
        let end = (raw.len() - 1) as f32;
        let wave = (width * 7.0).max(30.0);
        let mut line: Vec<RiverPoint> = (0..raw.len())
            .map(|i| {
                let k = i as f32;
                let dir = (raw[(i + 1).min(raw.len() - 1)] - raw[i.saturating_sub(1)]).normalize_or_zero();
                // Quelle und Mündung bleiben dort, wo geklickt wurde.
                let free = smoothstep(0.0, wave.min(end * 0.5), k.min(end - k));
                let side = perlin(self.seed, k / wave, 0.5) * winding * width * 1.8 * free;
                let p = raw[i] + dir.perp() * side;
                let grown = self.source.clamp(0.1, 1.0) + (1.0 - self.source.clamp(0.1, 1.0)) * k / end;
                let vary = 1.0 + 0.3 * winding * perlin(self.seed ^ 91, k / (width * 3.0), 3.5);
                let half = (width * 0.5 * grown * vary).max(0.5);
                RiverPoint { pos: Vec3::new(p.x, 0.0, p.y), half }
            })
            .collect();
        // An einem See oder Meer endet die Fläche kurz hinter dem Ufer.
        let liquid = |p: &RiverPoint| w.liquid_level(p.pos.x, p.pos.z);
        const INTO: usize = 1;
        let (from, to) = (liquid(&line[0]), liquid(&line[line.len() - 1]));
        if to.is_some() {
            let wet = line.iter().rev().take_while(|p| liquid(p).is_some()).count();
            line.truncate((line.len() - wet + INTO).min(line.len()));
        }
        if from.is_some() {
            let wet = line.iter().take_while(|p| liquid(p).is_some()).count();
            line.drain(..wet.saturating_sub(INTO));
        }
        if line.len() < 3 {
            return Vec::new();
        }
        self.set_levels(w, &mut line, from, to);
        // Ein Punkt je Meter ist mehr, als Netz und Datei brauchen.
        let step = 2.max(line.len().div_ceil(1500));
        let tail = line[line.len() - 1];
        let mut line: Vec<_> = line.into_iter().step_by(step).collect();
        if line.last() != Some(&tail) {
            line.push(tail);
        }
        line
    }

    fn set_levels(&self, w: &World, line: &mut [RiverPoint], from: Option<f32>, to: Option<f32>) {
        // Ein Hauch unter bzw. über dem Nachbargewässer, damit nichts flimmert.
        let mut level = from.map_or(f32::INFINITY, |y| y - 0.03);
        let below = (self.width * 0.05).clamp(0.15, 0.4);
        let n = line.len();
        let mut lowest = Vec::with_capacity(n);
        for i in 0..n {
            let dir = (flat(line[(i + 1).min(n - 1)].pos) - flat(line[i.saturating_sub(1)].pos)).normalize_or_zero();
            let (p, half) = (flat(line[i].pos), line[i].half + OVERLAP);
            // Aus einem See fließt es ohne Stufe ab.
            let fresh = if from.is_some() { 0.1 + 0.9 * smoothstep(0.0, 15.0, i as f32) } else { 1.0 };
            for k in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                let q = p + dir.perp() * half * k;
                let water = w.liquid_level(q.x, q.y).map(|y| y - 0.03);
                level = level.min(water.unwrap_or_else(|| w.terrain.sample(q.x, q.y) - below * fresh));
            }
            lowest.push(level);
        }
        // Stufen glätten, ohne je über das Ufer zu steigen.
        const WINDOW: usize = 8;
        let floor = to.map_or(f32::NEG_INFINITY, |y| y + 0.03);
        for i in 0..n {
            let k = WINDOW.min(i).min(n - 1 - i);
            let part = &lowest[i - k..=i + k];
            let mean = part.iter().sum::<f32>() / part.len() as f32;
            line[i].pos.y = mean.min(lowest[i]).max(floor);
        }
    }

    pub fn affected(&self, t: &Terrain, line: &[RiverPoint]) -> Option<GridRect> {
        let first = flat(line.first()?.pos);
        let (lo, hi) = line.iter().fold((first, first), |(a, b), p| (a.min(flat(p.pos)), b.max(flat(p.pos))));
        let r = Vec2::splat(self.width + self.reach(t, line) + 2.0);
        t.rect_between(lo - r, hi + r)
    }

    /// Reichweite der höchsten Böschung entlang des Flusses.
    fn reach(&self, t: &Terrain, line: &[RiverPoint]) -> f32 {
        line.iter().map(|p| self.local_reach(t, p)).fold(1.0, f32::max)
    }

    fn local_reach(&self, t: &Terrain, p: &RiverPoint) -> f32 {
        // Die Hänge steigen nach außen weiter an; ein paar Proben reichen als Schätzung nach oben.
        let mut reach = 4.0f32;
        for r in [0.0, 5.0, 10.0, 20.0, 40.0, 80.0, 120.0, 160.0] {
            for a in 0..8 {
                let q = flat(p.pos) + Vec2::from_angle(a as f32 * std::f32::consts::FRAC_PI_4) * (p.half + r);
                let h = t.sample(q.x, q.y) - p.pos.y;
                if h > bank_height(r, self.bank) {
                    reach = reach.max(bank_reach(h * 1.15, self.bank)).max(r * 1.5);
                }
            }
        }
        reach.min(MAX_REACH)
    }

    /// Gräbt Bett und Ufer.
    pub fn apply(&self, t: &mut Terrain, line: &[RiverPoint]) {
        let Some(rect) = self.affected(t, line) else {
            return;
        };
        let half = t.half();
        let w = rect.x1 - rect.x0 + 1;
        // Je Gitterpunkt die nächste Stelle: Abstand zum Rand, Spiegel, halbe Breite.
        let mut near = vec![(f32::INFINITY, 0.0f32, 1.0f32); w * (rect.z1 - rect.z0 + 1)];
        for s in line.windows(2) {
            let (a, b) = (flat(s[0].pos), flat(s[1].pos));
            let r = Vec2::splat(self.local_reach(t, &s[0]).max(self.local_reach(t, &s[1])) + s[0].half.max(s[1].half));
            let Some(part) = t.rect_between(a.min(b) - r, a.max(b) + r) else {
                continue;
            };
            let len2 = a.distance_squared(b).max(1e-6);
            for z in part.z0.max(rect.z0)..=part.z1.min(rect.z1) {
                for x in part.x0.max(rect.x0)..=part.x1.min(rect.x1) {
                    let p = Vec2::new(x as f32 - half, z as f32 - half);
                    let k = ((p - a).dot(b - a) / len2).clamp(0.0, 1.0);
                    let hw = s[0].half + (s[1].half - s[0].half) * k;
                    let d = p.distance(a.lerp(b, k)) - hw;
                    let cell = &mut near[(z - rect.z0) * w + x - rect.x0];
                    if d < cell.0 {
                        *cell = (d, s[0].pos.y + (s[1].pos.y - s[0].pos.y) * k, hw);
                    }
                }
            }
        }
        for (i, (d, level, hw)) in near.into_iter().enumerate() {
            if !d.is_finite() {
                continue;
            }
            let (x, z) = (rect.x0 + i % w, rect.z0 + i / w);
            let h = t.height(x, z);
            let new = if d <= 0.0 {
                // Schmale Quellen sind auch flacher.
                let depth = self.depth * (2.0 * hw / self.width.max(1.0)).clamp(0.3, 1.0);
                h.min(level - depth * smoothstep(0.0, hw * 0.75, -d))
            } else {
                cut_bank(h, level, d, self.bank)
            };
            if new < h {
                t.set_height(x, z, new);
            }
        }
    }

    pub fn surface(&self, kind: SurfaceKind, line: &[RiverPoint]) -> Option<Surface> {
        let first = line.first().filter(|_| line.len() > 1)?;
        let (mut lo, mut hi) = (first.pos, first.pos);
        for p in line {
            let r = Vec3::new(p.half, 0.0, p.half);
            (lo, hi) = (lo.min(p.pos - r), hi.max(p.pos + r));
        }
        let size = Vec2::new(hi.x - lo.x, hi.z - lo.z);
        // Ausgangspunkt ist die Höhe an der Mündung.
        let mid = ((lo + hi) * 0.5).with_y(line[line.len() - 1].pos.y);
        let mut s = Surface::new(kind, mid, size);
        s.shape = SurfaceShape::River;
        let scale = s.width_scale();
        s.points = line
            .iter()
            .map(|p| {
                let q = p.pos - mid;
                [q.x / size.x, q.y, q.z / size.y, (p.half + OVERLAP * 0.5) / scale]
            })
            .collect();
        Some(s)
    }
}

/// Länge in Metern und Gefälle von der Quelle zur Mündung.
pub fn measure(line: &[RiverPoint]) -> (f32, f32) {
    let length = line.windows(2).map(|s| flat(s[0].pos).distance(flat(s[1].pos))).sum();
    let drop = line.first().zip(line.last()).map_or(0.0, |(a, b)| a.pos.y - b.pos.y);
    (length, drop)
}

// --- See und Teich --------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lake {
    pub radius: f32,
    pub depth: f32,
    pub bank: f32,
    /// Unregelmäßigkeit des Ufers, 0..1.
    pub variation: f32,
    pub seed: u32,
}

impl Lake {
    pub fn large() -> Self {
        Self { radius: 45.0, depth: 6.0, bank: 10.0, variation: 0.5, seed: 1 }
    }

    pub fn pond() -> Self {
        Self { radius: 9.0, depth: 1.5, bank: 3.0, variation: 0.5, seed: 1 }
    }

    /// Abstand des Ufers von der Mitte in Richtung `dir` (normiert).
    fn shore(&self, dir: Vec2) -> f32 {
        let n = fbm(self.seed, dir.x * 1.2 + 7.5, dir.y * 1.2 + 3.5, 3, 0.5);
        self.radius.max(1.0) * (1.0 + 0.75 * self.variation.clamp(0.0, 1.0) * n)
    }

    /// Uferlinie, um `grow` nach außen versetzt und auf die Welt begrenzt.
    pub fn outline(&self, t: &Terrain, center: Vec2, grow: f32) -> Vec<Vec2> {
        let n = ((self.radius * 2.0) as usize).clamp(32, 160);
        let edge = Vec2::splat(t.half());
        (0..n)
            .map(|i| {
                let dir = Vec2::from_angle(i as f32 / n as f32 * std::f32::consts::TAU);
                (center + dir * (self.shore(dir) + grow)).clamp(-edge, edge)
            })
            .collect()
    }

    /// Wasserspiegel knapp unter der tiefsten Stelle des Ufers.
    pub fn level(&self, t: &Terrain, center: Vec2) -> f32 {
        let rim = [0.0, OVERLAP * 0.5, OVERLAP].into_iter().flat_map(|g| self.outline(t, center, g));
        let low = rim.map(|p| t.sample(p.x, p.y)).fold(f32::INFINITY, f32::min);
        low - (self.radius * 0.02).clamp(0.15, 0.4)
    }

    pub fn affected(&self, t: &Terrain, center: Vec2) -> Option<GridRect> {
        let level = self.level(t, center);
        let outer = self.radius * 1.75;
        let around = t.rect_around(center, outer + MAX_REACH)?;
        let mut high = level;
        for z in around.z0..=around.z1 {
            for x in around.x0..=around.x1 {
                high = high.max(t.height(x, z));
            }
        }
        t.rect_around(center, outer + bank_reach(high - level, self.bank) + 1.0)
    }

    pub fn apply(&self, t: &mut Terrain, center: Vec2) {
        let level = self.level(t, center);
        let (Some(rect), half) = (self.affected(t, center), t.half()) else {
            return;
        };
        for z in rect.z0..=rect.z1 {
            for x in rect.x0..=rect.x1 {
                let p = Vec2::new(x as f32 - half, z as f32 - half) - center;
                let r = self.shore(p.normalize_or(Vec2::X));
                let d = p.length() - r;
                let h = t.height(x, z);
                let new = if d <= 0.0 {
                    h.min(level - self.depth * smoothstep(0.0, r * 0.7, -d))
                } else {
                    cut_bank(h, level, d, self.bank)
                };
                if new < h {
                    t.set_height(x, z, new);
                }
            }
        }
    }

    pub fn surface(&self, t: &Terrain, kind: SurfaceKind, center: Vec2) -> Option<Surface> {
        outlined(kind, self.level(t, center), &self.outline(t, center, OVERLAP))
    }
}

// --- Meer -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sea {
    pub depth: f32,
    /// Breite des flachen Strands.
    pub beach: f32,
    /// So tief liegt der Spiegel unter dem angeklickten Boden.
    pub below: f32,
    /// Buchten und Landzungen, 0..1.
    pub variation: f32,
    pub seed: u32,
}

impl Default for Sea {
    fn default() -> Self {
        Self { depth: 12.0, beach: 25.0, below: 1.0, variation: 0.5, seed: 1 }
    }
}

/// Küste durch `at`; `out` zeigt normiert zum offenen Meer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coast {
    pub at: Vec2,
    pub out: Vec2,
    pub level: f32,
}

impl Coast {
    /// Richtung zum nächsten Rand der Welt.
    pub fn nearest_edge(at: Vec2) -> Vec2 {
        if at.x.abs() >= at.y.abs() { Vec2::X * at.x.signum() } else { Vec2::Y * at.y.signum() }
    }
}

impl Sea {
    /// Lage der Küstenlinie, `v` Meter entlang der Küste.
    fn shore(&self, v: f32) -> f32 {
        let k = self.variation.clamp(0.0, 1.0);
        let raw = |v: f32| 90.0 * perlin(self.seed, v / 260.0, 0.5) + 28.0 * fbm(self.seed ^ 13, v / 70.0, 1.5, 3, 0.5);
        // Am angeklickten Punkt liegt die Küste genau dort.
        (raw(v) - raw(0.0)) * k
    }

    /// Abstand zur Küste, positiv im Meer.
    fn depth_in(&self, c: &Coast, p: Vec2) -> f32 {
        let q = p - c.at;
        q.dot(c.out) - self.shore(q.dot(c.out.perp()))
    }

    /// Küstenlinie innerhalb der Welt, für die Vorschau.
    pub fn line(&self, t: &Terrain, c: &Coast) -> Vec<Vec2> {
        let r = t.cells() as i32;
        (-r / 3..=r / 3)
            .map(|i| i as f32 * 4.0)
            .map(|v| c.at + c.out.perp() * v + c.out * self.shore(v))
            .filter(|p| t.contains(p.x, p.y))
            .collect()
    }

    pub fn apply(&self, t: &mut Terrain, c: &Coast) {
        let (half, n) = (t.half(), t.verts());
        let shelf = (self.depth * 6.0).max(1.0);
        for z in 0..n {
            for x in 0..n {
                let d = self.depth_in(c, Vec2::new(x as f32 - half, z as f32 - half));
                let h = t.height(x, z);
                let new = if d >= 0.0 {
                    h.min(c.level - self.depth * smoothstep(0.0, shelf, d))
                } else if d > -MAX_REACH {
                    cut_bank(h, c.level, -d, self.beach)
                } else {
                    continue;
                };
                if new < h {
                    t.set_height(x, z, new);
                }
            }
        }
    }

    /// Wasserfläche von der Küste bis zum Rand der Welt, nach [`Sea::apply`].
    /// Wo Land unter dem Spiegel liegt, fließt das Meer hinein.
    pub fn surface(&self, t: &Terrain, kind: SurfaceKind, c: &Coast) -> Option<Surface> {
        let (n, half) = (t.verts(), t.half());
        let inside = |i: &usize| self.depth_in(c, Vec2::new((i % n) as f32 - half, (i / n) as f32 - half)) >= 0.0;
        let start = (0..n * n).filter(inside).collect();
        outlined(kind, c.level, &flood(t, c.level, start).outline(half))
    }
}

// --- Senke füllen ---------------------------------------------------------

/// Geordnete Höhe für die Warteschlange.
#[derive(PartialEq)]
struct Level(f32);

impl Eq for Level {}

impl PartialOrd for Level {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Level {
    fn cmp(&self, o: &Self) -> Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// Füllt die Senke, in die Wasser von `at` aus laufen würde, bis knapp unter
/// ihren Überlauf. `None`, wenn es dort keine nennenswerte Senke gibt.
pub fn fill(t: &Terrain, kind: SurfaceKind, at: Vec2) -> Option<Surface> {
    const MIN_DEPTH: f32 = 0.5;
    const MIN_CELLS: usize = 12;
    if !t.contains(at.x, at.y) {
        return None;
    }
    let (n, half) = (t.verts(), t.half());
    let near = |v: f32| ((v + half).round().max(0.0) as usize).min(n - 1);
    let start = near(at.y) * n + near(at.x);
    let heights = t.heights();
    let mut seen = vec![false; n * n];
    let mut queue = BinaryHeap::from([Reverse((Level(heights[start]), start))]);
    seen[start] = true;
    // Das Wasser breitet sich stets über die niedrigste Stelle aus.
    let (mut level, mut bottom, mut deepest, mut flooded) = (f32::NEG_INFINITY, f32::INFINITY, start, 0usize);
    loop {
        let Reverse((Level(h), i)) = queue.pop()?;
        let (x, z) = (i % n, i / n);
        let found = level - bottom >= MIN_DEPTH && flooded >= MIN_CELLS;
        let border = x == 0 || z == 0 || x == n - 1 || z == n - 1;
        if found && (h < bottom || (border && h <= level)) {
            break;
        }
        if border {
            // Am Rand der Welt läuft alles ab.
            level = level.max(h);
            if level - bottom >= MIN_DEPTH && flooded >= MIN_CELLS {
                break;
            }
            return None;
        }
        if h < bottom {
            if x.abs_diff(deepest % n).max(z.abs_diff(deepest / n)) > 30 {
                // Über weite Ebenen hinweg ist es nicht mehr die Senke, die gemeint war.
                return None;
            }
            // Tiefer als alles bisher: Ab hier zählt nur noch diese Senke.
            (bottom, deepest, level, flooded) = (h, i, h, 0);
        }
        level = level.max(h);
        flooded += 1;
        for j in [i - 1, i + 1, i - n, i + n] {
            if !seen[j] {
                seen[j] = true;
                queue.push(Reverse((Level(heights[j]), j)));
            }
        }
    }
    let level = level - (0.1 * (level - bottom)).clamp(0.05, 0.25);
    let mask = flood(t, level, vec![deepest]);
    outlined(kind, level, &mask.outline(half))
}

/// Alles, was mit den Startpunkten verbunden unter `level` liegt, dazu ein bis
/// zwei Zellen Ufer.
fn flood(t: &Terrain, level: f32, mut stack: Vec<usize>) -> Mask {
    let (n, heights) = (t.verts(), t.heights());
    let mut wet = vec![false; n * n];
    stack.iter().for_each(|i| wet[*i] = true);
    while let Some(i) = stack.pop() {
        let (x, z) = (i % n, i / n);
        let next =
            [(x > 0).then(|| i - 1), (x < n - 1).then(|| i + 1), (z > 0).then(|| i - n), (z < n - 1).then(|| i + n)];
        for j in next.into_iter().flatten() {
            if !wet[j] && heights[j] < level {
                wet[j] = true;
                stack.push(j);
            }
        }
    }
    Mask::new(n - 1, |x, z| {
        (z.saturating_sub(1)..=(z + 2).min(n - 1))
            .any(|b| (x.saturating_sub(1)..=(x + 2).min(n - 1)).any(|a| wet[b * n + a]))
    })
}

/// Belegte Zellen der Welt, deren äußerer Umriss gesucht ist.
struct Mask {
    n: usize,
    cells: Vec<bool>,
}

impl Mask {
    fn new(n: usize, f: impl Fn(usize, usize) -> bool) -> Self {
        Self { n, cells: (0..n * n).map(|i| f(i % n, i / n)).collect() }
    }

    fn get(&self, x: i32, z: i32) -> bool {
        let r = 0..self.n as i32;
        r.contains(&x) && r.contains(&z) && self.cells[z as usize * self.n + x as usize]
    }

    /// Größter geschlossener Rand, von oben gesehen gegen den Uhrzeigersinn,
    /// in Weltkoordinaten und auf das Nötige vereinfacht.
    fn outline(&self, half: f32) -> Vec<Vec2> {
        // Gerichtete Kanten mit der belegten Zelle immer auf derselben Seite.
        let mut edges: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
        let n = self.n as i32;
        for z in 0..n {
            for x in 0..n {
                if !self.get(x, z) {
                    continue;
                }
                let sides = [
                    (self.get(x, z - 1), (x + 1, z), (x, z)),
                    (self.get(x - 1, z), (x, z), (x, z + 1)),
                    (self.get(x, z + 1), (x, z + 1), (x + 1, z + 1)),
                    (self.get(x + 1, z), (x + 1, z + 1), (x + 1, z)),
                ];
                for (_, a, b) in sides.into_iter().filter(|(inside, ..)| !inside) {
                    edges.entry(a).or_default().push(b);
                }
            }
        }
        let mut starts: Vec<_> = edges.keys().copied().collect();
        starts.sort_unstable();
        let mut best: (f64, Vec<(i32, i32)>) = (0.0, Vec::new());
        for s in starts {
            while edges.get(&s).is_some_and(|e| !e.is_empty()) {
                let mut ring = vec![s];
                let (mut at, mut dir) = (s, (0, 0));
                while let Some(next) = edges.get_mut(&at).filter(|e| !e.is_empty()) {
                    // An Berührungspunkten zweier Ecken bei derselben Zelle bleiben.
                    let turn = |b: &(i32, i32)| dir.0 * (b.1 - at.1) - dir.1 * (b.0 - at.0);
                    let k = (0..next.len()).min_by_key(|i| turn(&next[*i])).unwrap_or(0);
                    let to = next.swap_remove(k);
                    dir = (to.0 - at.0, to.1 - at.1);
                    at = to;
                    if at == s {
                        break;
                    }
                    ring.push(at);
                }
                let area: f64 = (0..ring.len())
                    .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
                    .map(|(a, b)| f64::from(b.0) * f64::from(a.1) - f64::from(a.0) * f64::from(b.1))
                    .sum();
                if area > best.0 {
                    best = (area, ring);
                }
            }
        }
        let ring: Vec<Vec2> = best.1.iter().map(|(x, z)| Vec2::new(*x as f32 - half, *z as f32 - half)).collect();
        simplify_ring(&ring, 0.8)
    }
}

/// Douglas-Peucker für einen geschlossenen Ring.
fn simplify_ring(ring: &[Vec2], tolerance: f32) -> Vec<Vec2> {
    if ring.len() < 5 {
        return ring.to_vec();
    }
    // Zwei sichere Eckpunkte: der erste und der von ihm am weitesten entfernte.
    let far =
        (0..ring.len()).max_by(|a, b| ring[*a].distance(ring[0]).total_cmp(&ring[*b].distance(ring[0]))).unwrap_or(0);
    let mut keep = vec![false; ring.len() + 1];
    (keep[0], keep[far]) = (true, true);
    let at = |i: usize| ring[i % ring.len()];
    let mut stack = vec![(0, far), (far, ring.len())];
    while let Some((a, b)) = stack.pop() {
        let (p, d) = (at(a), at(b) - at(a));
        let off = |i: usize| {
            let q = at(i) - p;
            let k = (q.dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            q.distance(d * k)
        };
        if let Some(m) = (a + 1..b).max_by(|i, j| off(*i).total_cmp(&off(*j))).filter(|m| off(*m) > tolerance) {
            keep[m] = true;
            stack.extend([(a, m), (m, b)]);
        }
    }
    (0..ring.len()).filter(|i| keep[*i]).map(at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Landform, LandformKind};

    /// Hang, der entlang X von 40 m auf 0 m fällt, mit etwas Unruhe.
    fn slope() -> World {
        let mut w = World::new(512, 0.0);
        for z in 0..=512 {
            for x in 0..=512 {
                let h = 40.0 - x as f32 * 40.0 / 512.0 + 2.0 * perlin(3, x as f32 / 40.0, z as f32 / 40.0);
                w.terrain.set_height(x, z, h);
            }
        }
        w
    }

    /// Fläche des Netzes, von oben gesehen.
    fn area(s: &Surface) -> f32 {
        let m = s.mesh();
        let v = |i: u32| Vec3::from_array(m.positions[i as usize]);
        m.indices.as_chunks::<3>().0.iter().map(|t| (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0])).y * 0.5).sum()
    }

    /// Alles Wasser am Rand der Fläche muss unter dem Boden verschwinden.
    fn assert_shore_is_closed(t: &Terrain, s: &Surface) {
        for p in s.world_outline() {
            if t.half() - p.x.abs().max(p.z.abs()) > 1.0 {
                assert!(t.sample(p.x, p.z) > p.y - 0.02, "offenes Ufer bei {p}: Boden {}", t.sample(p.x, p.z));
            }
        }
    }

    #[test]
    fn river_runs_downhill_in_its_bed() {
        let w = slope();
        let points = [Vec2::new(-200.0, 20.0), Vec2::new(0.0, -60.0), Vec2::new(200.0, 40.0)];
        for (kind, winding) in [(SurfaceKind::Water, 0.0), (SurfaceKind::Lava, 1.0)] {
            let r = River { winding, ..River::default() };
            let line = r.line(&w, &points);
            assert!(line.len() > 100 && line.windows(2).all(|s| s[1].pos.y <= s[0].pos.y));
            assert!(line[0].half < line[line.len() - 1].half);
            // Bergauf gezeichnet ergibt denselben Fluss.
            let mut back = points;
            back.reverse();
            assert_eq!(r.line(&w, &back), line);
            let mut t = w.terrain.clone();
            let rect = r.affected(&t, &line).expect("innerhalb");
            r.apply(&mut t, &line);
            for p in &line {
                assert!(t.sample(p.pos.x, p.pos.z) < p.pos.y - 0.25, "{p:?}");
            }
            for z in 0..=512 {
                for x in 0..=512 {
                    let (old, new) = (w.terrain.height(x, z), t.height(x, z));
                    let inside = x >= rect.x0 && x <= rect.x1 && z >= rect.z0 && z <= rect.z1;
                    assert!(new <= old && (inside || new == old));
                }
            }
            let s = r.surface(kind, &line).expect("Fläche");
            assert!(crate::Element::Surface(s.clone()).is_valid());
            assert!(s.mesh().normals.iter().all(|n| n[1] > 0.7) && area(&s) > 400.0 * 4.0);
            let mid = line[line.len() / 2];
            assert!((s.level_at(mid.pos.x, mid.pos.z).expect("Fläche") - mid.pos.y).abs() < 0.05);
            assert_eq!(s.level_at(mid.pos.x, mid.pos.z + 60.0), None);
            assert!(s.flow_at(mid.pos.x, mid.pos.z).x > 0.5, "fließt zum tieferen Ende");
            assert_shore_is_closed(&t, &s);
        }
    }

    #[test]
    fn river_joins_lake_and_sea_without_a_step() {
        let mut w = slope();
        let sea = Sea { below: 0.0, ..Sea::default() };
        let coast = Coast { at: Vec2::new(150.0, 0.0), out: Vec2::X, level: 5.0 };
        sea.apply(&mut w.terrain, &coast);
        w.surfaces.insert(1, sea.surface(&w.terrain, SurfaceKind::Water, &coast).expect("Fläche"));
        let lake = Lake::large();
        let at = Vec2::new(-150.0, 0.0);
        let level = lake.level(&w.terrain, at);
        w.surfaces.insert(2, lake.surface(&w.terrain, SurfaceKind::Water, at).expect("Fläche"));
        lake.apply(&mut w.terrain, at);
        let r = River::default();
        let line = r.line(&w, &[at, Vec2::new(230.0, 10.0)]);
        let (first, last) = (line[0], line[line.len() - 1]);
        assert!((first.pos.y - level).abs() < 0.2 && first.pos.x > -130.0, "{first:?} {level}");
        assert!((last.pos.y - 5.0).abs() < 0.05 && last.pos.x < 200.0, "{last:?}");
        r.apply(&mut w.terrain, &line);
        assert!(line[1..].iter().all(|p| w.terrain.sample(p.pos.x, p.pos.z) < p.pos.y));
    }

    #[test]
    fn lakes_lie_level_inside_their_shore() {
        for lake in [Lake::large(), Lake::pond(), Lake { variation: 1.0, seed: 9, ..Lake::large() }] {
            let w = slope();
            let at = Vec2::new(-20.0, 30.0);
            let s = lake.surface(&w.terrain, SurfaceKind::Ice, at).expect("Fläche");
            let mut t = w.terrain.clone();
            lake.apply(&mut t, at);
            assert!(t.sample(at.x, at.y) < s.position.y - lake.depth * 0.9);
            assert!(s.contains(at.x, at.y) && area(&s) > 2.0 * lake.radius * lake.radius);
            assert_shore_is_closed(&t, &s);
            assert!(t.heights().iter().zip(w.terrain.heights()).all(|(a, b)| a <= b));
        }
    }

    #[test]
    fn sea_reaches_the_edge_and_leaves_the_land() {
        let w = slope();
        for out in [Vec2::X, Vec2::new(0.6, 0.8)] {
            let c = Coast { at: Vec2::new(80.0, 0.0), out, level: 8.0 };
            let sea = Sea::default();
            let mut t = w.terrain.clone();
            sea.apply(&mut t, &c);
            let s = sea.surface(&t, SurfaceKind::Water, &c).expect("Fläche");
            assert_shore_is_closed(&t, &s);
            assert!(s.contains(255.0, 200.0) && !s.contains(-100.0, 0.0));
            assert!(t.sample(250.0, 200.0) <= 8.0 - sea.depth + 0.01);
            assert_eq!(t.sample(-250.0, -200.0), w.terrain.sample(-250.0, -200.0));
            assert!(s.points.len() < 400, "{}", s.points.len());
            let outline = s.world_outline();
            let ring = (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()]));
            let want: f32 = ring.map(|(a, b)| (a.z * b.x - a.x * b.z) * 0.5).sum();
            assert!((area(&s) / want - 1.0).abs() < 0.001, "Netz {} statt {want}", area(&s));
        }
    }

    #[test]
    fn fill_finds_the_hollow_and_its_spill() {
        let mut t = Terrain::new(256, 0.0);
        let at = Vec2::new(20.0, -10.0);
        assert!(fill(&t, SurfaceKind::Water, at).is_none(), "ebener Boden");
        let mut crater = Landform::preset(LandformKind::Crater);
        crater.variation = 0.0;
        crater.apply(&mut t, at);
        // Kerbe im Rand: Dort liefe das Wasser über.
        for x in 140..240 {
            for z in 116..121 {
                let h = t.height(x, z).min(3.0);
                t.set_height(x, z, h);
            }
        }
        // Auch ein Klick auf den Hang trifft die Senke.
        for click in [at, at + Vec2::new(15.0, 12.0)] {
            let s = fill(&t, SurfaceKind::Swamp, click).expect("Senke");
            assert!((s.position.y - 2.75).abs() < 0.1, "{}", s.position.y);
            assert!(s.contains(at.x, at.y) && !s.contains(at.x, at.y + 58.0));
            assert_shore_is_closed(&t, &s);
        }
        let mut t = Terrain::new(256, 0.0);
        Landform::preset(LandformKind::Hill).apply(&mut t, Vec2::ZERO);
        assert!(
            fill(&t, SurfaceKind::Water, Vec2::ZERO).is_none()
                && fill(&t, SurfaceKind::Water, Vec2::splat(900.0)).is_none()
        );
    }

    #[test]
    fn odd_input_is_harmless() {
        let w = World::new(256, 0.0);
        let r = River::default();
        assert!(r.line(&w, &[]).is_empty() && r.line(&w, &[Vec2::ONE; 3]).is_empty());
        assert!(r.surface(SurfaceKind::Water, &[]).is_none() && r.affected(&w.terrain, &[]).is_none());
        let mut t = w.terrain.clone();
        r.apply(&mut t, &[]);
        let edge = Lake::large();
        let s = edge.surface(&t, SurfaceKind::Water, Vec2::splat(128.0)).expect("am Rand");
        edge.apply(&mut t, Vec2::splat(128.0));
        assert!(s.world_outline().iter().all(|p| p.x <= 128.01 && p.z <= 128.01));
        assert!(area(&s) > 100.0);
    }
}
