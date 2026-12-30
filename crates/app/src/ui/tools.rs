//! Linke Leiste: alle Werkzeuge, nach Aufgabe gruppiert.

use super::icons::{self, Icon};
use super::{Cx, theme, widgets};
use crate::editor::{Body, Editor, Tool};
use crate::i18n;
use bevy_egui::egui::{Label, RichText, Ui, Vec2};
use blockora_core::{BrushKind, LandformKind, MarkerKind, ObjectKind, SurfaceKind};

pub const BRUSHES: [Tool; 9] = [
    Tool::Brush(BrushKind::Raise),
    Tool::Brush(BrushKind::Lower),
    Tool::Brush(BrushKind::Smooth),
    Tool::Brush(BrushKind::Flatten),
    Tool::Ramp,
    Tool::Brush(BrushKind::Noise),
    Tool::Brush(BrushKind::CutHole),
    Tool::Brush(BrushKind::FillHole),
    Tool::Road,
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
        Tool::Marker(k) => marker_icon(k),
        Tool::Prefab => icons::PREFAB,
        Tool::Road => icons::ROAD,
        Tool::Measure => icons::MEASURE,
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

pub fn marker_icon(k: MarkerKind) -> Icon {
    match k {
        MarkerKind::Start => icons::START,
        MarkerKind::Enemy => icons::ENEMY,
        MarkerKind::Goal => icons::GOAL,
        MarkerKind::Trigger => icons::TRIGGER,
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
        Tool::Marker(k) => i18n::marker(k),
        Tool::Prefab => "Baustein|Prefab",
        Tool::Road => "Weg|Road",
        Tool::Measure => "Messen|Measure",
        Tool::Generate => "Zufallswelt|Random",
    }
}

/// Erklärung zum gewählten Werkzeug samt seiner Einstellung.
pub fn hint(ed: &Editor) -> &'static str {
    let Tool::Surface(k) = ed.tool else {
        return tip(ed.tool);
    };
    match ed.surface_presets[k as usize].body {
        Body::River => {
            "Punkte anklicken, Doppelklick oder Enter gräbt den Fluss. Er fließt immer zum tieferen Ende|Click points, double-click or Enter digs the river. It always flows to the lower end"
        }
        Body::Lake | Body::Pond => {
            "Klicken gräbt das Becken, Ziehen bestimmt die Größe. Umschalt setzt mehrere|Click to dig the basin, drag to set the size. Shift places several"
        }
        Body::Sea => {
            "Auf die Küste klicken und zum offenen Meer ziehen|Click on the coast and drag towards the open sea"
        }
        Body::Fill => {
            "In eine Senke klicken: Sie füllt sich, bis sie überläuft|Click into a basin: it fills up until it would overflow"
        }
        Body::Area => {
            "Ebene Fläche aufziehen oder klicken, das Gelände bleibt. Umschalt setzt mehrere|Drag out or click a flat area, the terrain stays. Shift places several"
        }
    }
}

/// Kurze Erklärung für Tooltips.
fn tip(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => {
            "Anklicken oder Rahmen aufziehen, Umschalt ergänzt. Doppelklick wählt ein Teil einer Gruppe|Click or drag a frame, Shift adds. Double-click selects one part of a group"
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
        Tool::Surface(_) => "Fluss, See, Teich, Meer oder freie Fläche|River, lake, pond, sea or free area",
        Tool::Object(_) => {
            "Klicken setzt das Objekt. Umschalt setzt mehrere, R dreht|Click to place. Shift places several, R rotates"
        }
        Tool::Marker(MarkerKind::Start) => {
            "Hier beginnt der Testmodus. R dreht, Umschalt setzt mehrere|Test mode begins here. R rotates, Shift places several"
        }
        Tool::Marker(MarkerKind::Trigger) => {
            "Klicken setzt eine Zone, danach Größe und Tag einstellen|Click to place a zone, then set its size and tag"
        }
        Tool::Marker(_) => {
            "Klicken setzt den Marker. Umschalt setzt mehrere, R dreht|Click to place. Shift places several, R rotates"
        }
        Tool::Prefab => {
            "Klicken setzt den Baustein. Umschalt setzt mehrere, R dreht|Click to place. Shift places several, R rotates"
        }
        Tool::Road => {
            "Punkte anklicken, Doppelklick oder Enter legt den Weg an, Rücktaste nimmt den letzten Punkt zurück|Click points, double-click or Enter builds the road, Backspace removes the last point"
        }
        Tool::Measure => {
            "Von einem Punkt zum anderen ziehen: Abstand, Steigung und Sprungweite|Drag from one point to another: distance, slope and jump range"
        }
        Tool::Generate => "Erzeugt eine komplette Landschaft aus einem Seed|Creates a complete landscape from a seed",
    }
}

