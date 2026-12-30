//! Projektdateien (`.blockora`): Kennung, Version, dann komprimiertes MessagePack.
//!
//! Beim Laden wird jeder Wert geprüft. Beschädigte Dateien ergeben eine
//! Fehlermeldung, nie einen Absturz.

use crate::document::World;
use crate::element::ElementId;
use crate::marker::Marker;
use crate::object::GrayObject;
use crate::surface::Surface;
use crate::terrain::{MAX_HEIGHT, MIN_HEIGHT, Terrain, WORLD_SIZES};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "blockora";
const MAGIC: &[u8; 8] = b"BLOCKORA";
/// Kennung und Endung der ersten Fassung; solche Dateien bleiben lesbar.
pub const OLD_EXTENSION: &str = "grauwelt";
const OLD_MAGIC: &[u8; 8] = b"GRAUWELT";
/// 2: Marker und Gruppen. 3: Flüsse und freie Umrisse. Ältere Dateien bleiben lesbar.
const VERSION: u32 = 3;
/// Mehr braucht auch die größte Welt nicht; schützt vor präparierten Dateien.
const MAX_UNPACKED: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("not a Blockora project file")]
    NotAProject,
    #[error("file was written by a newer version (format {0})")]
    TooNew(u32),
    #[error("file is damaged: {0}")]
    Damaged(String),
}

#[derive(Serialize)]
struct FileRef<'a> {
    cells: u32,
    #[serde(with = "serde_bytes")]
    heights: Vec<u8>,
    #[serde(with = "serde_bytes")]
    holes: &'a [u8],
    surfaces: &'a BTreeMap<u32, Surface>,
    objects: &'a BTreeMap<u32, GrayObject>,
    markers: &'a BTreeMap<u32, Marker>,
}

#[derive(Deserialize)]
struct FileOwned {
    cells: u32,
    #[serde(with = "serde_bytes")]
    heights: Vec<u8>,
    #[serde(with = "serde_bytes")]
    holes: Vec<u8>,
    surfaces: BTreeMap<u32, Surface>,
    objects: BTreeMap<u32, GrayObject>,
    #[serde(default)]
    markers: BTreeMap<u32, Marker>,
}

/// Kennung, Version, dann komprimiertes MessagePack.
pub(crate) fn pack(magic: &[u8; 8], version: u32, data: &impl Serialize) -> Result<Vec<u8>, ProjectError> {
    let packed = rmp_serde::to_vec_named(data).map_err(|e| ProjectError::Damaged(e.to_string()))?;
    let mut out = magic.to_vec();
    out.extend(version.to_le_bytes());
    let mut z = DeflateEncoder::new(out, Compression::fast());
    z.write_all(&packed)?;
    Ok(z.finish()?)
}

pub(crate) fn unpack<T: DeserializeOwned>(magics: &[&[u8; 8]], newest: u32, bytes: &[u8]) -> Result<T, ProjectError> {
    let rest = magics.iter().find_map(|m| bytes.strip_prefix(*m)).ok_or(ProjectError::NotAProject)?;
    let (version, body) =
        rest.split_first_chunk::<4>().ok_or_else(|| ProjectError::Damaged("truncated header".into()))?;
    let version = u32::from_le_bytes(*version);
    if version > newest {
        return Err(ProjectError::TooNew(version));
    }
    let mut packed = Vec::new();
    DeflateDecoder::new(body)
        .take(MAX_UNPACKED)
        .read_to_end(&mut packed)
        .map_err(|e| ProjectError::Damaged(e.to_string()))?;
    rmp_serde::from_slice(&packed).map_err(|e| ProjectError::Damaged(e.to_string()))
}

pub fn encode(world: &World) -> Result<Vec<u8>, ProjectError> {
    let t = &world.terrain;
    let data = FileRef {
        cells: t.cells() as u32,
        heights: t.heights.iter().flat_map(|h| h.to_le_bytes()).collect(),
        holes: &t.holes,
        surfaces: &world.surfaces,
        objects: &world.objects,
        markers: &world.markers,
    };
    pack(MAGIC, VERSION, &data)
}

pub fn decode(bytes: &[u8]) -> Result<World, ProjectError> {
    validate(unpack(&[MAGIC, OLD_MAGIC], VERSION, bytes)?)
}

