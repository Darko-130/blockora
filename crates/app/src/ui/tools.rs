//! Linke Leiste: alle Werkzeuge, nach Aufgabe gruppiert.

use super::icons::{self, Icon};
use super::{Cx, widgets};
use crate::editor::Tool;
use crate::i18n;
use bevy_egui::egui::{Ui, Vec2};
use blockora_core::{BrushKind, LandformKind, ObjectKind, SurfaceKind};

pub const BRUSHES: [Tool; 8] = [
    Tool::Brush(BrushKind::Raise),
    Tool::Brush(BrushKind::Lower),
    Tool::Brush(BrushKind::Smooth),
    Tool::Brush(BrushKind::Flatten),
    Tool::Ramp,
    Tool::Brush(BrushKind::Noise),
    Tool::Brush(BrushKind::CutHole),
    Tool::Brush(BrushKind::FillHole),
];

pub fn icon(tool: Tool) -> Icon {
    match tool {
        Tool::Select => icons::SELECT,
        Tool::Brush(k) => match k {
            BrushKind::Raise => icons::RAISE,
            BrushKind::Lower => icons::LOWER,
            BrushKind::Smooth => icons::SMOOTH,
            BrushKind::Flatten => icons::FLATTEN,
            BrushKind::Noise => icons::NOISE,
            BrushKind::CutHole => icons::HOLE,
            BrushKind::FillHole => icons::FILL,
        },
        Tool::Ramp => icons::SLOPE,
        Tool::Form(k) => match k {
            LandformKind::Mountain => icons::MOUNTAIN,
            LandformKind::Hill => icons::HILL,
            LandformKind::Valley => icons::VALLEY,
            LandformKind::Canyon => icons::CANYON,
            LandformKind::Crater => icons::CRATER,
            LandformKind::Plateau => icons::PLATEAU,
            LandformKind::Island => icons::ISLAND,
            LandformKind::Riverbed => icons::RIVER,
        },
        Tool::Surface(k) => surface_icon(k),
        Tool::Object(k) => object_icon(k),
        Tool::Generate => icons::DICE,
    }
}

pub fn surface_icon(k: SurfaceKind) -> Icon {
    match k {
        SurfaceKind::Water => icons::WATER,
        SurfaceKind::Lava => icons::LAVA,
        SurfaceKind::Swamp => icons::SWAMP,
        SurfaceKind::Ice => icons::ICE,
    }
}

pub fn object_icon(k: ObjectKind) -> Icon {
    match k {
        ObjectKind::Cube => icons::CUBE,
        ObjectKind::Ramp => icons::WEDGE,
        ObjectKind::Stairs => icons::STAIRS,
        ObjectKind::Cylinder => icons::CYLINDER,
        ObjectKind::Wall => icons::WALL,
        ObjectKind::Arch => icons::ARCH,
        ObjectKind::Bridge => icons::BRIDGE,
    }
}

pub fn name(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "Auswahl|Select",
        Tool::Brush(k) => i18n::brush(k),
        Tool::Ramp => "Rampe|Ramp",
        Tool::Form(k) => i18n::landform(k),
        Tool::Surface(k) => i18n::surface(k),
        Tool::Object(k) => i18n::object(k),
        Tool::Generate => "Zufallswelt|Random",
    }
}

/// Kurze Erklärung für Tooltip und Statusleiste.
pub fn hint(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => {
            "Objekte und Flächen anklicken, dann verschieben, drehen oder skalieren|Click objects and surfaces, then move, rotate or scale them"
        }
        Tool::Brush(k) => match k {
            BrushKind::Raise => {
                "Ziehen hebt das Terrain an. Strg kehrt um, Umschalt glättet|Drag to raise terrain. Ctrl inverts, Shift smooths"
            }
            BrushKind::Lower => {
                "Ziehen senkt das Terrain ab. Strg kehrt um, Umschalt glättet|Drag to lower terrain. Ctrl inverts, Shift smooths"
            }
            BrushKind::Smooth => "Ziehen glättet Kanten und Unebenheiten|Drag to smooth edges and bumps",
            BrushKind::Flatten => {
                "Ziehen gleicht das Terrain an die Höhe des ersten Klicks an|Drag to level terrain to the height of the first click"
            }
            BrushKind::Noise => {
                "Ziehen macht das Terrain uneben. Umschalt glättet|Drag to roughen terrain. Shift smooths"
            }
            BrushKind::CutHole => {
                "Schneidet echte Öffnungen ins Terrain. Strg füllt sie wieder|Cuts real openings into the terrain. Ctrl fills them"
            }
            BrushKind::FillHole => {
                "Schließt Löcher im Terrain. Strg schneidet neue|Closes holes in the terrain. Ctrl cuts new ones"
            }
        },
        Tool::Ramp => "Vom Startpunkt zum Endpunkt ziehen|Drag from the start point to the end point",
        Tool::Form(k) if k.is_elongated() => {
            "Klicken setzt die Form, Ziehen bestimmt die Richtung|Click to place, drag to set the direction"
        }
        Tool::Form(_) => {
            "Klicken setzt die Form. Strg + Mausrad ändert die Größe|Click to place. Ctrl + wheel changes the size"
        }
        Tool::Surface(_) => {
            "Fläche aufziehen oder klicken, Senken werden gefüllt. Umschalt setzt mehrere|Drag out an area or click, basins get filled. Shift places several"
        }
        Tool::Object(_) => {
            "Klicken setzt das Objekt. Umschalt setzt mehrere, R dreht|Click to place. Shift places several, R rotates"
        }
        Tool::Generate => "Erzeugt eine komplette Landschaft aus einem Seed|Creates a complete landscape from a seed",
    }
}

fn group(ui: &mut Ui, cx: &mut Cx, title: &'static str, tools: impl Iterator<Item = (Tool, String)>) {
    if !title.is_empty() {
        widgets::section(ui, cx.lang.t(title));
    }
    const GAP: f32 = 4.0;
    let width = (ui.available_width() - 2.0 * GAP) / 3.0;
    let tools: Vec<_> = tools.collect();
    for line in tools.chunks(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            for (tool, key) in line {
                let r = widgets::tile(ui, icon(*tool), cx.lang.t(name(*tool)), cx.ed.tool == *tool, width);
                let tip = format!("{}  ({key})\n{}", cx.lang.t(name(*tool)), cx.lang.t(hint(*tool)));
                if r.on_hover_text(tip).clicked() {
                    cx.ed.set_tool(*tool);
                }
            }
        });
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let shift = cx.lang.t("Umschalt|Shift");
    let ctrl = cx.lang.t("Strg|Ctrl");
    group(ui, cx, "", [(Tool::Select, "Q".into()), (Tool::Generate, "G".into())].into_iter());
    group(ui, cx, "Terrain|Terrain", BRUSHES.into_iter().enumerate().map(|(i, t)| (t, format!("{}", i + 1))));
    let forms = LandformKind::ALL.into_iter().enumerate();
    group(ui, cx, "Landschaftsformen|Landforms", forms.map(|(i, k)| (Tool::Form(k), format!("{shift} + {}", i + 1))));
    let surfaces = SurfaceKind::ALL.into_iter().enumerate();
    group(ui, cx, "Flächen|Surfaces", surfaces.map(|(i, k)| (Tool::Surface(k), format!("Alt + {}", i + 1))));
    let objects = ObjectKind::ALL.into_iter().enumerate();
    group(ui, cx, "Objekte|Objects", objects.map(|(i, k)| (Tool::Object(k), format!("{ctrl} + {}", i + 1))));
}
