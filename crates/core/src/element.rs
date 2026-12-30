//! Gemeinsame Sicht auf alles, was sich in der Welt auswählen lässt:
//! Objekte, Flächen und Marker.

use crate::document::World;
use crate::marker::Marker;
use crate::object::{GrayObject, MAX_SIZE, MIN_SIZE};
use crate::surface::Surface;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementId {
    Object(u32),
    Surface(u32),
    Marker(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Element {
    Object(GrayObject),
    Surface(Surface),
    Marker(Marker),
}

/// Drehen und Skalieren um `pivot`, danach Verschieben um `offset`.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub pivot: Vec3,
    pub rotation: Quat,
    pub factor: f32,
    pub offset: Vec3,
}

impl Motion {
    pub fn shift(offset: Vec3) -> Self {
        Self { pivot: Vec3::ZERO, rotation: Quat::IDENTITY, factor: 1.0, offset }
    }
}

/// Drehwinkel um Y in Grad.
pub fn yaw_of(q: Quat) -> f32 {
    let f = q * Vec3::X;
    (-f.z).atan2(f.x).to_degrees()
}

fn wrap(deg: f32) -> f32 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

impl Element {
    pub fn position(&self) -> Vec3 {
        match self {
            Self::Object(o) => o.position,
            Self::Surface(s) => s.position,
            Self::Marker(m) => m.position,
        }
    }

    pub fn group(&self) -> u32 {
        match self {
            Self::Object(o) => o.group,
            Self::Surface(s) => s.group,
            Self::Marker(m) => m.group,
        }
    }

    pub fn set_group(&mut self, group: u32) {
        match self {
            Self::Object(o) => o.group = group,
            Self::Surface(s) => s.group = group,
            Self::Marker(m) => m.group = group,
        }
    }

    /// Frei kippbar; Flächen und Marker drehen sich nur um die Hochachse.
    pub fn can_tilt(&self) -> bool {
        matches!(self, Self::Object(_))
    }

    pub fn apply(&mut self, m: &Motion) {
        let at = |p: Vec3| m.pivot + m.offset + m.rotation * ((p - m.pivot) * m.factor);
        match self {
            Self::Object(o) => {
                o.position = at(o.position);
                o.rotation = (m.rotation * o.rotation).normalize();
                o.size = (o.size * m.factor).clamp(Vec3::splat(MIN_SIZE), Vec3::splat(MAX_SIZE));
            }
            Self::Surface(s) => {
                s.position = at(s.position);
                s.yaw = wrap(s.yaw + yaw_of(m.rotation));
                s.size = (s.size * m.factor).clamp(Vec2::splat(0.1), Vec2::splat(5000.0));
            }
            Self::Marker(k) => {
                k.position = at(k.position);
                k.yaw = wrap(k.yaw + yaw_of(m.rotation));
                if k.kind.is_zone() {
                    k.size = (k.size * m.factor).clamp(Vec3::splat(MIN_SIZE), Vec3::splat(MAX_SIZE));
                }
            }
        }
    }

    /// Punkte, die die Ausdehnung in der Welt aufspannen.
    pub fn hull(&self) -> Vec<Vec3> {
        match self {
            Self::Object(o) => o.corners().to_vec(),
            Self::Surface(s) => s.world_outline(),
            Self::Marker(m) => {
                let mut o = GrayObject::new(crate::ObjectKind::Cube, m.position);
                (o.rotation, o.size) = (m.rotation(), m.size);
                o.corners().to_vec()
            }
        }
    }

    /// Schützt vor unsinnigen Werten aus beschädigten Dateien.
    pub fn is_valid(&self) -> bool {
        const FAR: f32 = 100_000.0;
        let p = self.position();
        let place = p.is_finite() && p.abs().max_element() < FAR;
        let solid = |s: Vec3| s.is_finite() && s.min_element() >= MIN_SIZE * 0.99 && s.max_element() <= MAX_SIZE * 1.01;
        place
            && match self {
                Self::Object(o) => o.rotation.is_finite() && (o.rotation.length() - 1.0).abs() < 0.01 && solid(o.size),
                Self::Surface(s) => {
                    s.size.is_finite()
                        && s.size.min_element() > 0.0
                        && s.size.max_element() < FAR
                        && s.yaw.is_finite()
                        && s.has_valid_points()
                }
                Self::Marker(m) => m.yaw.is_finite() && solid(m.size),
            }
    }
}

/// Hüllbox über mehrere Elemente.
pub fn bounds<'a>(elements: impl IntoIterator<Item = &'a Element>) -> Option<(Vec3, Vec3)> {
    elements.into_iter().flat_map(Element::hull).fold(None, |b, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((lo.min(p), hi.max(p)))
    })
}