fn group(ui: &mut Ui, cx: &mut Cx, title: &'static str, columns: usize, tools: impl Iterator<Item = (Tool, String)>) {
    if !title.is_empty() {
        widgets::section(ui, cx.lang.t(title));
    }
    const GAP: f32 = 2.0;
    let width = (ui.available_width() - (columns - 1) as f32 * GAP) / columns as f32;
    let tools: Vec<_> = tools.collect();
    for line in tools.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            for (tool, key) in line {
                let r = widgets::tile(ui, icon(*tool), cx.lang.t(name(*tool)), cx.ed.tool == *tool, width);
                let tip = format!("{}  ({key})\n{}", cx.lang.t(name(*tool)), cx.lang.t(tip(*tool)));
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
    group(
        ui,
        cx,
        "",
        3,
        [(Tool::Select, "Q".into()), (Tool::Measure, "M".into()), (Tool::Generate, "G".into())].into_iter(),
    );
    group(ui, cx, "Terrain|Terrain", 4, BRUSHES.into_iter().enumerate().map(|(i, t)| (t, format!("{}", i + 1))));
    let forms = LandformKind::ALL.into_iter().enumerate();
    group(
        ui,
        cx,
        "Landschaftsformen|Landforms",
        4,
        forms.map(|(i, k)| (Tool::Form(k), format!("{shift} + {}", i + 1))),
    );
    let surfaces = SurfaceKind::ALL.into_iter().enumerate();
    group(ui, cx, "Flächen|Surfaces", 4, surfaces.map(|(i, k)| (Tool::Surface(k), format!("Alt + {}", i + 1))));
    let objects = ObjectKind::ALL.into_iter().enumerate();
    group(ui, cx, "Objekte|Objects", 4, objects.map(|(i, k)| (Tool::Object(k), format!("{ctrl} + {}", i + 1))));
    let markers = MarkerKind::ALL.into_iter().enumerate();
    group(ui, cx, "Spielmarker|Gameplay", 4, markers.map(|(i, k)| (Tool::Marker(k), format!("Alt + {}", i + 5))));
    prefabs(ui, cx);
}

fn prefabs(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    widgets::section(ui, lang.t("Eigene Bausteine|Your prefabs"));
    if cx.ed.prefabs.is_empty() {
        let text = lang.t(
            "Etwas auswählen und rechts „Als Baustein speichern“|Select something, then “Save as prefab” on the right",
        );
        ui.add(Label::new(RichText::new(text).small().color(theme::WEAK)).wrap());
    }
    let mut choose = None;
    for name in &cx.ed.prefabs {
        let on = cx.ed.tool == Tool::Prefab && cx.ed.prefab.as_ref().is_some_and(|(n, _)| n == name);
        if widgets::row(ui, icons::PREFAB, &name.replace('_', " "), on).clicked() {
            choose = Some(name.clone());
        }
    }
    if let Some(name) = choose {
        cx.ed.choose_prefab(&name, cx.set);
    }
}
