//! Eigene Bausteine: eine Auswahl als kleine Datei, mehrfach einsetzbar.

use crate::element::{Element, Motion, base, bounds};
use crate::project::{ProjectError, pack, unpack, write_atomic};
use glam::{Quat, Vec3};
use std::path::Path;

pub const EXTENSION: &str = "blockprefab";
const MAGIC: &[u8; 8] = b"BLOCKPRE";
/// 2: Flüsse und freie Umrisse.
const VERSION: u32 = 2;
const MAX_ELEMENTS: usize = 10_000;

/// Elemente relativ zur Mitte der Unterseite.
#[derive(Clone, Debug, PartialEq)]
pub struct Prefab {
    elements: Vec<Element>,
}

impl Prefab {
    /// `None` bei leerer Auswahl.
    pub fn new(mut elements: Vec<Element>) -> Option<Self> {
        let origin = base(bounds(&elements)?);
        for e in &mut elements {
            e.apply(&Motion::shift(-origin));
            e.set_group(0);
        }
        Some(Self { elements })
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn size(&self) -> Vec3 {
        bounds(&self.elements).map_or(Vec3::ZERO, |(lo, hi)| hi - lo)
    }

    /// Kopien an der Stelle `at`, um `yaw` Grad gedreht, alle in `group`.
    pub fn place(&self, at: Vec3, yaw: f32, group: u32) -> Vec<Element> {
        let rotation = Quat::from_rotation_y(yaw.to_radians());
        let m = Motion { pivot: Vec3::ZERO, rotation, factor: 1.0, offset: at };
        let mut all = self.elements.clone();
        for e in &mut all {
            e.apply(&m);
            e.set_group(group);
        }
        all
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProjectError> {
        pack(MAGIC, VERSION, &self.elements)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProjectError> {
        let elements: Vec<Element> = unpack(&[MAGIC], VERSION, bytes)?;
        if elements.is_empty() || elements.len() > MAX_ELEMENTS || !elements.iter().all(Element::is_valid) {
            return Err(ProjectError::Damaged("prefab".into()));
        }
        Ok(Self { elements })
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        Ok(write_atomic(path, &self.encode()?)?)
    }

    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        Self::decode(&std::fs::read(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GrayObject, Marker, MarkerKind, ObjectKind};

    fn sample() -> Prefab {
        let mut o = GrayObject::new(ObjectKind::Cube, Vec3::new(50.0, 12.0, -30.0));
        o.group = 9;
        let m = Marker::new(MarkerKind::Enemy, Vec3::new(53.0, 12.0, -30.0));
        Prefab::new(vec![Element::Object(o), Element::Marker(m)]).expect("nicht leer")
    }

    #[test]
    fn place_stands_on_the_point_and_rotates_as_a_whole() {
        let p = sample();
        let at = Vec3::new(5.0, 3.0, 7.0);
        for yaw in [0.0, 90.0] {
            let all = p.place(at, yaw, 4);
            assert!((base(bounds(&all).expect("Box")) - at).length() < 1e-3);
            assert!(all.iter().all(|e| e.group() == 4));
            let d = all[1].position() - all[0].position();
            let want = Quat::from_rotation_y(f32::to_radians(yaw)) * Vec3::X * 3.0;
            assert!((d - want).length() < 1e-3, "{d}");
        }
    }

    #[test]
    fn files_roundtrip_and_reject_damage() {
        let p = sample();
        let good = p.encode().expect("kodieren");
        assert_eq!(Prefab::decode(&good).expect("laden"), p);
        assert!(Prefab::new(Vec::new()).is_none());
        for cut in [0, 8, 12, good.len() / 2] {
            assert!(Prefab::decode(&good[..cut]).is_err());
        }
        for i in 12..good.len() {
            let mut b = good.clone();
            b[i] ^= 0x5a;
            let _ = Prefab::decode(&b);
        }
        let bad = Prefab { elements: vec![Element::Object(GrayObject::new(ObjectKind::Cube, Vec3::splat(f32::NAN)))] };
        assert!(Prefab::decode(&bad.encode().expect("kodieren")).is_err());
    }
}
