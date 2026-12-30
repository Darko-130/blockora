//! Griffe zum Verschieben, Drehen und Skalieren in der 3D-Ansicht.

use crate::camera::OrbitCam;
use crate::editor::GizmoMode;
use crate::ui::theme;
use bevy_egui::egui::{Color32, Painter, Pos2, Stroke, epaint::PathShape};
use blockora_core::element::{self, yaw_of};
use blockora_core::object::{MAX_SIZE, MIN_SIZE};
use blockora_core::{Element, Motion};
use glam::{Quat, Vec2, Vec3};

const LENGTH: f32 = 86.0;
const PICK: f32 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    X,
    Y,
    Z,
    /// Bodenebene beim Verschieben, gleichmäßig beim Skalieren.
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Object,
    Surface,
    /// Marker mit Ausdehnung.
    Zone,
    /// Marker ohne Ausdehnung.
    Point,
    /// Mehrere Elemente; nur reine Objektgruppen lassen sich kippen.
    Several {
        tilt: bool,
    },
}

/// Gemeinsame Sicht auf die Auswahl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub position: Vec3,
    pub rotation: Quat,
    pub size: Vec3,
    /// Gleichmäßige Skalierung seit dem Anfassen, nur bei mehreren Elementen.
    factor: f32,
    kind: Kind,
}

impl Target {
    pub fn element(e: &Element) -> Self {
        let position = e.position();
        let (rotation, size, kind) = match e {
            Element::Object(o) => (o.rotation, o.size, Kind::Object),
            Element::Surface(s) => {
                (Quat::from_rotation_y(s.yaw.to_radians()), Vec3::new(s.size.x, 0.0, s.size.y), Kind::Surface)
            }
            Element::Marker(m) => (m.rotation(), m.size, if m.kind.is_zone() { Kind::Zone } else { Kind::Point }),
        };
        Self { position, rotation, size, factor: 1.0, kind }
    }

    /// Ein Element direkt, mehrere über ihre gemeinsame Hüllbox.
    pub fn of(elements: &[(blockora_core::ElementId, Element)]) -> Option<Self> {
        if let [(_, e)] = elements {
            return Some(Self::element(e));
        }
        let b = element::bounds(elements.iter().map(|(_, e)| e))?;
        let tilt = elements.iter().all(|(_, e)| e.can_tilt());
        Some(Self {
            position: element::base(b),
            rotation: Quat::IDENTITY,
            size: b.1 - b.0,
            factor: 1.0,
            kind: Kind::Several { tilt },
        })
    }

    /// Überträgt den Zustand auf ein einzelnes Element derselben Art.
    pub fn write(&self, e: &mut Element) {
        match e {
            Element::Object(o) => (o.position, o.rotation, o.size) = (self.position, self.rotation, self.size),
            Element::Surface(s) => {
                s.position = self.position;
                s.size = Vec2::new(self.size.x, self.size.z);
                s.yaw = yaw_of(self.rotation);
            }
            Element::Marker(m) => {
                m.position = self.position;
                m.yaw = yaw_of(self.rotation);
                if m.kind.is_zone() {
                    m.size = self.size;
                }
            }
        }
    }

    /// Bewegung vom Zustand `self` zum Zustand `new`.
    pub fn motion_to(&self, new: &Target) -> Motion {
        let rotation = new.rotation * self.rotation.inverse();
        Motion { pivot: self.position, rotation, factor: new.factor, offset: new.position - self.position }
    }

