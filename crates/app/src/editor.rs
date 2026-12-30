//! Zustand des Editors und alle Aktionen, die nicht zur Darstellung gehören.

use crate::jobs::{Done, Jobs};
use crate::physics::Physics;
use crate::settings::{Settings, autosave_dir, prefab_dir};
use crate::ui::file_dialog::FileDialog;
use bevy::prelude::Resource;
use bevy_egui::egui::{Pos2, TextureHandle};
use blockora_core::element::{base, bounds};
use blockora_core::landform::SEABED_DEPTH;
use blockora_core::object::{MAX_SIZE, MIN_SIZE};
use blockora_core::{
    BrushKind, Coast, Document, Element, ElementId, GeneratorParams, GrayObject, GridRect, Lake, Landform,
    LandformKind, Marker, MarkerKind, Motion, ObjectKind, Prefab, River, Road, Sea, Surface, SurfaceKind, SurfaceShape,
    Terrain, World, generator, prefab, project, water,
};
use blockora_export::import::{self, Placement, Source};
use blockora_export::{Engine, ExportOptions, live};
use glam::{EulerRot, Quat, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Brush(BrushKind),
    Ramp,
    Form(LandformKind),
    Surface(SurfaceKind),
    Object(ObjectKind),
    Marker(MarkerKind),
    Prefab,
    Road,
    Measure,
    Generate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoMode {
    Move,
    Rotate,
    Scale,
}

/// Vorgänge, die ungespeicherte Änderungen verwerfen würden.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    New { cells: usize, ocean: bool },
    ShowNew,
    ShowOpen,
    ShowImport,
    Open(PathBuf),
    Quit,
}

pub enum Dialog {
    New { cells: usize, ocean: bool },
    Unsaved(Action),
    File(FileDialog),
    Export(ExportForm),
    Recover(Vec<PathBuf>),
    SavePrefab { name: String },
    DeletePrefab { name: String },
    Import(Box<ImportForm>),
    Godot(GodotForm),
    Agent,
    Help,
}

pub struct ExportForm {
    pub engine: Engine,
    pub name: String,
    pub directory: PathBuf,
    pub terrain_mesh: bool,
    pub resolution: usize,
}

/// Eingelesene Heightmap mit den Einstellungen für die neue Welt.
pub struct ImportForm {
    pub name: String,
    pub source: Arc<Source>,
    pub place: Placement,
    pub sea: bool,
    pub sea_level: f32,
    /// Vorschaubild und die Einstellung, zu der es gehört.
    pub preview: Option<(bool, TextureHandle)>,
}

pub struct GodotForm {
    pub project: Option<PathBuf>,
    pub name: String,
}

/// Laufende Verbindung zu einem Godot-Projekt.
pub struct Live {
    pub project: PathBuf,
    pub name: String,
    /// Stand des Dokuments, der in Godot angekommen ist.
    pub synced: Option<u64>,
    running: bool,
    last: Option<Instant>,
    seen: (u64, Instant),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub since: Instant,
}

/// Was das Flächen-Werkzeug anlegt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    River,
    Lake,
    Pond,
    Sea,
    /// Vorhandene Senke bis zum Überlauf füllen.
    Fill,
    /// Ebene Fläche, das Gelände bleibt unverändert.
    Area,
}

/// Vorgaben für neue Flächen, je Typ.
#[derive(Clone)]
pub struct SurfacePreset {
    pub body: Body,
    pub shape: SurfaceShape,
    pub offset: f32,
    pub color: [u8; 3],
    pub tag: String,
}

/// Laufende Mausaktion in der 3D-Ansicht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    None,
    Stroke {
        last: Vec2,
    },
    Ramp {
        from: Vec3,
    },
    Form {
        at: Vec3,
    },
    Surface {
        from: Vec3,
    },
    Gizmo(crate::gizmo::GizmoDrag),
    /// Klick oder Auswahlrahmen, je nachdem, wie weit gezogen wird.
    Select {
        from: Pos2,
    },
    Measure {
        from: Vec3,
    },
}

#[derive(Resource)]
pub struct Editor {
    pub doc: Document,
    pub name: String,
    pub path: Option<PathBuf>,
    pub tool: Tool,
    pub radius: f32,
    pub strength: f32,
    pub softness: f32,
    pub hole_radius: f32,
    /// Feste Zielhöhe für „Einebnen“; sonst gilt die Höhe beim Ansetzen.
    pub flatten_fixed: bool,
    pub flatten_height: f32,
    pub noise_seed: u32,
    pub ramp_width: f32,
    pub ramp_softness: f32,
    pub forms: Vec<Landform>,
    pub vary_forms: bool,
    pub island_sea: bool,
    pub surface_presets: Vec<SurfacePreset>,
    pub object_sizes: Vec<Vec3>,
    pub object_yaw: f32,
    pub generator: GeneratorParams,
    pub generator_clear: bool,
    pub selection: BTreeSet<ElementId>,
    /// Zustand der Auswahl beim Anfassen eines Griffs.
    pub grabbed: Vec<(ElementId, Element)>,
    /// Gesetzte Punkte des Wegs oder Flusses, der gerade entsteht.
    pub road_points: Vec<Vec2>,
    pub road: Road,
    pub river: River,
    pub lake: Lake,
    pub pond: Lake,
    pub sea: Sea,
    pub measured: Option<(Vec3, Vec3)>,
    /// Namen der gespeicherten Bausteine und der gerade gewählte.
    pub prefabs: Vec<String>,
    pub prefab: Option<(String, Prefab)>,
    pub gizmo: GizmoMode,
    pub drag: Drag,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<Toast>,
    /// Neues Dokument geladen: Ansicht vollständig neu aufbauen.
    pub replaced: bool,
    /// Die Kamera soll die neue Welt überblicken.
    pub overview: bool,
    pub quit: bool,
    /// Die Physik ist fertig gebaut, der Testmodus kann beginnen.
    pub start_play: Option<Box<Physics>>,
    pub play_yaw: f32,
    pub live: Option<Live>,
    autosaved_state: Option<u64>,
    last_autosave: Instant,
}