fn validate(f: FileOwned) -> Result<World, ProjectError> {
    let bad = |what: &str| ProjectError::Damaged(what.to_owned());
    let cells = f.cells as usize;
    if !WORLD_SIZES.contains(&cells) {
        return Err(bad("world size"));
    }
    let heights: Vec<f32> = f.heights.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    if !heights.iter().all(|h| (MIN_HEIGHT..=MAX_HEIGHT).contains(h)) {
        return Err(bad("terrain height"));
    }
    let terrain = Terrain::from_parts(cells, heights, f.holes).ok_or_else(|| bad("terrain data size"))?;
    let world = World { terrain, surfaces: f.surfaces, objects: f.objects, markers: f.markers };
    for (id, _) in world.elements() {
        if !world.element(id).is_some_and(|e| e.is_valid()) {
            return Err(bad(match id {
                ElementId::Object(_) => "object",
                ElementId::Surface(_) => "surface",
                ElementId::Marker(_) => "marker",
            }));
        }
    }
    Ok(world)
}

pub fn load(path: &Path) -> Result<World, ProjectError> {
    decode(&fs::read(path)?)
}

/// Speichert atomar: erst in eine Nachbardatei, dann umbenennen. Ein Absturz
/// oder eine volle Platte zerstört nie den letzten guten Stand.
pub fn save(path: &Path, world: &World) -> Result<(), ProjectError> {
    write_atomic(path, &encode(world)?)?;
    Ok(())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ObjectKind;
    use crate::surface::SurfaceKind;
    use crate::{GeneratorParams, MarkerKind, generator};
    use glam::{Quat, Vec2, Vec3};

    fn sample() -> World {
        let mut w = World::new(256, 0.0);
        w.terrain = generator::generate(256, &GeneratorParams::default());
        w.terrain.set_hole(3, 4, true);
        let mut s = Surface::new(SurfaceKind::Lava, Vec3::Y, Vec2::splat(9.0));
        s.tag = "heiß & gefährlich".into();
        w.surfaces.insert(4, s);
        let mut o = GrayObject::new(ObjectKind::Stairs, Vec3::ONE);
        o.rotation = Quat::from_rotation_y(1.0);
        o.group = 12;
        w.objects.insert(9, o);
        w.markers.insert(10, Marker::new(MarkerKind::Trigger, Vec3::X));
        w
    }

    #[test]
    fn roundtrip_via_file() {
        let w = sample();
        let dir = std::env::temp_dir().join(format!("blockora-test-{}", std::process::id()));
        let path = dir.join("welt.blockora");
        save(&path, &w).expect("speichern");
        save(&path, &w).expect("überschreiben");
        assert_eq!(load(&path).expect("laden"), w);
        assert_eq!(fs::read_dir(&dir).expect("Ordner").count(), 1);
        fs::remove_dir_all(dir).expect("aufräumen");
    }

    #[test]
    fn files_with_the_old_name_still_open() {
        let w = sample();
        let mut old = encode(&w).expect("kodieren");
        old[..8].copy_from_slice(OLD_MAGIC);
        assert_eq!(decode(&old).expect("laden"), w);
    }

    /// Datei der Fassung 0.1.0, damals geschrieben: ohne Marker und Gruppen.
    #[test]
    fn version_1_files_still_open() {
        let w = load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v0.1.0.blockora"))).expect("laden");
        assert_eq!((w.terrain.cells(), w.objects.len(), w.surfaces.len(), w.markers.len()), (256, 2, 2, 0));
        assert!(w.elements().all(|(_, group)| group == 0));
        assert_eq!(decode(&encode(&w).expect("kodieren")).expect("laden"), w);
    }

    #[test]
    fn damaged_files_give_errors() {
        let good = encode(&sample()).expect("kodieren");
        assert!(matches!(decode(b"hallo"), Err(ProjectError::NotAProject)));
        assert!(matches!(decode(b""), Err(ProjectError::NotAProject)));
        for cut in [8, 10, 12, 100, good.len() / 2, good.len() - 5] {
            assert!(decode(&good[..cut]).is_err());
        }
        let mut newer = good.clone();
        newer[8] = 99;
        assert!(matches!(decode(&newer), Err(ProjectError::TooNew(99))));
        for i in (12..good.len()).step_by(good.len() / 60) {
            let mut b = good.clone();
            b[i] ^= 0x5a;
            let _ = decode(&b); // darf scheitern, aber nicht abstürzen
        }
    }

    #[test]
    fn invalid_values_are_rejected() {
        let mut w = sample();
        w.terrain.heights[5] = f32::NAN;
        assert!(decode(&encode(&w).expect("kodieren")).is_err());
        let mut w = sample();
        for o in w.objects.values_mut() {
            o.size.x = f32::INFINITY;
        }
        assert!(decode(&encode(&w).expect("kodieren")).is_err());
    }
}