    fn center(&self) -> Vec3 {
        self.position + self.rotation * Vec3::Y * self.size.y * 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoDrag {
    handle: Handle,
    mode: GizmoMode,
    start: Target,
    /// Achsparameter, Winkel oder Mausposition beim Anfassen.
    grab: Vec3,
}

#[derive(Clone, Copy)]
pub struct Snap {
    pub grid: Option<f32>,
    pub angle: Option<f32>,
}

fn snap(v: f32, step: Option<f32>) -> f32 {
    step.map_or(v, |s| (v / s).round() * s)
}

fn axis(mode: GizmoMode, t: &Target, h: Handle) -> Vec3 {
    let a = match h {
        Handle::X => Vec3::X,
        Handle::Y => Vec3::Y,
        Handle::Z => Vec3::Z,
        Handle::Center => Vec3::ZERO,
    };
    // Skaliert wird entlang der eigenen Achsen, verschoben und gedreht global.
    if mode == GizmoMode::Scale { t.rotation * a } else { a }
}

fn handles(mode: GizmoMode, t: &Target) -> &'static [Handle] {
    use Handle::*;
    match (mode, t.kind) {
        (GizmoMode::Rotate, Kind::Object | Kind::Several { tilt: true }) => &[X, Y, Z],
        (GizmoMode::Rotate, _) => &[Y],
        (GizmoMode::Scale, Kind::Surface) => &[X, Z, Center],
        (GizmoMode::Scale, Kind::Several { .. }) => &[Center],
        (GizmoMode::Scale, Kind::Point) => &[],
        _ => &[X, Y, Z, Center],
    }
}

/// Parameter des achsnächsten Punkts zum Mausstrahl.
fn along(cam: &OrbitCam, mouse: Pos2, origin: Vec3, dir: Vec3) -> Option<f32> {
    let (o, d) = cam.ray(mouse);
    let w = origin - o;
    let b = dir.dot(d);
    let den = 1.0 - b * b;
    (den > 1e-4).then(|| (b * d.dot(w) - dir.dot(w)) / den)
}

fn on_plane(cam: &OrbitCam, mouse: Pos2, origin: Vec3, normal: Vec3) -> Option<Vec3> {
    let (o, d) = cam.ray(mouse);
    let den = d.dot(normal);
    let t = (origin - o).dot(normal) / den;
    (den.abs() > 1e-4 && t > 0.0 && t < 20_000.0).then(|| o + d * t)
}

fn ring(cam: &OrbitCam, c: Vec3, n: Vec3, r: f32) -> Vec<Pos2> {
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    (0..=64)
        .filter_map(|i| {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            cam.project(c + (u * a.cos() + v * a.sin()) * r)
        })
        .collect()
}

fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Griff unter der Maus.
pub fn pick(cam: &OrbitCam, mode: GizmoMode, t: &Target, mouse: Pos2) -> Option<Handle> {
    let c = t.center();
    let sc = cam.project(c)?;
    let len = cam.world_per_point(c) * LENGTH;
    if handles(mode, t).contains(&Handle::Center) && (mouse - sc).length() < 11.0 {
        return Some(Handle::Center);
    }
    handles(mode, t)
        .iter()
        .filter(|h| **h != Handle::Center)
        .filter_map(|h| {
            let a = axis(mode, t, *h);
            let d = if mode == GizmoMode::Rotate {
                ring(cam, c, a, len).windows(2).map(|w| segment_distance(mouse, w[0], w[1])).min_by(f32::total_cmp)?
            } else {
                segment_distance(mouse, sc, cam.project(c + a * len)?)
            };
            (d < PICK).then_some((d, *h))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, h)| h)
}

fn grab(cam: &OrbitCam, mode: GizmoMode, t: &Target, h: Handle, mouse: Pos2) -> Option<Vec3> {
    let c = t.center();
    let a = axis(mode, t, h);
    match (mode, h) {
        (GizmoMode::Move, Handle::Center) => on_plane(cam, mouse, c, Vec3::Y),
        (GizmoMode::Scale, Handle::Center) => Some(Vec3::new(mouse.x, mouse.y, 0.0)),
        (GizmoMode::Rotate, _) => on_plane(cam, mouse, c, a).map(|p| p - c),
        _ => along(cam, mouse, c, a).map(|s| Vec3::X * s),
    }
}

pub fn begin(cam: &OrbitCam, mode: GizmoMode, t: Target, handle: Handle, mouse: Pos2) -> Option<GizmoDrag> {
    Some(GizmoDrag { handle, mode, start: t, grab: grab(cam, mode, &t, handle, mouse)? })
}

impl GizmoDrag {
    /// Neuer Zustand des Ziels für die aktuelle Mausposition.
    pub fn update(&self, cam: &OrbitCam, mouse: Pos2, s: Snap) -> Option<Target> {
        let mut t = self.start;
        let c = t.center();
        let now = grab(cam, self.mode, &self.start, self.handle, mouse)?;
        match self.mode {
            GizmoMode::Move => {
                // Mehrere Elemente rücken um ganze Rasterschritte, damit sie zueinander passen
                // und auf dem Raster bleiben, auch wenn ihre gemeinsame Mitte daneben liegt.
                if matches!(t.kind, Kind::Several { .. }) {
                    let d = now - self.grab;
                    t.position += match self.handle {
                        Handle::Center => Vec3::new(snap(d.x, s.grid), 0.0, snap(d.z, s.grid)),
                        h => axis(self.mode, &t, h) * snap(d.x, s.grid),
                    };
                    return Some(t);
                }
                let p = &mut t.position;
                if self.handle == Handle::Center {
                    p.x = snap(p.x + now.x - self.grab.x, s.grid);
                    p.z = snap(p.z + now.z - self.grab.z, s.grid);
                } else {
                    let d = now.x - self.grab.x;
                    match self.handle {
                        Handle::X => p.x = snap(p.x + d, s.grid),
                        Handle::Y => p.y = snap(p.y + d, s.grid),
                        _ => p.z = snap(p.z + d, s.grid),
                    }
                }
                *p = p.clamp(Vec3::splat(-5000.0), Vec3::splat(5000.0));
            }
            GizmoMode::Rotate => {
                let a = axis(self.mode, &t, self.handle);
                let angle = self.grab.cross(now).dot(a).atan2(self.grab.dot(now)).to_degrees();
                let q = Quat::from_axis_angle(a, snap(angle, s.angle).to_radians());
                t.rotation = (q * t.rotation).normalize();
                t.position = c + q * (t.position - c);
            }
            GizmoMode::Scale => {
                let flat = t.kind == Kind::Surface;
                if matches!(t.kind, Kind::Several { .. }) {
                    let f = ((self.grab.y - now.y + now.x - self.grab.x) * 0.01).exp();
                    t.factor = snap(f, s.grid.map(|_| 0.1)).clamp(0.1, 20.0);
                    t.size *= t.factor;
                    return Some(t);
                }
                let lo = if flat { 1.0 } else { MIN_SIZE };
                let hi = if flat { 5000.0 } else { MAX_SIZE };
                let fit = |v: f32| snap(v, s.grid).clamp(s.grid.unwrap_or(lo).max(lo), hi);
                let d = now.x - self.grab.x;
                match self.handle {
                    Handle::X => t.size.x = fit(t.size.x + 2.0 * d),
                    Handle::Y => t.size.y = fit(t.size.y + 2.0 * d),
                    Handle::Z => t.size.z = fit(t.size.z + 2.0 * d),
                    Handle::Center => {
                        let f = ((self.grab.y - now.y + now.x - self.grab.x) * 0.01).exp();
                        t.size.x = fit(t.size.x * f);
                        t.size.z = fit(t.size.z * f);
                        if !flat {
                            t.size.y = fit(t.size.y * f);
                        }
                    }
                }
            }
        }
        Some(t)
    }