/// Leere Welt nach Vorlage. „Meer“ beginnt mit Meeresgrund und Wasser bei Y = 0.
fn blank_world(cells: usize, ocean: bool) -> World {
    let mut w = World::new(cells, if ocean { -SEABED_DEPTH } else { 0.0 });
    if ocean {
        w.surfaces.insert(1, sea(cells, 0.0));
    }
    w
}

pub fn sea(cells: usize, level: f32) -> Surface {
    let size = Vec2::splat(cells as f32);
    let mut s = Surface::new(SurfaceKind::Water, Vec3::Y * level, size);
    s.shape = SurfaceShape::Rect;
    s
}

impl Editor {
    pub fn new() -> Self {
        Self {
            doc: Document::new(blank_world(1024, false)),
            name: String::new(),
            path: None,
            tool: Tool::Brush(BrushKind::Raise),
            radius: 25.0,
            strength: 0.5,
            softness: 0.7,
            hole_radius: 4.0,
            flatten_fixed: false,
            flatten_height: 0.0,
            noise_seed: 1,
            ramp_width: 8.0,
            ramp_softness: 0.3,
            forms: LandformKind::ALL.into_iter().map(Landform::preset).collect(),
            vary_forms: true,
            island_sea: true,
            surface_presets: SurfaceKind::ALL
                .into_iter()
                .map(|k| SurfacePreset {
                    body: Body::Lake,
                    shape: SurfaceShape::Ellipse,
                    offset: if k == SurfaceKind::Water { 1.0 } else { 0.3 },
                    color: k.default_color(),
                    tag: k.default_tag().to_owned(),
                })
                .collect(),
            object_sizes: ObjectKind::ALL.into_iter().map(ObjectKind::default_size).collect(),
            object_yaw: 0.0,
            generator: GeneratorParams::default(),
            generator_clear: true,
            selection: BTreeSet::new(),
            grabbed: Vec::new(),
            road_points: Vec::new(),
            road: Road::default(),
            river: River::default(),
            lake: Lake::large(),
            pond: Lake::pond(),
            sea: Sea::default(),
            measured: None,
            prefabs: list_prefabs(),
            prefab: None,
            gizmo: GizmoMode::Move,
            drag: Drag::None,
            dialog: None,
            toasts: Vec::new(),
            replaced: true,
            overview: false,
            quit: false,
            start_play: None,
            play_yaw: 0.0,
            live: None,
            autosaved_state: None,
            last_autosave: Instant::now(),
        }
    }

    pub fn form(&mut self, k: LandformKind) -> &mut Landform {
        &mut self.forms[k as usize]
    }

