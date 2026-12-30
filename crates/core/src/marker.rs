//! Spielmarker: Startpunkt, Gegner, Ziel und Auslösezonen. Im Export werden
//! sie zu benannten, leeren Knoten.

use crate::mesh::TriMesh;
use crate::object::{ObjectKind, build_mesh};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Umkreis, in dem ein Ziel als erreicht gilt.
const GOAL_RADIUS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MarkerKind {
    Start,
    Enemy,
    Goal,
    Trigger,
}

impl MarkerKind {
    pub const ALL: [Self; 4] = [Self::Start, Self::Enemy, Self::Goal, Self::Trigger];

    /// Englischer Bezeichner für Export-Namen.
    pub fn export_name(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Enemy => "Enemy",
            Self::Goal => "Goal",
            Self::Trigger => "Trigger",
        }
    }

    pub fn default_tag(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Enemy => "enemy",
            Self::Goal => "goal",
            Self::Trigger => "trigger",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Self::Start => [72, 190, 110],
            Self::Enemy => [222, 74, 74],
            Self::Goal => [240, 190, 60],
            Self::Trigger => [166, 118, 236],
        }
    }

    /// Nur Auslöser haben eine Ausdehnung, alle anderen sind Punkte.
    pub fn is_zone(self) -> bool {
        self == Self::Trigger
    }

    /// Maße des Symbols; bei Auslösern die Anfangsgröße der Zone.
    fn default_size(self) -> Vec3 {
        match self {
            Self::Start | Self::Enemy => Vec3::new(0.7, 1.8, 0.7),
            Self::Goal => Vec3::new(1.5, 3.0, 1.5),
            Self::Trigger => Vec3::new(4.0, 3.0, 4.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub kind: MarkerKind,
    pub tag: String,
    /// Fußpunkt, bei Auslösern die Mitte der Unterseite.
    pub position: Vec3,
    /// Drehung um Y in Grad. Bei 0 schaut der Marker nach -Z.
    pub yaw: f32,
    /// Maße in Metern, nur bei Auslösern veränderbar.
    pub size: Vec3,
    /// Gruppe, 0 = keine.
    #[serde(default)]
    pub group: u32,
}

impl Marker {
    pub fn new(kind: MarkerKind, position: Vec3) -> Self {
        Self { kind, tag: kind.default_tag().to_owned(), position, yaw: 0.0, size: kind.default_size(), group: 0 }
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw.to_radians())
    }

    /// Symbol lokal um den Fußpunkt, ungedreht.
    pub fn mesh(&self) -> TriMesh {
        let part = |kind, x, y, z| build_mesh(kind, Vec3::new(x, y, z));
        match self.kind {
            MarkerKind::Trigger => build_mesh(ObjectKind::Cube, self.size),
            MarkerKind::Start | MarkerKind::Enemy => {
                let mut m = part(ObjectKind::Cylinder, 0.6, 1.8, 0.6);
                // Die „Nase“ zeigt die Blickrichtung.
                m.append(&part(ObjectKind::Cube, 0.14, 0.14, 0.6), Vec3::new(0.0, 1.45, -0.45));
                m
            }
            MarkerKind::Goal => {
                let mut m = part(ObjectKind::Cylinder, 0.12, 3.0, 0.12);
                m.append(&part(ObjectKind::Cube, 1.3, 0.85, 0.06), Vec3::new(0.65, 2.1, 0.0));
                m
            }
        }
    }

    pub fn raycast(&self, mesh: &TriMesh, origin: Vec3, dir: Vec3) -> Option<f32> {
        let inv = self.rotation().inverse();
        mesh.raycast(inv * (origin - self.position), inv * dir)
    }

    /// Steht eine Figur mit Körpermitte `p` in der Zone bzw. am Ziel?
    pub fn contains(&self, p: Vec3) -> bool {
        let l = self.rotation().inverse() * (p - self.position);
        match self.kind {
            MarkerKind::Trigger => {
                l.x.abs() <= self.size.x * 0.5 && l.z.abs() <= self.size.z * 0.5 && (0.0..=self.size.y).contains(&l.y)
            }
            MarkerKind::Goal => l.with_y(0.0).length() <= GOAL_RADIUS && l.y.abs() <= 3.0,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_follow_rotation_and_points_do_not_trigger() {
        let mut m = Marker::new(MarkerKind::Trigger, Vec3::new(10.0, 0.0, 0.0));
        m.size = Vec3::new(8.0, 3.0, 1.0);
        assert!(m.contains(Vec3::new(13.0, 1.0, 0.0)) && !m.contains(Vec3::new(10.0, 1.0, 3.0)));
        assert!(!m.contains(Vec3::new(13.0, 3.5, 0.0)));
        m.yaw = 90.0;
        assert!(!m.contains(Vec3::new(13.0, 1.0, 0.0)) && m.contains(Vec3::new(10.0, 1.0, 3.0)));
        assert!(!Marker::new(MarkerKind::Start, Vec3::ZERO).contains(Vec3::Y));
        assert!(Marker::new(MarkerKind::Goal, Vec3::ZERO).contains(Vec3::new(1.0, 0.9, 0.0)));
    }

    #[test]
    fn every_symbol_is_visible_and_pickable() {
        for k in MarkerKind::ALL {
            let m = Marker::new(k, Vec3::new(3.0, 1.0, 2.0));
            let mesh = m.mesh();
            assert!(mesh.signed_volume() > 0.0);
            assert!(m.raycast(&mesh, Vec3::new(3.0, 1.5, 20.0), Vec3::NEG_Z).is_some(), "{k:?}");
        }
    }
}