    /// Zustand beim Anfassen.
    pub fn start(&self) -> &Target {
        &self.start
    }

    pub fn handle(&self) -> Handle {
        self.handle
    }
}

pub fn draw(p: &Painter, cam: &OrbitCam, mode: GizmoMode, t: &Target, hot: Option<Handle>) {
    let c = t.center();
    let Some(sc) = cam.project(c) else {
        return;
    };
    let len = cam.world_per_point(c) * LENGTH;
    for h in handles(mode, t).iter().filter(|h| **h != Handle::Center) {
        let base = match h {
            Handle::X => theme::AXIS_X,
            Handle::Y => theme::AXIS_Y,
            _ => theme::AXIS_Z,
        };
        let color = if hot == Some(*h) { Color32::WHITE } else { base };
        let stroke = Stroke::new(if hot == Some(*h) { 3.5 } else { 2.5 }, color);
        let a = axis(mode, t, *h);
        if mode == GizmoMode::Rotate {
            p.add(PathShape::line(ring(cam, c, a, len), stroke));
            continue;
        }
        let Some(end) = cam.project(c + a * len) else {
            continue;
        };
        p.line_segment([sc, end], stroke);
        let dir = (end - sc).normalized();
        if mode == GizmoMode::Move {
            let side = dir.rot90() * 6.0;
            p.add(PathShape::convex_polygon(vec![end + dir * 13.0, end + side, end - side], color, Stroke::NONE));
        } else {
            p.circle_filled(end, 6.0, color);
        }
    }
    if handles(mode, t).contains(&Handle::Center) {
        let color = if hot == Some(Handle::Center) { Color32::WHITE } else { theme::ACCENT };
        p.circle(sc, 7.0, color, Stroke::new(1.5, Color32::from_black_alpha(160)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_egui::egui::Rect;
    use blockora_core::{ElementId, GrayObject, ObjectKind, Surface};

    fn setup() -> (OrbitCam, Target) {
        let cam = OrbitCam {
            distance: 20.0,
            rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(1200.0, 800.0)),
            ..Default::default()
        };
        (cam, Target::element(&Element::Object(GrayObject::new(ObjectKind::Cube, Vec3::ZERO))))
    }

    const FREE: Snap = Snap { grid: None, angle: None };

    #[test]
    fn move_follows_mouse_and_snaps() {
        let (cam, t) = setup();
        let c = t.center();
        for (h, a) in [(Handle::X, Vec3::X), (Handle::Y, Vec3::Y), (Handle::Z, Vec3::Z)] {
            let from = cam.project(c + a * 1.5).expect("sichtbar");
            let to = cam.project(c + a * 3.8).expect("sichtbar");
            assert_eq!(pick(&cam, GizmoMode::Move, &t, from), Some(h));
            let d = begin(&cam, GizmoMode::Move, t, h, from).expect("Griff");
            let r = d.update(&cam, to, FREE).expect("Ziel");
            assert!((r.position - a * 2.3).length() < 0.01, "{h:?} {}", r.position);
            let r = d.update(&cam, to, Snap { grid: Some(0.5), angle: None }).expect("Ziel");
            assert!((r.position - a * 2.5).length() < 1e-4);
        }
    }

    #[test]
    fn scale_keeps_base_and_rotation_keeps_center() {
        let (cam, t) = setup();
        let c = t.center();
        let (from, to) = (cam.project(c + Vec3::Y), cam.project(c + Vec3::Y * 2.0));
        let (from, to) = (from.expect("sichtbar"), to.expect("sichtbar"));
        let d = begin(&cam, GizmoMode::Scale, t, Handle::Y, from).expect("Griff");
        let r = d.update(&cam, to, FREE).expect("Ziel");
        assert!((r.size.y - 4.0).abs() < 0.01 && r.position == Vec3::ZERO);

        let (from, to) = (cam.project(c + Vec3::X * 3.0), cam.project(c - Vec3::Z * 3.0));
        let (from, to) = (from.expect("sichtbar"), to.expect("sichtbar"));
        let d = begin(&cam, GizmoMode::Rotate, t, Handle::Y, from).expect("Griff");
        let r = d.update(&cam, to, FREE).expect("Ziel");
        assert!((r.rotation * Vec3::X - Vec3::NEG_Z).length() < 0.01);
        assert!((r.center() - c).length() < 1e-4);
        let mut s = Element::Surface(Surface::new(blockora_core::SurfaceKind::Lava, Vec3::ZERO, Vec2::ONE));
        r.write(&mut s);
        assert!(matches!(s, Element::Surface(s) if (s.yaw - 90.0).abs() < 0.5));
    }

    #[test]
    fn several_elements_move_in_whole_steps_and_keep_their_layout() {
        let (cam, _) = setup();
        let cube = |x: f32| Element::Object(GrayObject::new(ObjectKind::Cube, Vec3::X * x));
        // Gemeinsame Mitte bei 1,25: neben dem Raster.
        let all = [(ElementId::Object(1), cube(0.0)), (ElementId::Object(2), cube(2.5))];
        let t = Target::of(&all).expect("Auswahl");
        let c = t.center();
        let (from, to) = (cam.project(c + Vec3::X * 1.5), cam.project(c + Vec3::X * 3.6));
        let (from, to) = (from.expect("sichtbar"), to.expect("sichtbar"));
        let d = begin(&cam, GizmoMode::Move, t, Handle::X, from).expect("Griff");
        let new = d.update(&cam, to, Snap { grid: Some(0.5), angle: None }).expect("Ziel");
        let m = d.start().motion_to(&new);
        let moved: Vec<Vec3> = all
            .iter()
            .map(|(_, e)| {
                let mut e = e.clone();
                e.apply(&m);
                e.position()
            })
            .collect();
        assert!((moved[0] - Vec3::X * 2.0).length() < 1e-4 && (moved[1] - Vec3::X * 4.5).length() < 1e-4);
        assert_eq!(pick(&cam, GizmoMode::Scale, &t, from), None);
    }
}
