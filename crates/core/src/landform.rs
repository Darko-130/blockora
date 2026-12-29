//! Landschaftsformen, die mit einem Klick entstehen.

use crate::noise::{fbm, perlin, ridged, smoothstep};
use crate::terrain::{GridRect, Terrain};
use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandformKind {
    Mountain,
    Hill,
    Valley,
    Canyon,
    Crater,
    Plateau,
    Island,
    Riverbed,
}

impl LandformKind {
    pub const ALL: [Self; 8] = [
        Self::Mountain,
        Self::Hill,
        Self::Valley,
        Self::Canyon,
        Self::Crater,
        Self::Plateau,
        Self::Island,
        Self::Riverbed,
    ];

    /// Langgestreckte Formen haben eine Richtung und eine Breite.
    pub fn is_elongated(self) -> bool {
        matches!(self, Self::Valley | Self::Canyon | Self::Riverbed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landform {
    pub kind: LandformKind,
    /// Radius bzw. halbe Länge in Metern.
    pub radius: f32,
    /// Breite langgestreckter Formen in Metern.
    pub width: f32,
    /// Höhe bzw. Tiefe in Metern, immer positiv.
    pub height: f32,
    /// Richtung in Grad (0 = entlang Z).
    pub angle: f32,
    /// Unregelmäßigkeit 0..1.
    pub variation: f32,
    pub seed: u32,
    /// Nur Insel: Meeresspiegel.
    pub sea_level: f32,
    /// Nur Insel: Umgebung zum Meeresboden absenken.
    pub sink_surroundings: bool,
}

/// Tiefe des Meeresbodens unter dem Meeresspiegel.
pub const SEABED_DEPTH: f32 = 10.0;

impl Landform {
    pub fn preset(kind: LandformKind) -> Self {
        use LandformKind::*;
        let (radius, width, height) = match kind {
            Mountain => (120.0, 0.0, 90.0),
            Hill => (50.0, 0.0, 15.0),
            Valley => (150.0, 110.0, 25.0),
            Canyon => (150.0, 40.0, 40.0),
            Crater => (60.0, 0.0, 25.0),
            Plateau => (80.0, 0.0, 25.0),
            Island => (320.0, 0.0, 12.0),
            Riverbed => (200.0, 18.0, 4.0),
        };
        Self {
            kind,
            radius,
            width,
            height,
            angle: 0.0,
            variation: 0.5,
            seed: 1,
            sea_level: 0.0,
            sink_surroundings: true,
        }
    }

    /// Bereich, den [`Landform::apply`] verändern wird.
    pub fn affected(&self, t: &Terrain, center: Vec2) -> Option<GridRect> {
        if self.kind == LandformKind::Island && self.sink_surroundings {
            return Some(t.full_rect());
        }
        let r = if self.kind.is_elongated() { self.radius.hypot(self.width * 1.5) } else { self.radius * 1.3 };
        t.rect_around(center, r + 1.0)
    }

    pub fn apply(&self, t: &mut Terrain, center: Vec2) {
        let Some(rect) = self.affected(t, center) else {
            return;
        };
        let half = t.half();
        let base = t.sample(center.x, center.y);
        let a = self.angle.to_radians();
        // `along` zeigt bei 0° entlang Z, `across` entlang X.
        let (along, across) = (Vec2::new(a.sin(), a.cos()), Vec2::new(a.cos(), -a.sin()));
        for z in rect.z0..=rect.z1 {
            for x in rect.x0..=rect.x1 {
                let p = Vec2::new(x as f32 - half, z as f32 - half) - center;
                let h = t.height(x, z);
                let new = if self.kind.is_elongated() {
                    h - self.height * self.channel(p.dot(along), p.dot(across))
                } else {
                    self.radial(p, h, base)
                };
                if new != h {
                    t.set_height(x, z, new);
                }
            }
        }
    }

    /// Querschnitt 0..1 der langgestreckten Formen.
    fn channel(&self, u: f32, v: f32) -> f32 {
        let hw = (self.width * 0.5).max(0.5);
        let s = u / self.radius.max(1.0);
        if s.abs() >= 1.0 {
            return 0.0;
        }
        let bend = perlin(self.seed, s * 2.2, 0.5) * self.variation * hw;
        let (bend, soft_end) = match self.kind {
            LandformKind::Riverbed => (bend * 2.0, 0.12),
            LandformKind::Canyon => (bend, 0.18),
            _ => (bend * 0.5, 0.45),
        };
        let edge = 1.0 + 0.25 * self.variation * perlin(self.seed ^ 77, u / 25.0, v / 25.0);
        let d = (v - bend).abs() / (hw * edge);
        let cross = match self.kind {
            LandformKind::Canyon => 1.0 - smoothstep(0.65, 1.0, d),
            LandformKind::Riverbed => 1.0 - smoothstep(0.35, 1.0, d),
            _ => 1.0 - smoothstep(0.05, 1.0, d),
        };
        cross * smoothstep(0.0, soft_end, 1.0 - s.abs())
    }

    fn radial(&self, p: Vec2, h: f32, base: f32) -> f32 {
        let r = self.radius.max(1.0);
        let q = p / r;
        // Unregelmäßiger Umriss, höchstens 25 % vom Kreis entfernt.
        let wobble = fbm(self.seed, q.x * 1.7 + 9.0, q.y * 1.7, 3, 0.5) * 0.25 * self.variation;
        let d = q.length() * (1.0 + wobble);
        let body = smoothstep(0.0, 1.0, 1.0 - d);
        match self.kind {
            LandformKind::Hill => h + self.height * body,
            LandformKind::Mountain => {
                let ridge = ridged(self.seed ^ 31, q.x * 2.5, q.y * 2.5, 5, 0.5) - 0.5;
                let shape = body.powf(1.4) + ridge * 0.55 * self.variation * body * (1.0 - body * 0.6);
                h + self.height * shape
            }
            LandformKind::Crater => {
                const RIM: f32 = 0.62;
                let rim = 0.3 * self.height;
                if d < RIM {
                    let s = smoothstep(0.15, 1.0, d / RIM);
                    h + (rim + self.height) * s - self.height
                } else {
                    h + rim * (1.0 - smoothstep(RIM, 1.0, d))
                }
            }
            LandformKind::Plateau => {
                let w = 1.0 - smoothstep(0.75, 1.0, d);
                let bumps = fbm(self.seed ^ 5, p.x / 30.0, p.y / 30.0, 3, 0.5) * self.variation;
                h + (base + self.height + bumps - h) * w
            }
            LandformKind::Island => {
                let seabed = self.sea_level - SEABED_DEPTH;
                let land = 1.0 - smoothstep(0.62, 1.0, d);
                let hills = 1.0 + self.variation * fbm(self.seed ^ 9, q.x * 5.0, q.y * 5.0, 4, 0.5);
                let inner = 1.0 - smoothstep(0.0, 0.85, d);
                let island = seabed + SEABED_DEPTH * 1.25 * land + self.height * hills * inner;
                if self.sink_surroundings {
                    // Bestehendes Land unter der Insel bleibt, außen wird Meer.
                    let kept = h.min(seabed + (h - seabed).max(0.0) * land);
                    kept.max(island)
                } else {
                    let w = 1.0 - smoothstep(0.85, 1.0, d);
                    h + (h.max(island) - h) * w
                }
            }
            _ => h,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(kind: LandformKind) -> Terrain {
        let mut t = Terrain::new(1024, 0.0);
        Landform::preset(kind).apply(&mut t, Vec2::ZERO);
        t
    }

    #[test]
    fn each_form_has_its_shape() {
        use LandformKind::*;
        assert!(apply(Mountain).sample(0.0, 0.0) > 70.0);
        assert!((apply(Hill).sample(0.0, 0.0) - 15.0).abs() < 1.0);
        assert!(apply(Valley).height_range().0 < -20.0);
        let canyon = apply(Canyon);
        assert!(canyon.height_range().0 < -38.0 && canyon.height_range().1 <= 0.0);
        let crater = apply(Crater);
        assert!(crater.sample(0.0, 0.0) < -20.0 && crater.height_range().1 > 5.0);
        assert!((apply(Plateau).sample(20.0, 20.0) - 25.0).abs() < 1.5);
        assert!(apply(Riverbed).height_range().0 < -3.5);
        let island = apply(Island);
        assert!(island.sample(0.0, 0.0) > 5.0);
        for c in [-512.0, 512.0] {
            assert!((island.sample(c, c) + SEABED_DEPTH).abs() < 0.01);
        }
    }

    #[test]
    fn angle_turns_long_forms() {
        let mut l = Landform::preset(LandformKind::Canyon);
        l.variation = 0.0;
        l.angle = 90.0;
        let mut t = Terrain::new(1024, 0.0);
        l.apply(&mut t, Vec2::ZERO);
        assert!(t.sample(100.0, 0.0) < -30.0 && t.sample(0.0, 100.0) == 0.0);
    }

    #[test]
    fn changes_stay_inside_reported_rect() {
        for kind in LandformKind::ALL {
            let mut l = Landform::preset(kind);
            l.variation = 1.0;
            l.angle = 37.0;
            l.sink_surroundings = false;
            l.radius = 90.0;
            for seed in 0..4 {
                l.seed = seed;
                let mut t = Terrain::new(512, -20.0);
                let r = l.affected(&t, Vec2::ZERO).expect("innerhalb");
                l.apply(&mut t, Vec2::ZERO);
                // Am Rand des Bereichs darf keine Stufe entstehen.
                for x in r.x0..=r.x1 {
                    for z in [r.z0, r.z1] {
                        assert!((t.height(x, z) + 20.0).abs() < 0.01, "{kind:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn second_island_keeps_first() {
        let mut t = Terrain::new(1024, 0.0);
        let mut l = Landform::preset(LandformKind::Island);
        l.radius = 150.0;
        l.apply(&mut t, Vec2::new(-250.0, 0.0));
        let before = t.sample(-250.0, 0.0);
        l.sink_surroundings = false;
        l.apply(&mut t, Vec2::new(250.0, 0.0));
        assert_eq!(before, t.sample(-250.0, 0.0));
        assert!(t.sample(250.0, 0.0) > 5.0);
    }
}