    pub fn preset(&mut self, k: SurfaceKind) -> &mut SurfacePreset {
        &mut self.surface_presets[k as usize]
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast { text: text.into(), error, since: Instant::now() });
    }

    pub fn display_name(&self, set: &Settings) -> String {
        if self.name.is_empty() {
            set.language.t("Unbenannte Welt|Untitled world").to_owned()
        } else {
            self.name.clone()
        }
    }

    pub fn selected(&self) -> Vec<(ElementId, Element)> {
        let w = self.doc.world();
        self.selection.iter().filter_map(|id| Some((*id, w.element(*id)?))).collect()
    }

    /// Wählt `id` samt seiner Gruppe. `toggle` ergänzt oder entfernt nur.
    pub fn select(&mut self, id: Option<ElementId>, toggle: bool) {
        let ids = self.doc.world().with_groups(id);
        if !toggle {
            self.selection = ids;
        } else if ids.is_subset(&self.selection) {
            self.selection.retain(|i| !ids.contains(i));
        } else {
            self.selection.extend(ids);
        }
    }

    /// Alles außer Flächen, die die ganze Welt bedecken.
    pub fn select_all(&mut self) {
        self.set_tool(Tool::Select);
        let w = self.doc.world();
        let size = w.terrain.cells() as f32;
        let sea = |id: ElementId| match id {
            ElementId::Surface(i) => w.surfaces.get(&i).is_some_and(|s| s.size.min_element() >= size),
            _ => false,
        };
        self.selection = w.elements().map(|(id, _)| id).filter(|id| !sea(*id)).collect();
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.drag != Drag::None {
            self.cancel_drag();
        }
        self.tool = tool;
        self.road_points.clear();
        self.measured = None;
        if tool != Tool::Select {
            self.selection.clear();
        }
    }

    /// Bricht die laufende Mausaktion ab und nimmt ihre Änderung zurück.
    pub fn cancel_drag(&mut self) {
        self.drag = Drag::None;
        self.doc.cancel();
    }

    /// Nach Undo/Redo kann die Auswahl verschwunden sein.
    fn drop_stale_selection(&mut self) {
        let w = self.doc.world();
        self.selection.retain(|id| w.element(*id).is_some());
    }

    pub fn undo(&mut self) {
        // Während ein Weg entsteht, nimmt Rückgängig den letzten Punkt zurück.
        if self.road_points.pop().is_some() {
            return;
        }
        self.drag = Drag::None;
        self.doc.undo();
        self.drop_stale_selection();
    }

    pub fn redo(&mut self) {
        self.drag = Drag::None;
        self.doc.redo();
        self.drop_stale_selection();
    }

    pub fn delete_selection(&mut self) {
        self.doc.begin("Löschen|Delete");
        for id in std::mem::take(&mut self.selection) {
            self.doc.remove(id);
        }
        self.doc.commit();
    }

    /// Legt Kopien neben das Original. Gruppen bleiben zusammen und bekommen eine eigene Nummer.
    pub fn duplicate_selection(&mut self) {
        let mut copies: Vec<Element> = self.selected().into_iter().map(|(_, e)| e).collect();
        let Some((lo, hi)) = bounds(&copies) else {
            return;
        };
        let offset = match copies.as_slice() {
            [Element::Object(o)] => o.rotation * Vec3::X * o.size.x,
            _ => Vec3::X * (hi.x - lo.x).clamp(1.0, 50.0),
        };
        self.doc.begin("Duplizieren|Duplicate");
        let mut groups = BTreeMap::new();
        for e in &mut copies {
            e.apply(&Motion::shift(offset));
            if e.group() != 0 {
                let doc = &mut self.doc;
                e.set_group(*groups.entry(e.group()).or_insert_with(|| doc.new_id()));
            }
        }
        self.selection = copies.into_iter().map(|e| self.doc.add(e)).collect();
        self.doc.commit();
    }

    /// Wendet eine Bewegung auf `elements` an; ausgegangen wird vom übergebenen Zustand.
    pub fn move_elements(&mut self, label: &'static str, elements: &[(ElementId, Element)], m: &Motion) {
        self.doc.begin(label);
        for (id, e) in elements {
            let mut e = e.clone();
            e.apply(m);
            self.doc.replace(*id, e);
        }
    }

    /// Setzt lose Elemente einzeln auf den Boden, Gruppen als Ganzes. Flächen bleiben liegen.
    pub fn drop_to_ground(&mut self) {
        const LABEL: &str = "Auf Boden setzen|Drop to ground";
        let mut units: Vec<Vec<(ElementId, Element)>> = Vec::new();
        let mut groups: BTreeMap<u32, Vec<(ElementId, Element)>> = BTreeMap::new();
        for (id, e) in self.selected() {
            match e.group() {
                0 if matches!(e, Element::Surface(_)) => {}
                0 => units.push(vec![(id, e)]),
                g => groups.entry(g).or_default().push((id, e)),
            }
        }
        units.extend(groups.into_values());
        for unit in units {
            let at = match unit.as_slice() {
                [(_, e)] => e.position(),
                _ => match bounds(unit.iter().map(|(_, e)| e)) {
                    Some(b) => base(b),
                    None => continue,
                },
            };
            let up = self.doc.terrain().sample(at.x, at.z) - at.y;
            self.move_elements(LABEL, &unit, &Motion::shift(Vec3::Y * up));
        }
        self.doc.commit();
    }

    fn regroup(&mut self, label: &'static str, group: u32) {
        self.doc.begin(label);
        for (id, mut e) in self.selected() {
            e.set_group(group);
            self.doc.replace(id, e);
        }
        self.doc.commit();
    }

    pub fn can_group(&self) -> bool {
        let groups: BTreeSet<u32> = self.selected().iter().map(|(_, e)| e.group()).collect();
        self.selection.len() > 1 && (groups.len() > 1 || groups.contains(&0))
    }

    pub fn can_ungroup(&self) -> bool {
        self.selected().iter().any(|(_, e)| e.group() != 0)
    }

    pub fn group_selection(&mut self) {
        if self.can_group() {
            let group = self.doc.new_id();
            self.regroup("Gruppieren|Group", group);
        }
    }

    pub fn ungroup_selection(&mut self) {
        if self.can_ungroup() {
            self.regroup("Gruppe auflösen|Ungroup", 0);
        }
    }

    // --- Bausteine --------------------------------------------------------

    pub fn save_prefab(&mut self, name: &str, set: &Settings) {
        let lang = set.language;
        let name = blockora_export::safe_name(name);
        let elements = self.selected().into_iter().map(|(_, e)| e).collect();
        let Some(p) = Prefab::new(elements).filter(|_| !name.is_empty()) else {
            return;
        };
        match p.save(&prefab_path(&name)) {
            Ok(()) => {
                self.prefabs = list_prefabs();
                self.toast(lang.t("Baustein gespeichert|Prefab saved"), false);
            }
            Err(e) => {
                let text = lang.t("Speichern fehlgeschlagen|Saving failed");
                self.toast(format!("{text}: {}", lang.project_error(&e)), true);
            }
        }
    }

    pub fn choose_prefab(&mut self, name: &str, set: &Settings) {
        match Prefab::load(&prefab_path(name)) {
            Ok(p) => {
                self.set_tool(Tool::Prefab);
                self.prefab = Some((name.to_owned(), p));
            }
            Err(e) => {
                let text = set.language.t("Öffnen fehlgeschlagen|Opening failed");
                self.toast(format!("{text}: {name}. {}", set.language.project_error(&e)), true);
                self.prefabs = list_prefabs();
            }
        }
    }

    pub fn delete_prefab(&mut self, name: &str, set: &Settings) {
        if let Err(e) = std::fs::remove_file(prefab_path(name)) {
            let text = set.language.io_error(&e);
            self.toast(text, true);
        }
        self.prefabs = list_prefabs();
        if self.tool == Tool::Prefab {
            self.prefab = None;
            self.set_tool(Tool::Select);
        }
    }

    pub fn place_prefab(&mut self, at: Vec3) -> BTreeSet<ElementId> {
        let Some((_, p)) = &self.prefab else {
            return BTreeSet::new();
        };
        let group = if p.len() > 1 { self.doc.new_id() } else { 0 };
        let elements = p.place(at, self.object_yaw, group);
        self.doc.begin("Baustein|Prefab");
        let ids = elements.into_iter().map(|e| self.doc.add(e)).collect();
        self.doc.commit();
        ids
    }

    // --- Wege -------------------------------------------------------------

    pub fn finish_road(&mut self) {
        let points = std::mem::take(&mut self.road_points);
        let road = self.road;
        let line = road.line(self.doc.terrain(), &points);
        if let Some(rect) = road.affected(self.doc.terrain(), &line) {
            self.doc.begin("Weg|Road");
            self.doc.edit_terrain(rect, |t| road.apply(t, &line));
            self.doc.commit();
        }
    }

    /// Weg und Fluss entstehen aus einzeln angeklickten Punkten.
    pub fn draws_path(&self) -> bool {
        match self.tool {
            Tool::Road => true,
            Tool::Surface(k) => self.surface_presets[k as usize].body == Body::River,
            _ => false,
        }
    }

    pub fn finish_path(&mut self) {
        match self.tool {
            Tool::Surface(k) => {
                if let Some(id) = self.finish_river(k) {
                    self.set_tool(Tool::Select);
                    self.selection = [id].into();
                }
            }
            _ => self.finish_road(),
        }
    }

    fn finish_river(&mut self, kind: SurfaceKind) -> Option<ElementId> {
        let points = std::mem::take(&mut self.road_points);
        let id = self.add_river(kind, self.river, &points)?;
        self.river.seed = self.next_seed(self.river.seed);
        Some(id)
    }

    /// Gräbt einen Fluss durch `points`.
    pub fn add_river(&mut self, kind: SurfaceKind, river: River, points: &[Vec2]) -> Option<ElementId> {
        let line = river.line(self.doc.world(), points);
        let rect = river.affected(self.doc.terrain(), &line)?;
        let s = self.styled(river.surface(kind, &line)?);
        Some(self.place_water(crate::i18n::RIVER, rect, |t| river.apply(t, &line), s))
    }

    pub fn next_seed(&self, seed: u32) -> u32 {
        if self.vary_forms { seed.wrapping_add(1) } else { seed }
    }

    /// Farbe und Tag nach den Vorgaben des Werkzeugs.
    fn styled(&self, mut s: Surface) -> Surface {
        let p = &self.surface_presets[s.kind as usize];
        (s.color, s.tag) = (p.color, p.tag.clone());
        s
    }

    /// Gelände und Fläche in einem Schritt.
    fn place_water(
        &mut self,
        label: &'static str,
        rect: GridRect,
        dig: impl FnOnce(&mut Terrain),
        s: Surface,
    ) -> ElementId {
        self.doc.begin(label);
        self.doc.edit_terrain(rect, dig);
        let id = self.doc.add_surface(s);
        self.doc.commit();
        ElementId::Surface(id)
    }

    /// See oder Teich mit der Mitte bei `at`.
    pub fn place_lake(&mut self, kind: SurfaceKind, lake: Lake, at: Vec2) -> Option<ElementId> {
        let t = self.doc.terrain();
        let s = self.styled(lake.surface(t, kind, at)?);
        let rect = lake.affected(t, at)?;
        Some(self.place_water(crate::i18n::LAKE, rect, |t| lake.apply(t, at), s))
    }

    /// Küste bei `at`, das Meer liegt in Richtung `out`.
    pub fn place_sea(&mut self, kind: SurfaceKind, sea: Sea, at: Vec2, out: Vec2) -> Option<ElementId> {
        let level = self.doc.terrain().sample(at.x, at.y) - sea.below;
        let coast = Coast { at, out, level };
        self.doc.begin(crate::i18n::SEA);
        let rect = self.doc.terrain().full_rect();
        self.doc.edit_terrain(rect, |t| sea.apply(t, &coast));
        let Some(s) = sea.surface(self.doc.terrain(), kind, &coast) else {
            self.doc.cancel();
            return None;
        };
        let id = self.doc.add_surface(self.styled(s));
        self.doc.commit();
        Some(ElementId::Surface(id))
    }

    pub fn fill_basin(&mut self, kind: SurfaceKind, at: Vec2) -> Option<ElementId> {
        let s = self.styled(water::fill(self.doc.terrain(), kind, at)?);
        self.doc.begin(crate::i18n::FILL);
        let id = self.doc.add_surface(s);
        self.doc.commit();
        Some(ElementId::Surface(id))
    }

    pub fn pending_marker(&self, kind: MarkerKind, at: Vec3) -> Marker {
        let mut m = Marker::new(kind, at);
        m.yaw = self.object_yaw;
        m
    }

    pub fn pending_object(&self, kind: ObjectKind, at: Vec3) -> GrayObject {
        let mut o = GrayObject::new(kind, at);
        o.size = self.object_sizes[kind as usize].clamp(Vec3::splat(MIN_SIZE), Vec3::splat(MAX_SIZE));
        o.rotation = Quat::from_euler(EulerRot::YXZ, self.object_yaw.to_radians(), 0.0, 0.0);
        o
    }

    pub fn place_landform(&mut self, kind: LandformKind, at: Vec3) {
        let lf = *self.form(kind);
        let center = Vec2::new(at.x, at.z);
        let Some(rect) = lf.affected(self.doc.terrain(), center) else {
            return;
        };
        self.doc.begin(crate::i18n::landform(kind));
        self.doc.edit_terrain(rect, |t| lf.apply(t, center));
        if kind == LandformKind::Island {
            let has_sea = self.doc.world().surfaces.values().any(|s| {
                s.kind == SurfaceKind::Water && s.contains(at.x, at.z) && (s.position.y - lf.sea_level).abs() < 0.5
            });
            if self.island_sea && !has_sea {
                let s = sea(self.doc.terrain().cells(), lf.sea_level);
                self.doc.add_surface(s);
            }
            // Weitere Inseln sollen die erste nicht überfluten.
            self.form(kind).sink_surroundings = false;
        }
        self.doc.commit();
        if self.vary_forms {
            let f = self.form(kind);
            f.seed = f.seed.wrapping_add(1);
        }
    }

    // --- Dokument ---------------------------------------------------------

    fn replace_document(&mut self, world: World, path: Option<PathBuf>) {
        self.doc = Document::new(world);
        self.name =
            path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.path = path;
        self.selection.clear();
        self.road_points.clear();
        self.measured = None;
        self.drag = Drag::None;
        self.replaced = true;
        self.overview = true;
        self.autosaved_state = None;
        // Eine andere Welt darf die in Godot nicht überschreiben.
        self.live = None;
        let island = self.form(LandformKind::Island);
        island.sink_surroundings = true;
        remove_own_autosave();
    }

    /// Führt eine Aktion aus, fragt aber vorher bei ungespeicherten Änderungen.
    pub fn request(&mut self, action: Action, jobs: &mut Jobs, set: &Settings) {
        self.doc.commit();
        if self.doc.is_modified() {
            self.dialog = Some(Dialog::Unsaved(action));
        } else {
            self.perform(action, jobs, set);
        }
    }

    pub fn perform(&mut self, action: Action, jobs: &mut Jobs, set: &Settings) {
        self.dialog = None;
        match action {
            Action::New { cells, ocean } => {
                self.replace_document(blank_world(cells, ocean), None);
            }
            Action::ShowNew => self.dialog = Some(Dialog::New { cells: 1024, ocean: false }),
            Action::ShowOpen => self.dialog = Some(Dialog::File(FileDialog::open(set))),
            Action::ShowImport => self.dialog = Some(Dialog::File(FileDialog::import(set))),
            Action::Open(path) => self.load(path, false, jobs),
            Action::Quit => {
                remove_own_autosave();
                self.quit = true;
            }
        }
    }

    pub fn load(&mut self, path: PathBuf, recovered: bool, jobs: &mut Jobs) {
        self.dialog = None;
        jobs.spawn("Welt wird geladen|Loading world", true, move |_| {
            let result = project::load(&path);
            Done::Loaded { path, recovered, result }
        });
    }

    pub fn save(&mut self, then: Option<Action>, jobs: &mut Jobs, set: &Settings) {
        match self.path.clone() {
            Some(path) => self.save_to(path, then, jobs),
            None => {
                let name = self.display_name(set);
                self.dialog = Some(Dialog::File(FileDialog::save(set, &name, then)));
            }
        }
    }

    pub fn save_to(&mut self, path: PathBuf, then: Option<Action>, jobs: &mut Jobs) {
        self.dialog = None;
        self.doc.commit();
        let world = self.doc.world().clone();
        let state = self.doc.state();
        jobs.spawn("Speichern|Saving", then.is_some(), move |_| {
            let result = project::save(&path, &world);
            Done::Saved { path, state, result, then }
        });
    }

    pub fn show_export(&mut self, set: &Settings) {
        self.doc.commit();
        let dir = set.export_dir.clone().or_else(|| set.last_dir.clone());
        self.dialog = Some(Dialog::Export(ExportForm {
            engine: Engine::Godot,
            name: self.display_name(set),
            directory: dir.unwrap_or_else(crate::settings::home),
            terrain_mesh: true,
            resolution: 0,
        }));
    }

    pub fn export(&mut self, opt: ExportOptions, jobs: &mut Jobs) {
        self.doc.commit();
        let world = self.doc.world().clone();
        jobs.spawn("Export läuft|Exporting", false, move |p| {
            Done::Exported(blockora_export::export(&world, &opt, &|v| p.set(v)))
        });
    }

    // --- Heightmap --------------------------------------------------------

    pub fn read_heightmap(&mut self, path: PathBuf, jobs: &mut Jobs) {
        self.dialog = None;
        jobs.spawn("Heightmap wird gelesen|Reading heightmap", true, move |_| {
            let result = import::read(&path);
            Done::HeightmapRead { path, result }
        });
    }

    pub fn build_from_heightmap(&mut self, form: &ImportForm, jobs: &mut Jobs) {
        let (source, place, name) = (form.source.clone(), form.place, form.name.clone());
        let level = form.sea.then_some(form.sea_level);
        jobs.spawn("Welt wird erzeugt|Generating world", true, move |_| {
            let mut world = Box::new(World::new(place.cells, 0.0));
            world.terrain = source.terrain(&place);
            if let Some(y) = level {
                world.surfaces.insert(1, sea(place.cells, y));
            }
            Done::Built { world, name }
        });
    }

    // --- Verbindung zu Godot ----------------------------------------------

    pub fn show_godot(&mut self, set: &Settings) {
        self.doc.commit();
        let form = match &self.live {
            Some(l) => GodotForm { project: Some(l.project.clone()), name: l.name.clone() },
            None => GodotForm { project: set.godot_project.clone(), name: self.display_name(set) },
        };
        self.dialog = Some(Dialog::Godot(form));
    }

    pub fn connect_godot(&mut self, project: PathBuf, name: String, set: &mut Settings) {
        match live::install_plugin(&project) {
            Ok(()) => {
                set.godot_project = Some(project.clone());
                let seen = (self.doc.state(), Instant::now());
                self.live = Some(Live { project, name, synced: None, running: false, last: None, seen });
            }
            Err(e) => {
                let text = set.language.t("Verbindung nicht möglich|Connection not possible");
                self.toast(format!("{text}: {}", set.language.export_error(&e)), true);
            }
        }
    }

    /// Überträgt die Welt, sobald sie sich kurz nicht mehr verändert hat.
    pub fn update_live(&mut self, jobs: &mut Jobs) {
        let state = self.doc.state();
        let free = self.drag == Drag::None && !self.doc.is_editing() && !jobs.is_blocking();
        let Some(l) = &mut self.live else {
            return;
        };
        if l.seen.0 != state {
            l.seen = (state, Instant::now());
        }
        // Godot erkennt Änderungen nur auf die Sekunde genau, daher der Mindestabstand.
        let pause = l.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(1200));
        let quiet = l.synced.is_none() || l.seen.1.elapsed() >= Duration::from_millis(500);
        if l.running || l.synced == Some(state) || !free || !quiet || !pause {
            return;
        }
        l.running = true;
        let (project, name, world) = (l.project.clone(), l.name.clone(), self.doc.world().clone());
        jobs.spawn("Godot wird aktualisiert|Updating Godot", false, move |p| Done::LiveSynced {
            state,
            result: live::sync(&world, &project, &name, &|v| p.set(v)),
        });
    }

    pub fn generate(&mut self, jobs: &mut Jobs) {
        self.doc.commit();
        let (p, cells, clear) = (self.generator, self.doc.terrain().cells(), self.generator_clear);
        jobs.spawn("Welt wird erzeugt|Generating world", true, move |_| Done::Generated {
            terrain: generator::generate(cells, &p),
            sea: p.water > 0.0,
            clear,
        });
    }

    fn apply_generated(&mut self, new: blockora_core::Terrain, with_sea: bool, clear: bool) {
        self.doc.begin("Zufallswelt|Random world");
        let rect = self.doc.terrain().full_rect();
        let cells = new.cells();
        self.doc.edit_terrain(rect, |t| *t = new);
        let world = self.doc.world();
        // Meer, Seen und Flüsse passen nur zum alten Gelände, alles Übrige bleibt auf Wunsch.
        let old: Vec<u32> = world
            .surfaces
            .iter()
            .filter(|(_, s)| {
                clear
                    || matches!(s.shape, SurfaceShape::Outline | SurfaceShape::River)
                    || (s.kind == SurfaceKind::Water && s.size.min_element() >= cells as f32)
            })
            .map(|(id, _)| *id)
            .collect();
        let objects: Vec<u32> = if clear { world.objects.keys().copied().collect() } else { Vec::new() };
        for id in old {
            self.doc.set_surface(id, None);
        }
        let markers: Vec<u32> = if clear { self.doc.world().markers.keys().copied().collect() } else { Vec::new() };
        for id in objects {
            self.doc.set_object(id, None);
        }
        for id in markers {
            self.doc.set_marker(id, None);
        }
        if with_sea {
            self.doc.add_surface(sea(cells, 0.0));
        }
        self.doc.commit();
        self.drop_stale_selection();
    }

    /// Verarbeitet das Ergebnis eines Hintergrund-Jobs.
    pub fn finish(&mut self, done: Done, jobs: &mut Jobs, set: &mut Settings) {
        let lang = set.language;
        match done {
            Done::Saved { path, state, result: Ok(()), then } => {
                self.doc.mark_saved(state);
                self.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                set.remember(&path);
                self.path = Some(path);
                remove_own_autosave();
                self.autosaved_state = Some(state);
                self.toast(lang.t("Gespeichert|Saved"), false);
                if let Some(a) = then {
                    self.request(a, jobs, set);
                }
            }
            Done::Saved { result: Err(e), .. } => {
                let text = lang.t("Speichern fehlgeschlagen|Saving failed");
                self.toast(format!("{text}: {}", lang.project_error(&e)), true);
            }
            Done::Autosaved { state, result } => match result {
                // Inzwischen kann regulär gespeichert worden sein.
                Ok(()) if self.doc.is_modified() => self.autosaved_state = Some(state),
                Ok(()) => remove_own_autosave(),
                Err(e) => {
                    let text = lang.t("Autosave fehlgeschlagen|Autosave failed");
                    self.toast(format!("{text}: {}", lang.project_error(&e)), true);
                }
            },
            Done::Loaded { path, recovered, result: Ok(world) } => {
                if recovered {
                    self.replace_document(world, None);
                    self.name = autosave_title(&path);
                    self.doc.mark_unsaved();
                    // Erst nach erneuter Sicherung unter eigenem Namen löschen.
                    self.autosave_now(jobs, Some(path));
                    self.toast(lang.t("Welt wiederhergestellt|World recovered"), false);
                } else {
                    set.remember(&path);
                    self.replace_document(world, Some(path));
                }
            }
            Done::Loaded { path, result: Err(e), .. } => {
                let text = lang.t("Öffnen fehlgeschlagen|Opening failed");
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                self.toast(format!("{text}: {file}. {}", lang.project_error(&e)), true);
                set.recent.retain(|p| *p != path);
            }
            Done::Generated { terrain, sea, clear } => self.apply_generated(terrain, sea, clear),
            Done::HeightmapRead { path, result: Ok(source) } => {
                set.last_dir = path.parent().map(Path::to_owned);
                let place = source.suggest(1024);
                self.dialog = Some(Dialog::Import(Box::new(ImportForm {
                    name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    source: Arc::new(source),
                    place,
                    sea: false,
                    sea_level: (place.low + place.high) * 0.1,
                    preview: None,
                })));
            }
            Done::HeightmapRead { path, result: Err(e) } => {
                let text = lang.t("Import fehlgeschlagen|Import failed");
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                self.toast(format!("{text}: {file}. {}", lang.import_error(&e)), true);
            }
            Done::Built { world, name } => {
                self.replace_document(*world, None);
                self.name = name;
                self.doc.mark_unsaved();
            }
            Done::LiveSynced { state, result } => {
                // Inzwischen kann getrennt oder neu verbunden worden sein.
                let Some(l) = self.live.as_mut().filter(|l| l.running) else {
                    return;
                };
                (l.running, l.last) = (false, Some(Instant::now()));
                match result {
                    Ok(_) => {
                        if l.synced.replace(state).is_none() {
                            self.toast(lang.t("Mit Godot verbunden|Connected to Godot"), false);
                        }
                    }
                    Err(e) => {
                        self.live = None;
                        let text = lang.t("Verbindung zu Godot beendet|Connection to Godot closed");
                        self.toast(format!("{text}: {}", lang.export_error(&e)), true);
                    }
                }
            }
            Done::Exported(Ok(r)) => {
                let text = lang.t("Exportiert nach|Exported to");
                self.toast(format!("{text} {}", r.folder.display()), false);
            }
            Done::Exported(Err(e)) => {
                let text = lang.t("Export fehlgeschlagen|Export failed");
                self.toast(format!("{text}: {}", lang.export_error(&e)), true);
            }
            Done::PhysicsReady(p) => self.start_play = Some(p),
            Done::Crashed => self.toast(
                lang.t("Unerwarteter Fehler im Hintergrund, die Welt ist unverändert|Unexpected background error, the world is unchanged"),
                true,
            ),
        }
    }

    // --- Autosave ---------------------------------------------------------

    pub fn autosave_due(&self, set: &Settings) -> bool {
        self.doc.is_modified()
            && !self.doc.is_editing()
            && self.autosaved_state != Some(self.doc.state())
            && self.last_autosave.elapsed().as_secs() >= set.autosave_minutes as u64 * 60
    }

    pub fn autosave_now(&mut self, jobs: &mut Jobs, replaces: Option<PathBuf>) {
        self.last_autosave = Instant::now();
        let world = self.doc.world().clone();
        let state = self.doc.state();
        let path = own_autosave(&self.name);
        jobs.spawn("Autosave|Autosave", false, move |_| {
            let result = project::save(&path, &world);
            if let (Ok(()), Some(old)) = (&result, replaces)
                && old != path
            {
                let _ = std::fs::remove_file(old);
            }
            Done::Autosaved { state, result }
        });
    }
}

