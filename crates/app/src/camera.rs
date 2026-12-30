//! Editor-Kamera und die Umrechnung zwischen Bildschirm und Welt.

use bevy::prelude::Resource;
use bevy_egui::egui::{Pos2, Rect};
use glam::{Quat, Vec3};

pub const FOV_Y: f32 = 55.0;
const NEAR: f32 = 0.1;

#[derive(Resource, Clone, Copy, Debug)]
pub struct OrbitCam {
    pub focus: Vec3,
    /// Radiant
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// Sichtbarer Bereich in egui-Punkten.
    pub rect: Rect,
}

impl Default for OrbitCam {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            yaw: 0.6,
            pitch: -0.55,
            distance: 320.0,
            rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        }
    }
}

impl OrbitCam {
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }

    pub fn eye(&self) -> Vec3 {
        self.focus + self.rotation() * Vec3::Z * self.distance
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.005;
        self.pitch = (self.pitch - dy * 0.005).clamp(-1.55, 1.55);
    }

    /// Umsehen aus der aktuellen Position heraus.
    pub fn look(&mut self, dx: f32, dy: f32) {
        let eye = self.eye();
        self.orbit(dx * 0.7, dy * 0.7);
        self.focus = eye - self.rotation() * Vec3::Z * self.distance;
    }

    /// Verschiebt so, dass der Punkt unter der Maus der Maus folgt.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let per_point = 2.0 * self.distance * (FOV_Y.to_radians() * 0.5).tan() / self.rect.height().max(1.0);
        let r = self.rotation();
        self.focus += (r * Vec3::X * -dx + r * Vec3::Y * dy) * per_point;
        self.limit();
    }

    pub fn fly(&mut self, local: Vec3) {
        self.focus += self.rotation() * local;
        self.limit();
    }

    pub fn zoom(&mut self, points: f32) {
        self.distance = (self.distance * (-points * 0.0022).exp()).clamp(1.5, 4000.0);
    }

    pub fn frame(&mut self, center: Vec3, size: f32) {
        self.focus = center;
        self.distance = (size * 1.8).clamp(4.0, 3000.0);
    }

    /// Blick über eine ganze Welt, hoch genug für ihre Berge.
    pub fn overview(&mut self, size: f32, (lo, hi): (f32, f32)) {
        *self = Self {
            focus: Vec3::Y * (lo + hi) * 0.5,
            distance: size * 0.3125 + (hi - lo) * 1.3,
            rect: self.rect,
            ..Self::default()
        };
    }

    fn limit(&mut self) {
        self.focus = self.focus.clamp(Vec3::splat(-6000.0), Vec3::splat(6000.0));
    }

    fn half_extent(&self) -> (f32, f32) {
        let ty = (FOV_Y.to_radians() * 0.5).tan();
        (ty * self.rect.width() / self.rect.height().max(1.0), ty)
    }

    /// Strahl durch einen Bildschirmpunkt: Ursprung und Richtung (normiert).
    pub fn ray(&self, p: Pos2) -> (Vec3, Vec3) {
        let (tx, ty) = self.half_extent();
        let c = self.rect.center();
        let nx = (p.x - c.x) / (self.rect.width() * 0.5).max(1.0);
        let ny = (c.y - p.y) / (self.rect.height() * 0.5).max(1.0);
        (self.eye(), (self.rotation() * Vec3::new(nx * tx, ny * ty, -1.0)).normalize())
    }

    /// Bildschirmposition eines Weltpunkts, `None` hinter der Kamera.
    pub fn project(&self, p: Vec3) -> Option<Pos2> {
        let v = self.rotation().inverse() * (p - self.eye());
        if v.z > -NEAR {
            return None;
        }
        let (tx, ty) = self.half_extent();
        let c = self.rect.center();
        Some(Pos2::new(
            c.x + v.x / -v.z / tx * self.rect.width() * 0.5,
            c.y - v.y / -v.z / ty * self.rect.height() * 0.5,
        ))
    }

    /// Weltlänge, die am Punkt `p` einem egui-Punkt entspricht.
    pub fn world_per_point(&self, p: Vec3) -> f32 {
        let depth = -(self.rotation().inverse() * (p - self.eye())).z;
        2.0 * depth.max(NEAR) * self.half_extent().1 / self.rect.height().max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> OrbitCam {
        OrbitCam {
            focus: Vec3::new(5.0, 2.0, -8.0),
            rect: Rect::from_min_max(Pos2::new(200.0, 40.0), Pos2::new(1400.0, 900.0)),
            ..Default::default()
        }
    }

    #[test]
    fn project_and_ray_are_inverse() {
        let c = cam();
        for p in [Vec3::ZERO, Vec3::new(40.0, 3.0, -60.0), Vec3::new(-80.0, 0.0, 20.0)] {
            let s = c.project(p).expect("sichtbar");
            let (o, d) = c.ray(s);
            let t = (p - o).dot(d);
            assert!((o + d * t - p).length() < 0.01);
        }
        assert!(c.project(c.eye() + c.rotation() * Vec3::Z).is_none());
        let s = c.project(c.focus).expect("Fokus");
        assert!((s - c.rect.center()).length() < 0.01);
    }

    #[test]
    fn overview_stays_above_the_mountains() {
        let mut c = cam();
        for (size, range) in [(256.0, (0.0, 600.0)), (1024.0, (0.0, 0.0)), (2048.0, (-500.0, 1500.0))] {
            c.overview(size, range);
            assert!(c.eye().y > range.1 + 20.0, "{:?}", c.eye());
        }
    }

    #[test]
    fn looking_keeps_eye() {
        let mut c = cam();
        let e = c.eye();
        c.look(120.0, -40.0);
        assert!((c.eye() - e).length() < 1e-2);
    }
}
