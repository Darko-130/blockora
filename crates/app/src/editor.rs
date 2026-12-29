//! Zustand des Editors und alle Aktionen, die nicht zur Darstellung gehören.

use crate::jobs::{Done, Jobs};
use crate::physics::Physics;
use crate::settings::{Settings, autosave_dir};
use crate::ui::file_dialog::FileDialog;
use bevy::prelude::Resource;
use blockora_core::landform::SEABED_DEPTH;
use blockora_core::object::{MAX_SIZE, MIN_SIZE};
use blockora_core::{
    BrushKind, Document, GeneratorParams, GrayObject, Landform, LandformKind, ObjectKind, Surface, SurfaceKind,
    SurfaceShape, World, generator, project,
};
use blockora_export::{Engine, ExportOptions};
use glam::{EulerRot, Quat, Vec2, Vec3};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Brush(BrushKind),
    Ramp,
    Form(LandformKind),
    Surface(SurfaceKind),
    Object(ObjectKind),
    Generate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Object(u32),
    Surface(u32),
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
    Open(PathBuf),
    Quit,
}

pub enum Dialog {
    New { cells: usize, ocean: bool },
    Unsaved(Action),
    File(FileDialog),
    Export(ExportForm),
    Recover(Vec<PathBuf>),
    Help,
}

pub struct ExportForm {
    pub engine: Engine,
    pub name: String,
    pub directory: PathBuf,
    pub terrain_mesh: bool,
    pub resolution: usize,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub since: Instant,
}

/// Vorgaben für neue Flächen, je Typ.
#[derive(Clone)]
pub struct SurfacePreset {
    pub shape: SurfaceShape,
    pub offset: f32,
    pub color: [u8; 3],
    pub tag: String,
}

/// Laufende Mausaktion in der 3D-Ansicht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    None,
    Stroke { last: Vec2 },
    Ramp { from: Vec3 },
    Form { at: Vec3 },
    Surface { from: Vec3 },
    Gizmo(crate::gizmo::GizmoDrag),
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
    pub selection: Option<Selection>,
    pub gizmo: GizmoMode,
    pub drag: Drag,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<Toast>,
    /// Neues Dokument geladen: Ansicht vollständig neu aufbauen.
    pub replaced: bool,
    pub quit: bool,
    /// Die Physik ist fertig gebaut, der Testmodus kann beginnen.
    pub start_play: Option<Box<Physics>>,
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
            selection: None,
            gizmo: GizmoMode::Move,
            drag: Drag::None,
            dialog: None,
            toasts: Vec::new(),
            replaced: true,
            quit: false,
            start_play: None,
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

    pub fn selected_object(&self) -> Option<(u32, GrayObject)> {
        match self.selection {
            Some(Selection::Object(id)) => self.doc.world().objects.get(&id).map(|o| (id, *o)),
            _ => None,
        }
    }

    pub fn selected_surface(&self) -> Option<(u32, &Surface)> {
        match self.selection {
            Some(Selection::Surface(id)) => self.doc.world().surfaces.get(&id).map(|s| (id, s)),
            _ => None,
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.drag != Drag::None {
            self.cancel_drag();
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.selection = None;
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
        let alive = match self.selection {
            Some(Selection::Object(id)) => w.objects.contains_key(&id),
            Some(Selection::Surface(id)) => w.surfaces.contains_key(&id),
            None => true,
        };
        if !alive {
            self.selection = None;
        }
    }

    pub fn undo(&mut self) {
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
        match self.selection.take() {
            Some(Selection::Object(id)) => self.doc.set_object(id, None),
            Some(Selection::Surface(id)) => self.doc.set_surface(id, None),
            None => {}
        }
        self.doc.commit();
    }

    pub fn duplicate_selection(&mut self) {
        self.doc.begin("Duplizieren|Duplicate");
        if let Some((_, mut o)) = self.selected_object() {
            o.position += o.rotation * Vec3::X * o.size.x;
            self.selection = Some(Selection::Object(self.doc.add_object(o)));
        } else if let Some((_, s)) = self.selected_surface() {
            let mut s = s.clone();
            s.position.x += s.size.x.min(50.0);
            self.selection = Some(Selection::Surface(self.doc.add_surface(s)));
        }
        self.doc.commit();
    }

    pub fn drop_to_ground(&mut self) {
        if let Some((id, mut o)) = self.selected_object() {
            o.position.y = self.doc.terrain().sample(o.position.x, o.position.z);
            self.doc.begin("Auf Boden setzen|Drop to ground");
            self.doc.set_object(id, Some(o));
            self.doc.commit();
        }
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
        self.selection = None;
        self.drag = Drag::None;
        self.replaced = true;
        self.autosaved_state = None;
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
        // Das alte Meer wird immer ersetzt, alles Übrige nur auf Wunsch.
        let old: Vec<u32> = world
            .surfaces
            .iter()
            .filter(|(_, s)| clear || (s.kind == SurfaceKind::Water && s.size.min_element() >= cells as f32))
            .map(|(id, _)| *id)
            .collect();
        let objects: Vec<u32> = if clear { world.objects.keys().copied().collect() } else { Vec::new() };
        for id in old {
            self.doc.set_surface(id, None);
        }
        for id in objects {
            self.doc.set_object(id, None);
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
    use super::alive_blockora;

    #[test]
    fn dead_processes_do_not_hide_backups() {
        assert!(alive_blockora("12 (blockora) S 1 12"));
        assert!(!alive_blockora("12 (blockora) Z 1 12"));
        assert!(!alive_blockora("12 (bash) S 1 12"));
        assert!(!alive_blockora(""));
    }
}