pub fn prefab_path(name: &str) -> PathBuf {
    prefab_dir().join(format!("{name}.{}", prefab::EXTENSION))
}

fn list_prefabs() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(prefab_dir()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == prefab::EXTENSION))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// `<Prozess>-<Name>.blockora`: So stören sich mehrere offene Fenster nicht.
fn own_autosave(name: &str) -> PathBuf {
    let name = blockora_export::safe_name(name);
    autosave_dir().join(format!("{}-{name}.{}", std::process::id(), project::EXTENSION))
}

fn autosave_files() -> Vec<(u32, PathBuf)> {
    let Ok(dir) = std::fs::read_dir(autosave_dir()) else {
        return Vec::new();
    };
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == project::EXTENSION))
        .filter_map(|p| {
            let pid = p.file_stem()?.to_str()?.split('-').next()?.parse().ok()?;
            Some((pid, p))
        })
        .collect()
}

fn remove_own_autosave() {
    for (pid, path) in autosave_files() {
        if pid == std::process::id() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Sicherungen von Programmläufen, die nicht mehr leben, neueste zuerst.
pub fn orphaned_autosaves() -> Vec<PathBuf> {
    let mut found: Vec<_> = autosave_files()
        .into_iter()
        .filter(|(pid, _)| !is_running_blockora(*pid))
        .map(|(_, p)| (p.metadata().and_then(|m| m.modified()).ok(), p))
        .collect();
    found.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Prozessnummern werden wiederverwendet, daher zählt auch der Programmname.
/// Abgestürzte Prozesse stehen oft noch kurz als Zombie in der Liste.
fn is_running_blockora(pid: u32) -> bool {
    pid != std::process::id() && std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| alive_blockora(&s))
}

/// Wertet `/proc/<pid>/stat` aus: `123 (name) S ...`
fn alive_blockora(stat: &str) -> bool {
    let Some((head, tail)) = stat.rsplit_once(')') else {
        return false;
    };
    let name = head.split_once('(').map_or("", |(_, n)| n);
    name.starts_with("blockora") && !tail.trim_start().starts_with(['Z', 'X', 'x'])
}

pub fn autosave_title(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    stem.split_once('-').map(|(_, n)| n.to_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with_three() -> Editor {
        let mut ed = Editor::new();
        for x in [0.0, 5.0, 10.0] {
            ed.doc.add_object(GrayObject::new(ObjectKind::Cube, Vec3::new(x, 0.0, 0.0)));
        }
        ed.doc.add(Element::Marker(Marker::new(MarkerKind::Enemy, Vec3::new(5.0, 2.0, 0.0))));
        ed.doc.commit();
        ed.tool = Tool::Select;
        ed
    }

    fn groups(ed: &Editor) -> BTreeSet<u32> {
        ed.doc.world().elements().map(|(_, g)| g).collect()
    }

    #[test]
    fn groups_select_move_and_copy_together() {
        let mut ed = editor_with_three();
        let ids: Vec<ElementId> = ed.doc.world().elements().map(|(id, _)| id).collect();
        ed.select(Some(ids[0]), false);
        assert!(!ed.can_group());
        ed.select(Some(ids[1]), true);
        ed.group_selection();
        assert!(!ed.can_group() && ed.can_ungroup());
        ed.select(Some(ids[1]), false);
        assert_eq!(ed.selection, [ids[0], ids[1]].into());
        ed.select(Some(ids[0]), true);
        assert!(ed.selection.is_empty());

        ed.select(Some(ids[0]), false);
        ed.duplicate_selection();
        assert_eq!(ed.doc.world().elements().count(), 6);
        assert_eq!(groups(&ed).len(), 3, "Kopie braucht eine eigene Gruppe");
        assert!(ed.selection.is_disjoint(&ids.iter().copied().collect()));
        ed.delete_selection();
        assert_eq!(ed.doc.world().elements().count(), 4);
        ed.select_all();
        ed.ungroup_selection();
        assert_eq!(groups(&ed), [0].into());
        for _ in 0..4 {
            ed.undo();
        }
        assert_eq!(groups(&ed), [0].into());
        assert_eq!(ed.doc.world().elements().count(), 4);
    }

    #[test]
    fn groups_drop_as_one_and_loose_parts_alone() {
        let mut ed = editor_with_three();
        ed.select_all();
        ed.drop_to_ground();
        assert!(ed.selected().iter().all(|(_, e)| e.position().y == 0.0));
        ed.undo();
        ed.group_selection();
        let all = ed.selected();
        ed.move_elements("x|x", &all, &Motion::shift(Vec3::Y * 7.0));
        ed.doc.commit();
        ed.drop_to_ground();
        let ys: Vec<f32> = ed.selected().iter().map(|(_, e)| e.position().y).collect();
        assert_eq!(ys, [0.0, 0.0, 0.0, 2.0]);
    }

    #[test]
    fn prefab_is_placed_as_a_new_group_each_time() {
        let mut ed = editor_with_three();
        ed.select_all();
        let elements = ed.selected().into_iter().map(|(_, e)| e).collect();
        ed.prefab = Prefab::new(elements).map(|p| ("haus".to_owned(), p));
        let a = ed.place_prefab(Vec3::X * 40.0);
        let b = ed.place_prefab(Vec3::X * 80.0);
        assert!(a.len() == 4 && b.len() == 4 && a.is_disjoint(&b));
        assert_eq!(groups(&ed).len(), 3);
        ed.undo();
        assert_eq!(ed.doc.world().elements().count(), 8);
    }

    #[test]
    fn undo_removes_road_points_before_touching_the_world() {
        let mut ed = editor_with_three();
        ed.road_points = vec![Vec2::ZERO, Vec2::X * 50.0];
        ed.undo();
        assert_eq!((ed.road_points.len(), ed.doc.world().objects.len()), (1, 3));
        ed.finish_road();
        assert!(ed.road_points.is_empty() && ed.doc.undo_label() != Some("Weg|Road"));
    }

    #[test]
    fn dead_processes_do_not_hide_backups() {
        assert!(alive_blockora("12 (blockora) S 1 12"));
        assert!(!alive_blockora("12 (blockora) Z 1 12"));
        assert!(!alive_blockora("12 (bash) S 1 12"));
        assert!(!alive_blockora(""));
    }
}
