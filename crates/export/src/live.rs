//! Live-Verbindung zu einem Godot-Projekt.
//!
//! Godot braucht für 1 × 1 km Terrain mit Kollision viele Sekunden. Deshalb liegt
//! jede Terrain-Kachel in einer eigenen Datei, und nur geänderte Dateien werden
//! geschrieben. Das Plugin im Projekt lässt genau diese neu importieren.
//!
//! ```text
//! <Projekt>/addons/blockora/…            Plugin
//! <Projekt>/blockora/<Name>.tscn         diese Szene kommt ins Spiel
//! <Projekt>/blockora/<Name>/*.glb        Kacheln und alles Übrige
//! ```

use crate::glb::{self, Part};
use crate::{Engine, ExportError, safe_name};
use blockora_core::World;
use blockora_core::project::write_atomic;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

/// Version des Plugins ist die von Blockora; sie stehen im selben Repository.
const PLUGIN: [(&str, &str); 3] = [
    ("plugin.cfg", include_str!("../../../godot/addons/blockora/plugin.cfg")),
    ("plugin.gd", include_str!("../../../godot/addons/blockora/plugin.gd")),
    ("import_zones.gd", include_str!("../../../godot/addons/blockora/import_zones.gd")),
];

pub fn is_project(dir: &Path) -> bool {
    dir.join("project.godot").is_file()
}

/// Ist das Plugin in den Projekteinstellungen eingeschaltet?
pub fn plugin_enabled(project: &Path) -> bool {
    std::fs::read_to_string(project.join("project.godot"))
        .is_ok_and(|s| s.lines().any(|l| l.starts_with("enabled=") && l.contains("res://addons/blockora/plugin.cfg")))
}

pub fn scene_path(project: &Path, name: &str) -> PathBuf {
    project.join("blockora").join(format!("{}.tscn", safe_name(name)))
}

fn write_changed(path: &Path, bytes: &[u8]) -> Result<bool, ExportError> {
    // Gleiche Länge zuerst prüfen, das erspart meist das Lesen.
    let same = path.metadata().is_ok_and(|m| m.len() == bytes.len() as u64)
        && std::fs::read(path).is_ok_and(|old| old == bytes);
    if !same {
        write_atomic(path, bytes).map_err(|e| ExportError::Io(path.display().to_string(), e))?;
    }
    Ok(!same)
}

/// Legt das Plugin ins Projekt oder bringt es auf den Stand dieser Version.
pub fn install_plugin(project: &Path) -> Result<(), ExportError> {
    if !is_project(project) {
        let e = io::Error::from(io::ErrorKind::NotFound);
        return Err(ExportError::Io(project.join("project.godot").display().to_string(), e));
    }
    for (file, text) in PLUGIN {
        write_changed(&project.join("addons/blockora").join(file), text.as_bytes())?;
    }
    Ok(())
}

/// Bringt die Dateien im Projekt auf den Stand der Welt. Ergebnis: Anzahl geänderter Dateien.
pub fn sync(world: &World, project: &Path, name: &str, progress: &(dyn Fn(f32) + Sync)) -> Result<usize, ExportError> {
    let name = safe_name(name);
    if name.is_empty() {
        return Err(ExportError::Name);
    }
    let folder = project.join("blockora").join(&name);
    let n = glb::tiles_per_side(world);
    let mut parts = vec![("elements".to_owned(), Part::Elements)];
    parts.extend((0..n * n).map(|i| (format!("terrain_{:02}_{:02}", i % n, i / n), Part::Tile(i % n, i / n))));
    let done = std::sync::atomic::AtomicUsize::new(0);
    let changed: Vec<bool> = parts
        .par_iter()
        .map(|(file, part)| {
            let glb = glb::build(world, Engine::Godot, file, *part, &|_| {})?;
            let changed = write_changed(&folder.join(format!("{file}.glb")), &glb.bytes)?;
            let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            progress(k as f32 / parts.len() as f32);
            Ok(changed)
        })
        .collect::<Result<_, ExportError>>()?;
    let files: BTreeSet<String> = parts.into_iter().map(|(f, _)| f).collect();
    // Die Szene zuletzt: Sie verweist auf alle anderen Dateien.
    let scene = write_changed(&scene_path(project, &name), scene(&name, &files).as_bytes())?;
    remove_old_tiles(&folder, &files);
    Ok(changed.into_iter().filter(|c| *c).count() + usize::from(scene))
}

fn scene(name: &str, files: &BTreeSet<String>) -> String {
    let mut s = format!("[gd_scene load_steps={} format=3]\n\n", files.len() + 1);
    // Schreiben in einen String kann nicht fehlschlagen.
    for f in files {
        let _ = writeln!(s, "[ext_resource type=\"PackedScene\" path=\"res://blockora/{name}/{f}.glb\" id=\"{f}\"]");
    }
    let _ = writeln!(s, "\n[node name=\"{name}\" type=\"Node3D\"]");
    for f in files {
        let _ = writeln!(s, "\n[node name=\"{f}\" parent=\".\" instance=ExtResource(\"{f}\")]");
    }
    s
}

/// Nach dem Wechsel auf eine kleinere Welt bleiben sonst Kacheln liegen.
fn remove_old_tiles(folder: &Path, files: &BTreeSet<String>) {
    let Ok(dir) = std::fs::read_dir(folder) else {
        return;
    };
    for path in dir.flatten().map(|e| e.path()) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = name.trim_end_matches(".import").trim_end_matches(".glb");
        if stem.starts_with("terrain_") && stem.len() < name.len() && !files.contains(stem) {
            // Übrige Kacheln stören nicht, die Szene verweist nicht mehr auf sie.
            let _ = std::fs::remove_file(path);
        }
    }
}
