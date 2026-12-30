//! Dauerhafte Einstellungen und die Ordner nach XDG-Standard.

use crate::i18n::Lang;
use bevy::prelude::Resource;
use blockora_core::project::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub snap: bool,
    pub grid: f32,
    pub angle_snap: f32,
    pub shadows: bool,
    pub ground_grid: bool,
    pub autosave_minutes: u32,
    pub recent: Vec<PathBuf>,
    pub last_dir: Option<PathBuf>,
    pub export_dir: Option<PathBuf>,
    /// Zuletzt verbundenes Godot-Projekt.
    pub godot_project: Option<PathBuf>,
    /// KI-Agenten dürfen die offene Welt bearbeiten.
    pub agents: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::from_env(),
            snap: true,
            grid: 0.5,
            angle_snap: 15.0,
            shadows: true,
            ground_grid: true,
            autosave_minutes: 2,
            recent: Vec::new(),
            last_dir: None,
            export_dir: None,
            godot_project: None,
            agents: false,
        }
    }
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
        .join("blockora")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn file() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("settings.json")
}

pub fn autosave_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("autosave")
}

/// Hier liegen eigene Bausteine, für alle Projekte gemeinsam.
pub fn prefab_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("prefabs")
}

/// Für Sockets: gehört dem Benutzer und verschwindet beim Abmelden.
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map_or_else(|| xdg("XDG_DATA_HOME", ".local/share").join("run"), |p| p.join("blockora"))
}

impl Settings {
    /// Fehlende oder kaputte Einstellungen sind kein Fehler, dann gelten die Vorgaben.
    pub fn load() -> Self {
        let mut s: Self = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.grid = if s.grid.is_finite() { s.grid.clamp(0.05, 50.0) } else { 0.5 };
        s.angle_snap = if s.angle_snap.is_finite() { s.angle_snap.clamp(1.0, 90.0) } else { 15.0 };
        s.autosave_minutes = s.autosave_minutes.clamp(1, 60);
        s
    }

    pub fn store(&self) {
        let result =
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other).and_then(|b| write_atomic(&file(), &b));
        if let Err(e) = result {
            bevy::log::warn!("settings not saved: {e}");
        }
    }

    pub fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(6);
        self.last_dir = path.parent().map(Path::to_owned);
    }
}