/// Mitte der Unterseite einer Hüllbox.
pub fn base((lo, hi): (Vec3, Vec3)) -> Vec3 {
    ((lo + hi) * 0.5).with_y(lo.y)
}

impl World {
    pub fn element(&self, id: ElementId) -> Option<Element> {
        match id {
            ElementId::Object(i) => self.objects.get(&i).copied().map(Element::Object),
            ElementId::Surface(i) => self.surfaces.get(&i).cloned().map(Element::Surface),
            ElementId::Marker(i) => self.markers.get(&i).cloned().map(Element::Marker),
        }
    }

    /// Kennung und Gruppe aller Elemente.
    pub fn elements(&self) -> impl Iterator<Item = (ElementId, u32)> {
        let o = self.objects.iter().map(|(i, o)| (ElementId::Object(*i), o.group));
        let s = self.surfaces.iter().map(|(i, s)| (ElementId::Surface(*i), s.group));
        let m = self.markers.iter().map(|(i, m)| (ElementId::Marker(*i), m.group));
        o.chain(s).chain(m)
    }

    /// Ergänzt eine Auswahl um alle übrigen Mitglieder der beteiligten Gruppen.
    pub fn with_groups(&self, ids: impl IntoIterator<Item = ElementId>) -> BTreeSet<ElementId> {
        let mut all: BTreeSet<_> = ids.into_iter().collect();
        let groups: BTreeSet<u32> =
            all.iter().filter_map(|id| self.element(*id)).map(|e| e.group()).filter(|g| *g != 0).collect();
        if !groups.is_empty() {
            all.extend(self.elements().filter(|(_, g)| groups.contains(g)).map(|(id, _)| id));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MarkerKind, ObjectKind, SurfaceKind};

    fn trio() -> [Element; 3] {
        let mut o = GrayObject::new(ObjectKind::Wall, Vec3::new(4.0, 0.0, 0.0));
        o.group = 7;
        let mut s = Surface::new(SurfaceKind::Water, Vec3::new(0.0, 1.0, 2.0), Vec2::new(6.0, 3.0));
        s.group = 7;
        [Element::Object(o), Element::Surface(s), Element::Marker(Marker::new(MarkerKind::Trigger, Vec3::ZERO))]
    }

    #[test]
    fn motion_keeps_the_arrangement_and_is_reversible() {
        let q = Quat::from_rotation_y(0.7);
        let m = Motion { pivot: Vec3::new(1.0, 0.0, 1.0), rotation: q, factor: 2.0, offset: Vec3::new(5.0, 1.0, 0.0) };
        for e in trio() {
            let mut moved = e.clone();
            moved.apply(&m);
            for (a, b) in e.hull().iter().zip(moved.hull()) {
                let want = m.pivot + m.offset + q * ((*a - m.pivot) * 2.0);
                assert!((want - b).length() < 1e-3, "{want} {b}");
            }
            moved.apply(&Motion::shift(-m.offset));
            moved.apply(&Motion { rotation: q.inverse(), factor: 0.5, offset: Vec3::ZERO, ..m });
            for (a, b) in e.hull().iter().zip(moved.hull()) {
                assert!((*a - b).length() < 1e-3);
            }
        }
    }

    #[test]
    fn selection_grows_to_whole_groups() {
        let mut w = World::new(256, 0.0);
        let [Element::Object(o), Element::Surface(s), Element::Marker(m)] = trio() else { unreachable!() };
        w.objects.insert(1, o);
        w.surfaces.insert(2, s);
        w.markers.insert(3, m);
        assert_eq!(w.with_groups([ElementId::Object(1)]), [ElementId::Object(1), ElementId::Surface(2)].into());
        assert_eq!(w.with_groups([ElementId::Marker(3)]), [ElementId::Marker(3)].into());
    }
}
