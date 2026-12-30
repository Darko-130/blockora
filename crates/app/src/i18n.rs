//! Zweisprachige Texte. Jeder Text steht einmal als `"Deutsch|English"` im
//! Code, eine fehlende Übersetzung fällt dadurch sofort auf.

use crate::editor::Body;
use blockora_core::project::ProjectError;
use blockora_core::{BrushKind, LandformKind, MarkerKind, ObjectKind, Surface, SurfaceKind, SurfaceShape};
use blockora_export::{ExportError, import::ImportError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    De,
    En,
}

impl Lang {
    pub fn t(self, text: &'static str) -> &'static str {
        match text.split_once('|') {
            Some((de, en)) => match self {
                Lang::De => de,
                Lang::En => en,
            },
            None => text,
        }
    }

    pub fn from_env() -> Self {
        let l = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .unwrap_or_default();
        if l.starts_with("de") { Lang::De } else { Lang::En }
    }

    pub fn export(self) -> blockora_export::Language {
        match self {
            Lang::De => blockora_export::Language::German,
            Lang::En => blockora_export::Language::English,
        }
    }

    pub fn io_error(self, e: &std::io::Error) -> String {
        use std::io::ErrorKind as K;
        let known = match e.kind() {
            K::NotFound => "Datei oder Ordner nicht gefunden|File or folder not found",
            K::PermissionDenied => "Keine Berechtigung|Permission denied",
            K::StorageFull => "Kein Speicherplatz mehr frei|No space left on device",
            K::ReadOnlyFilesystem => "Dateisystem ist schreibgeschützt|File system is read-only",
            K::NotADirectory => "Der Zielpfad ist kein Ordner|The target path is not a folder",
            _ => return e.to_string(),
        };
        self.t(known).to_owned()
    }

    pub fn project_error(self, e: &ProjectError) -> String {
        match e {
            ProjectError::Io(e) => self.io_error(e),
            ProjectError::NotAProject => {
                self.t("Das ist keine Blockora-Projektdatei|This is not a Blockora project file").into()
            }
            ProjectError::TooNew(_) => self
                .t("Die Datei stammt aus einer neueren Version von Blockora|The file was made by a newer version of Blockora")
                .into(),
            ProjectError::Damaged(d) => {
                format!("{} ({d})", self.t("Die Datei ist beschädigt|The file is damaged"))
            }
        }
    }

    pub fn import_error(self, e: &ImportError) -> String {
        match e {
            ImportError::Io(e) => self.io_error(e),
            ImportError::NotSquare => self
                .t("RAW-Dateien müssen quadratisch sein, mit 16 Bit je Punkt|RAW files must be square, with 16 bits per point")
                .into(),
            ImportError::Size => {
                self.t("Das Bild ist zu klein oder zu groß|The image is too small or too large").into()
            }
            ImportError::Format(d) => {
                format!("{} ({d})", self.t("Keine lesbare Heightmap|Not a readable heightmap"))
            }
        }
    }

    pub fn export_error(self, e: &ExportError) -> String {
        match e {
            ExportError::Io(path, e) => format!("{}: {path}", self.io_error(e)),
            ExportError::TooLarge => {
                self.t("Die Welt ist zu groß für eine GLB-Datei|The world is too large for a GLB file").into()
            }
            ExportError::Name => self.t("Bitte einen Namen angeben|Please enter a name").into(),
            other => other.to_string(),
        }
    }
}

pub fn brush(k: BrushKind) -> &'static str {
    match k {
        BrushKind::Raise => "Anheben|Raise",
        BrushKind::Lower => "Absenken|Lower",
        BrushKind::Smooth => "Glätten|Smooth",
        BrushKind::Flatten => "Einebnen|Flatten",
        BrushKind::Noise => "Rauschen|Noise",
        BrushKind::CutHole => "Loch|Hole",
        BrushKind::FillHole => "Füllen|Fill",
    }
}

pub fn landform(k: LandformKind) -> &'static str {
    match k {
        LandformKind::Mountain => "Berg|Mountain",
        LandformKind::Hill => "Hügel|Hill",
        LandformKind::Valley => "Tal|Valley",
        LandformKind::Canyon => "Schlucht|Canyon",
        LandformKind::Crater => "Krater|Crater",
        LandformKind::Plateau => "Plateau|Plateau",
        LandformKind::Island => "Insel|Island",
        LandformKind::Riverbed => "Flussbett|Riverbed",
    }
}

pub fn surface(k: SurfaceKind) -> &'static str {
    match k {
        SurfaceKind::Water => "Wasser|Water",
        SurfaceKind::Lava => "Lava|Lava",
        SurfaceKind::Swamp => "Sumpf|Swamp",
        SurfaceKind::Ice => "Eis|Ice",
    }
}

pub const RIVER: &str = "Fluss|River";
pub const LAKE: &str = "See|Lake";
pub const POND: &str = "Teich|Pond";
pub const SEA: &str = "Meer|Sea";
pub const FILL: &str = "Senke füllen|Fill basin";

pub fn body(b: Body) -> &'static str {
    match b {
        Body::River => RIVER,
        Body::Lake => LAKE,
        Body::Pond => POND,
        Body::Sea => SEA,
        Body::Fill => "Senke|Basin",
        Body::Area => "Fläche|Area",
    }
}

/// Name einer gesetzten Fläche, bei Flüssen mit Zusatz.
pub fn surface_name(lang: Lang, s: &Surface) -> String {
    let kind = lang.t(surface(s.kind));
    if s.shape == SurfaceShape::River { format!("{kind} · {}", lang.t(RIVER)) } else { kind.to_owned() }
}

pub fn object(k: ObjectKind) -> &'static str {
    match k {
        ObjectKind::Cube => "Würfel|Cube",
        ObjectKind::Ramp => "Rampe|Ramp",
        ObjectKind::Stairs => "Treppe|Stairs",
        ObjectKind::Cylinder => "Zylinder|Cylinder",
        ObjectKind::Wall => "Wand|Wall",
        ObjectKind::Arch => "Bogen|Arch",
        ObjectKind::Bridge => "Brücke|Bridge",
    }
}

pub fn marker(k: MarkerKind) -> &'static str {
    match k {
        MarkerKind::Start => "Startpunkt|Start",
        MarkerKind::Enemy => "Gegner|Enemy",
        MarkerKind::Goal => "Ziel|Goal",
        MarkerKind::Trigger => "Auslöser|Trigger",
    }
}
