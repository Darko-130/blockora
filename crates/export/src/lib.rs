//! Export nach Godot 4, Unity und Unreal Engine 5.
//!
//! Die GLB ist für alle drei Engines gleich aufgebaut: glTF schreibt Meter,
//! Y oben und rechtshändige Achsen vor, und jeder Importer rechnet von dort in
//! das eigene System um. Die Heightmaps kennen diese Umrechnung nicht und
//! werden deshalb hier passend zum Ergebnis des jeweiligen Importers gedreht.

pub mod glb;
pub mod guide;
pub mod heightmap;
pub mod import;
pub mod live;

use blockora_core::World;
use blockora_core::project::write_atomic;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub use guide::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Godot,
    Unity,
    Unreal,
}

impl Engine {
    pub const ALL: [Self; 3] = [Self::Godot, Self::Unity, Self::Unreal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Godot => "Godot 4",
            Self::Unity => "Unity",
            Self::Unreal => "Unreal Engine 5",
        }
    }

    pub fn folder_suffix(self) -> &'static str {
        match self {
            Self::Godot => "godot",
            Self::Unity => "unity",
            Self::Unreal => "unreal",
        }
    }

    /// Gültige Heightmap-Auflösungen für eine Weltgröße, beste zuerst.
    pub fn heightmap_resolutions(self, cells: usize) -> Vec<usize> {
        match self {
            Self::Godot => Vec::new(),
            Self::Unity => vec![cells + 1, cells * 2 + 1, cells / 2 + 1],
            Self::Unreal => {
                let sizes = [253, 505, 1009, 2017, 4033];
                let i = sizes.iter().position(|s| *s * 2 > cells).unwrap_or(0);
                sizes[i..(i + 2).min(sizes.len())].to_vec()
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub engine: Engine,
    /// Zielordner; darin entsteht `<name>_<engine>/`.
    pub directory: PathBuf,
    pub name: String,
    /// Terrain auch als Mesh in die GLB schreiben (bei Godot immer).
    pub terrain_mesh: bool,
    /// Nur Unity und Unreal.
    pub heightmap_resolution: usize,
    pub language: Language,
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("glTF: {0}")]
    Gltf(#[from] serde_json::Error),
    #[error("PNG: {0}")]
    Image(#[from] image::ImageError),
    #[error("export exceeds the 4 GiB limit of GLB files")]
    TooLarge,
    #[error("invalid name")]
    Name,
    #[error("unsupported heightmap resolution {0}")]
    Resolution(usize),
}

#[derive(Clone, Debug)]
pub struct ExportReport {
    pub folder: PathBuf,
    pub files: Vec<String>,
    pub triangles: usize,
}

/// Maschinenlesbare Eckdaten für eigene Import-Skripte.
#[derive(Serialize)]
struct Info<'a> {
    generator: &'static str,
    engine: &'static str,
    world_size_m: usize,
    height_min_m: f32,
    height_max_m: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    heightmap: Option<&'a heightmap::Heightmap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    markers: Vec<MarkerInfo<'a>>,
}

/// Marker in Weltkoordinaten der GLB: Meter, Y oben, Drehung um Y in Grad.
#[derive(Serialize)]
struct MarkerInfo<'a> {
    name: String,
    r#type: &'static str,
    tag: &'a str,
    position: [f32; 3],
    yaw_deg: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<[f32; 3]>,
}

/// Macht aus einem Projektnamen einen überall gültigen Dateinamen.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(60)
        .collect();
    s.trim_matches('_').to_owned()
}

/// Führt den Export aus. Blockiert, gehört also in einen Hintergrund-Thread.
/// `progress` erhält Werte von 0 bis 1.
pub fn export(
    world: &World,
    opt: &ExportOptions,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<ExportReport, ExportError> {
    let name = safe_name(&opt.name);
    if name.is_empty() {
        return Err(ExportError::Name);
    }
    let folder = opt.directory.join(format!("{name}_{}", opt.engine.folder_suffix()));
    let mut files = Vec::new();
    let mut write = |file: String, bytes: &[u8]| -> Result<(), ExportError> {
        let path: &Path = &folder.join(&file);
        write_atomic(path, bytes).map_err(|e| ExportError::Io(path.display().to_string(), e))?;
        files.push(file);
        Ok(())
    };
    progress(0.0);
    let with_terrain = opt.terrain_mesh || opt.engine == Engine::Godot;
    let glb =
        glb::build(world, opt.engine, &name, if with_terrain { glb::Part::All } else { glb::Part::Elements }, &|p| {
            progress(p * 0.6)
        })?;
    write(format!("{name}.glb"), &glb.bytes)?;
    progress(0.75);

    let t = &world.terrain;
    let map = match opt.engine {
        Engine::Godot => {
            let mask = heightmap::cell_mask(t, t.cells(), false);
            write(format!("{name}_holes.png"), &heightmap::png8(&mask, t.cells())?)?;
            None
        }
        Engine::Unity | Engine::Unreal => {
            let res = opt.heightmap_resolution;
            if !opt.engine.heightmap_resolutions(t.cells()).contains(&res) {
                return Err(ExportError::Resolution(res));
            }
            let map = if opt.engine == Engine::Unity {
                let map = heightmap::unity(t, res);
                write(format!("{name}_heightmap.raw"), &map.raw_le())?;
                let mask = heightmap::cell_mask(t, res - 1, true);
                write(format!("{name}_holes.png"), &heightmap::png8(&mask, res - 1)?)?;
                map
            } else {
                let map = heightmap::unreal(t, res);
                write(format!("{name}_heightmap.png"), &map.png16()?)?;
                let mask = heightmap::vertex_mask(t, res);
                write(format!("{name}_holes.png"), &heightmap::png8(&mask, res)?)?;
                map
            };
            Some(map)
        }
    };
    progress(0.95);
    let (lo, hi) = t.height_range();
    let info = Info {
        generator: "Blockora",
        engine: opt.engine.name(),
        world_size_m: t.cells(),
        height_min_m: lo,
        height_max_m: hi,
        heightmap: map.as_ref(),
        markers: glb::named_markers(world)
            .map(|(name, m)| MarkerInfo {
                name,
                r#type: m.kind.default_tag(),
                tag: &m.tag,
                position: m.position.to_array(),
                yaw_deg: m.yaw,
                size: m.kind.is_zone().then(|| m.size.to_array()),
            })
            .collect(),
    };
    let zones = world.markers.values().any(|m| m.kind.is_zone());
    if zones && opt.engine == Engine::Godot {
        write("blockora_zones.gd".to_owned(), guide::ZONES_SCRIPT.as_bytes())?;
    }
    write(format!("{name}_info.json"), &serde_json::to_vec_pretty(&info)?)?;
    let text = guide::text(opt, &name, t.cells(), map.as_ref(), with_terrain, !world.markers.is_empty());
    write("IMPORT.md".to_owned(), text.as_bytes())?;
    progress(1.0);
    Ok(ExportReport { folder, files, triangles: glb.triangles })
}
