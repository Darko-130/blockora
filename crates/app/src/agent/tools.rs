//! Führt die Werkzeuge aus `tools.json` im Editor aus. Jede Änderung ist ein
//! eigener Rückgängig-Schritt.

use super::Answer;
use crate::camera::OrbitCam;
use crate::editor::{Action, Editor};
use crate::jobs::Jobs;
use crate::physics::{MAX_SLOPE, jump_range};
use crate::settings::Settings;
use blockora_core::element::yaw_of;
use blockora_core::terrain::WORLD_SIZES;
use blockora_core::{
    Brush, BrushKind, Coast, Element, ElementId, GeneratorParams, GrayObject, Lake, Landform, LandformKind, Marker,
    MarkerKind, ObjectKind, River, Road, Sea, Surface, SurfaceKind, SurfaceShape, Terrain, World, project, road,
};
use blockora_export::{Engine, ExportOptions};
use glam::{Quat, Vec2, Vec3};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

pub enum Outcome {
    Done(Value),
    Job(Job),
    Shot(View),
}

type Result<T> = std::result::Result<T, String>;

/// Wartet auf Hintergrundarbeit. Scheitert sie, steht der Grund in der letzten Meldung.
pub struct Job {
    started: Instant,
    result: Value,
}

impl Job {
    fn wait(result: Value) -> Outcome {
        Outcome::Job(Self { started: Instant::now(), result })
    }

    pub fn poll(&self, ed: &Editor, jobs: &Jobs) -> Option<Answer> {
        if !jobs.is_idle() {
            return None;
        }
        let failed = ed.toasts.iter().rev().find(|t| t.error && t.since >= self.started);
        Some(match failed {
            Some(t) => Answer::Error(t.text.clone()),
            None => Answer::Ok(self.result.clone()),
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    center: Option<[f32; 2]>,
    distance: Option<f32>,
    yaw: Option<f32>,
    pitch: Option<f32>,
}

impl View {
    pub fn camera(&self, user: &OrbitCam, t: &Terrain) -> OrbitCam {
        let mut c = *user;
        if let Some([x, z]) = self.center {
            c.focus = Vec3::new(x, t.sample(x, z), z);
        }
        if let Some(d) = self.distance {
            c.distance = d.clamp(2.0, 4000.0);
        }
        if let Some(y) = self.yaw {
            c.yaw = y.to_radians();
        }
        if let Some(p) = self.pitch {
            c.pitch = p.clamp(-89.9, 20.0).to_radians();
        }
        c
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Points {
    points: Vec<[f32; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddWater {
    body: String,
    r#type: Option<String>,
    points: Vec<[f32; 2]>,
    width: Option<f32>,
    source: Option<f32>,
    radius: Option<f32>,
    depth: Option<f32>,
    bank: Option<f32>,
    variation: Option<f32>,
    seed: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FromTo {
    from: [f32; 3],
    to: [f32; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewWorld {
    size: Option<usize>,
    #[serde(default)]
    ocean: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Generate {
    seed: Option<u32>,
    mountains: Option<f32>,
    water: Option<f32>,
    roughness: Option<f32>,
    island: Option<bool>,
    #[serde(default)]
    remove_elements: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    r#type: String,
    x: f32,
    z: f32,
    radius: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
    angle: Option<f32>,
    variation: Option<f32>,
    seed: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sculpt {
    brush: String,
    points: Vec<[f32; 2]>,
    radius: f32,
    amount: Option<f32>,
    height: Option<f32>,
    softness: Option<f32>,
    seed: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildRoad {
    points: Vec<[f32; 2]>,
    width: Option<f32>,
    shoulder: Option<f32>,
    smoothing: Option<f32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    elements: Vec<New>,
    #[serde(default)]
    group: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct New {
    r#type: String,
    x: f32,
    y: Option<f32>,
    z: f32,
    size: Option<Vec<f32>>,
    yaw: Option<f32>,
    tag: Option<String>,
    color: Option<String>,
    shape: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    elements: Vec<Change>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    id: u32,
    x: Option<f32>,
    y: Option<f32>,
    z: Option<f32>,
    #[serde(default)]
    on_ground: bool,
    size: Option<Vec<f32>>,
    yaw: Option<f32>,
    tag: Option<String>,
    color: Option<String>,
    shape: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Vec<u32>,
    #[serde(default)]
    ungroup: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Steps {
    steps: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    engine: String,
    directory: PathBuf,
    name: Option<String>,
}

fn parse<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| format!("Invalid arguments: {e}"))
}

pub fn run(tool: &str, args: Value, ed: &mut Editor, jobs: &mut Jobs, set: &Settings) -> Result<Outcome> {
    let done = match tool {
        "get_world" => {
            let Nothing {} = parse(args)?;
            overview(ed, set)
        }
        "screenshot" => return Ok(Outcome::Shot(parse(args)?)),
        "get_heights" => {
            let Points { points } = parse(args)?;
            let t = ed.doc.terrain();
            let at = |[x, z]: [f32; 2]| (t.contains(x, z) && !t.hole_at(x, z)).then(|| round(t.sample(x, z)));
            json!({ "heights": points.into_iter().map(at).collect::<Vec<_>>() })
        }
        "measure" => measure(&parse(args)?),
        "new_world" => {
            let a: NewWorld = parse(args)?;
            let cells = a.size.unwrap_or(1024);
            if !WORLD_SIZES.contains(&cells) {
                return Err(format!("size must be one of {WORLD_SIZES:?}"));
            }
            if ed.doc.is_modified() {
                return Err("The open world has unsaved changes. Save it first or ask the user.".into());
            }
            ed.perform(Action::New { cells, ocean: a.ocean }, jobs, set);
            overview(ed, set)
        }
        "generate_terrain" => {
            let a: Generate = parse(args)?;
            let d = GeneratorParams::default();
            let unit = |v: Option<f32>, d: f32| v.unwrap_or(d).clamp(0.0, 1.0);
            ed.generator = GeneratorParams {
                seed: a.seed.unwrap_or(d.seed),
                mountains: unit(a.mountains, d.mountains),
                water: unit(a.water, d.water),
                roughness: unit(a.roughness, d.roughness),
                island: a.island.unwrap_or(d.island),
            };
            ed.generator_clear = a.remove_elements;
            ed.generate(jobs);
            return Ok(Job::wait(json!({ "generated": true })));
        }
        "add_landform" => landform(ed, &parse(args)?)?,
        "sculpt" => sculpt(ed, &parse(args)?)?,
        "build_road" => build_road(ed, &parse(args)?)?,
        "add_water" => add_water(ed, &parse(args)?)?,
        "add_elements" => add(ed, parse(args)?)?,
        "update_elements" => update(ed, parse(args)?)?,
        "delete_elements" => {
            let a: Ids = parse(args)?;
            let ids = find_all(ed.doc.world(), &a.ids)?;
            ed.selection = ids.into_iter().collect();
            ed.delete_selection();
            json!({ "deleted": a.ids.len() })
        }
        "group_elements" => {
            let a: Ids = parse(args)?;
            let ids = find_all(ed.doc.world(), &a.ids)?;
            ed.selection = ids.into_iter().collect();
            if a.ungroup {
                ed.ungroup_selection();
                json!({ "ungrouped": a.ids.len() })
            } else if ed.can_group() {
                ed.group_selection();
                let group = ed.selected().first().map(|(_, e)| e.group());
                json!({ "group": group })
            } else {
                return Err("A group needs at least two elements that are not one group already.".into());
            }
        }
        "undo" | "redo" => {
            let Steps { steps } = parse(args)?;
            let steps = steps.unwrap_or(1).clamp(1, 50);
            let mut labels = Vec::new();
            for _ in 0..steps {
                let label = if tool == "undo" { ed.doc.undo_label() } else { ed.doc.redo_label() };
                let Some(label) = label else { break };
                labels.push(crate::i18n::Lang::En.t(label));
                if tool == "undo" { ed.undo() } else { ed.redo() }
            }
            json!({ "steps": labels })
        }
        "save_world" => return save(ed, jobs, parse(args)?),
        "export_world" => return export(ed, jobs, set, parse(args)?),
        _ => return Err(format!("Unknown tool: {tool}")),
    };
    Ok(Outcome::Done(done))
}

/// Auf Zentimeter gerundet; das liest sich leichter und spart Text.
fn round(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

fn rounded(v: Vec3) -> [f64; 3] {
    v.to_array().map(round)
}

fn describe(id: ElementId, e: &Element) -> Value {
    let (number, kind) = match (id, e) {
        (ElementId::Object(i), Element::Object(o)) => (i, o.kind.export_name()),
        (ElementId::Surface(i), Element::Surface(s)) => (i, s.kind.export_name()),
        (ElementId::Marker(i), Element::Marker(m)) => (i, m.kind.export_name()),
        _ => (0, ""),
    };
    let mut v = json!({ "id": number, "type": kind.to_lowercase(), "position": rounded(e.position()) });
    let yaw = match e {
        Element::Object(o) => {
            v["size"] = json!(rounded(o.size));
            yaw_of(o.rotation)
        }
        Element::Surface(s) => {
            v["size"] = json!([round(s.size.x), round(s.size.y)]);
            v["shape"] = json!(match s.shape {
                SurfaceShape::Rect => "rect",
                SurfaceShape::Ellipse => "ellipse",
                SurfaceShape::Outline => "outline",
                SurfaceShape::River => "river",
            });
            v["tag"] = json!(s.tag);
            s.yaw
        }
        Element::Marker(m) => {
            if m.kind.is_zone() {
                v["size"] = json!(rounded(m.size));
            }
            v["tag"] = json!(m.tag);
            m.yaw
        }
    };
    if yaw.abs() > 0.01 {
        v["yaw"] = json!(round(yaw));
    }
    if e.group() != 0 {
        v["group"] = json!(e.group());
    }
    v
}

fn number(id: ElementId) -> u32 {
    match id {
        ElementId::Object(i) | ElementId::Surface(i) | ElementId::Marker(i) => i,
    }
}

fn overview(ed: &Editor, set: &Settings) -> Value {
    let w = ed.doc.world();
    let (lo, hi) = w.terrain.height_range();
    let elements: Vec<Value> = w.elements().filter_map(|(id, _)| Some(describe(id, &w.element(id)?))).collect();
    json!({
        "name": ed.display_name(set),
        "file": ed.path,
        "unsaved_changes": ed.doc.is_modified(),
        "size_m": w.terrain.cells(),
        "ground_height_m": [round(lo), round(hi)],
        "selected_by_user": ed.selection.iter().map(|id| number(*id)).collect::<Vec<_>>(),
        "elements": elements,
    })
}

fn measure(a: &FromTo) -> Value {
    let (from, to) = (Vec3::from_array(a.from), Vec3::from_array(a.to));
    let run = Vec2::new(to.x - from.x, to.z - from.z).length();
    let rise = to.y - from.y;
    let slope = rise.abs().atan2(run).to_degrees();
    let jump = |fast| jump_range(rise, fast).is_some_and(|d| d >= run);
    json!({
        "distance_m": round(from.distance(to)),
        "horizontal_m": round(run),
        "height_difference_m": round(rise),
        "slope_deg": round(slope),
        "walkable_slope": slope <= MAX_SLOPE,
        "jump_possible": { "walking": jump(false), "running": jump(true) },
    })
}

fn kind_of<K: Copy>(all: &[K], name: &str, export_name: impl Fn(K) -> &'static str) -> Option<K> {
    all.iter().copied().find(|k| export_name(*k).eq_ignore_ascii_case(name))
}

/// Punkte in der Nähe der Welt; Unsinn wie NaN oder riesige Zahlen fällt hier auf.
fn check(ed: &Editor, points: impl IntoIterator<Item = [f32; 2]>) -> Result<Vec<Vec2>> {
    let limit = ed.doc.terrain().cells() as f32;
    points
        .into_iter()
        .map(|p| {
            let v = Vec2::from_array(p);
            let ok = v.is_finite() && v.abs().max_element() <= limit;
            ok.then_some(v).ok_or_else(|| format!("Point {p:?} is far outside the world (±{}).", limit / 2.0))
        })
        .collect()
}

fn landform(ed: &mut Editor, a: &Form) -> Result<Value> {
    let kind = match a.r#type.as_str() {
        "mountain" => LandformKind::Mountain,
        "hill" => LandformKind::Hill,
        "valley" => LandformKind::Valley,
        "canyon" => LandformKind::Canyon,
        "crater" => LandformKind::Crater,
        "plateau" => LandformKind::Plateau,
        "island" => LandformKind::Island,
        "riverbed" => LandformKind::Riverbed,
        t => return Err(format!("Unknown landform: {t}")),
    };
    let at = check(ed, [[a.x, a.z]])?[0];
    let sink = ed.form(kind).sink_surroundings;
    let d = Landform::preset(kind);
    let form = Landform {
        radius: a.radius.unwrap_or(d.radius).clamp(3.0, 1000.0),
        width: a.width.unwrap_or(d.width).clamp(0.0, 1000.0),
        height: a.height.unwrap_or(d.height).clamp(0.5, 500.0),
        angle: a.angle.unwrap_or(0.0) % 360.0,
        variation: a.variation.unwrap_or(d.variation).clamp(0.0, 1.0),
        seed: a.seed.unwrap_or(d.seed),
        sink_surroundings: sink,
        ..d
    };
    // Die Regler des Benutzers bleiben, wie sie waren.
    let before = std::mem::replace(ed.form(kind), form);
    let ground = ed.doc.terrain().sample(at.x, at.y);
    ed.place_landform(kind, Vec3::new(at.x, ground, at.y));
    let sink = ed.form(kind).sink_surroundings;
    *ed.form(kind) = Landform { sink_surroundings: sink, ..before };
    Ok(json!({ "ground_height_m": round(ed.doc.terrain().sample(at.x, at.y)) }))
}

fn sculpt(ed: &mut Editor, a: &Sculpt) -> Result<Value> {
    let kind = match a.brush.as_str() {
        "raise" => BrushKind::Raise,
        "lower" => BrushKind::Lower,
        "smooth" => BrushKind::Smooth,
        "flatten" => BrushKind::Flatten,
        "noise" => BrushKind::Noise,
        "cut_hole" => BrushKind::CutHole,
        "fill_hole" => BrushKind::FillHole,
        b => return Err(format!("Unknown brush: {b}")),
    };
    let points = check(ed, a.points.iter().copied())?;
    let Some(first) = points.first() else {
        return Err("points is empty".into());
    };
    let t = ed.doc.terrain();
    let brush = Brush {
        kind,
        radius: a.radius.clamp(0.5, 300.0),
        strength: 1.0,
        softness: a.softness.unwrap_or(0.7).clamp(0.0, 1.0),
        target: a.height.unwrap_or_else(|| t.sample(first.x, first.y)),
        seed: a.seed.unwrap_or(1),
    };
    let amount = a.amount.unwrap_or(5.0).clamp(0.0, 500.0);
    let lo = points.iter().fold(*first, |m, p| m.min(*p));
    let hi = points.iter().fold(*first, |m, p| m.max(*p));
    let Some(rect) = brush.affected(t, lo, hi) else {
        return Err("The brush does not touch the world.".into());
    };
    ed.doc.begin(crate::i18n::brush(kind));
    ed.doc.edit_terrain(rect, |t| brush.along(t, &points, amount));
    ed.doc.commit();
    let t = ed.doc.terrain();
    Ok(json!({ "ground_height_m": points.iter().take(50).map(|p| round(t.sample(p.x, p.y))).collect::<Vec<_>>() }))
}

fn build_road(ed: &mut Editor, a: &BuildRoad) -> Result<Value> {
    let points = check(ed, a.points.iter().copied())?;
    let d = Road::default();
    let r = Road {
        width: a.width.unwrap_or(d.width).clamp(1.0, 60.0),
        shoulder: a.shoulder.unwrap_or(d.shoulder).clamp(0.5, 100.0),
        smoothing: a.smoothing.unwrap_or(d.smoothing).clamp(0.0, 300.0),
    };
    let line = r.line(ed.doc.terrain(), &points);
    let Some(rect) = r.affected(ed.doc.terrain(), &line) else {
        return Err("The road needs at least two different points inside the world.".into());
    };
    ed.doc.begin("Weg|Road");
    ed.doc.edit_terrain(rect, |t| r.apply(t, &line));
    ed.doc.commit();
    let (length, steep) = road::measure(&line);
    Ok(json!({ "length_m": round(length), "steepest_deg": round(steep) }))
}

/// Fluss, See, Teich, Meer oder gefüllte Senke. Die Regler des Benutzers bleiben, wie sie waren.
fn add_water(ed: &mut Editor, a: &AddWater) -> Result<Value> {
    let kind = match &a.r#type {
        Some(t) => {
            kind_of(&SurfaceKind::ALL, t, SurfaceKind::export_name).ok_or_else(|| format!("Unknown type: {t}"))?
        }
        None => SurfaceKind::Water,
    };
    let points = check(ed, a.points.iter().copied())?;
    let half = ed.doc.terrain().half();
    let Some(&at) = points.first().filter(|p| p.abs().max_element() <= half) else {
        return Err("The first point must lie inside the world.".into());
    };
    let seed = a.seed.unwrap_or(1);
    let variation = |d: f32| a.variation.unwrap_or(d).clamp(0.0, 1.0);
    let id = match a.body.as_str() {
        "river" => {
            let d = River::default();
            let river = River {
                width: a.width.unwrap_or(d.width).clamp(1.0, 100.0),
                source: a.source.unwrap_or(d.source).clamp(0.1, 1.0),
                depth: a.depth.unwrap_or(d.depth).clamp(0.3, 30.0),
                bank: a.bank.unwrap_or(d.bank).clamp(0.5, 60.0),
                winding: variation(d.winding),
                seed,
            };
            ed.add_river(kind, river, &points)
                .ok_or("A river needs at least two points on dry ground, some metres apart.")?
        }
        "lake" | "pond" => {
            let d = if a.body == "pond" { Lake::pond() } else { Lake::large() };
            let lake = Lake {
                radius: a.radius.unwrap_or(d.radius).clamp(2.0, 600.0),
                depth: a.depth.unwrap_or(d.depth).clamp(0.3, 100.0),
                bank: a.bank.unwrap_or(d.bank).clamp(0.5, 100.0),
                variation: variation(d.variation),
                seed,
            };
            ed.place_lake(kind, lake, at).ok_or("The lake does not touch the world.")?
        }
        "sea" => {
            let d = Sea::default();
            let sea = Sea {
                depth: a.depth.unwrap_or(d.depth).clamp(0.5, 200.0),
                beach: a.bank.unwrap_or(d.beach).clamp(0.5, 150.0),
                variation: variation(d.variation),
                seed,
                ..d
            };
            let out = points.get(1).map(|p| *p - at).filter(|v| v.length() > 0.1);
            let out = out.map_or_else(|| Coast::nearest_edge(at), Vec2::normalize);
            ed.place_sea(kind, sea, at, out).ok_or("There is no room for a sea here.")?
        }
        "fill" => ed.fill_basin(kind, at).ok_or("There is no basin here that could hold water.")?,
        b => return Err(format!("Unknown body: {b}")),
    };
    let e = ed.doc.world().element(id).ok_or("The surface is missing.")?;
    Ok(describe(id, &e))
}

fn color(text: &str) -> Result<[u8; 3]> {
    let bad = || format!("Invalid color: {text}");
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii()).ok_or_else(bad)?;
    let n = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Felder, die beim Anlegen und beim Ändern gleich behandelt werden.
fn dress(
    e: &mut Element,
    size: Option<&[f32]>,
    yaw: Option<f32>,
    tag: Option<String>,
    tint: Option<&str>,
    shape: Option<&str>,
) -> Result<()> {
    let solid = |s: &[f32]| match s {
        [x, y, z] => Ok(Vec3::new(*x, *y, *z)),
        _ => Err("size needs [x, y, z] here".to_owned()),
    };
    if (tint.is_some() || shape.is_some()) && !matches!(e, Element::Surface(_)) {
        return Err("Only surfaces have a color and a shape.".into());
    }
    let tag = tag.map(|t| t.chars().take(40).collect::<String>());
    match e {
        Element::Object(o) => {
            if tag.is_some() {
                return Err("Objects have no tag. Use a marker or a surface.".into());
            }
            if let Some(s) = size {
                o.size = solid(s)?;
            }
            if let Some(y) = yaw {
                o.rotation = Quat::from_rotation_y((y % 360.0).to_radians());
            }
        }
        Element::Surface(s) => {
            match size {
                Some([x, z] | [x, _, z]) => s.size = Vec2::new(*x, *z),
                Some(_) => return Err("size needs [x, z] here".into()),
                None => {}
            }
            s.yaw = yaw.map_or(s.yaw, |y| y % 360.0);
            s.tag = tag.unwrap_or_else(|| s.tag.clone());
            if let Some(c) = tint {
                s.color = color(c)?;
            }
            if shape.is_some() && !matches!(s.shape, SurfaceShape::Rect | SurfaceShape::Ellipse) {
                return Err("The shape of rivers, lakes and seas cannot be changed.".into());
            }
            s.shape = match shape {
                Some("rect") => SurfaceShape::Rect,
                Some("ellipse") => SurfaceShape::Ellipse,
                Some(other) => return Err(format!("Unknown shape: {other}")),
                None => s.shape,
            };
        }
        Element::Marker(m) => {
            if let Some(s) = size {
                if !m.kind.is_zone() {
                    return Err("Of the markers only triggers have a size.".into());
                }
                m.size = solid(s)?;
            }
            m.yaw = yaw.map_or(m.yaw, |y| y % 360.0);
            m.tag = tag.unwrap_or_else(|| m.tag.clone());
        }
    }
    Ok(())
}

fn place(e: &mut Element, to: Vec3) {
    match e {
        Element::Object(o) => o.position = to,
        Element::Surface(s) => s.position = to,
        Element::Marker(m) => m.position = to,
    }
}

fn add(ed: &mut Editor, a: Add) -> Result<Value> {
    if a.elements.is_empty() || a.elements.len() > 1000 {
        return Err("elements needs 1 to 1000 entries".into());
    }
    let t = ed.doc.terrain();
    // Erst alles prüfen, dann alles anlegen: Ein Fehler lässt nichts Halbes zurück.
    let mut new = Vec::new();
    for (i, n) in a.elements.into_iter().enumerate() {
        let fail = |e: String| format!("elements[{i}]: {e}");
        check(ed, [[n.x, n.z]]).map_err(fail)?;
        let at = Vec3::new(n.x, n.y.unwrap_or_else(|| t.sample(n.x, n.z)), n.z);
        let mut e = if let Some(k) = kind_of(&ObjectKind::ALL, &n.r#type, ObjectKind::export_name) {
            Element::Object(GrayObject::new(k, at))
        } else if let Some(k) = kind_of(&SurfaceKind::ALL, &n.r#type, SurfaceKind::export_name) {
            Element::Surface(Surface::new(k, at, Vec2::splat(30.0)))
        } else if let Some(k) = kind_of(&MarkerKind::ALL, &n.r#type, MarkerKind::export_name) {
            Element::Marker(Marker::new(k, at))
        } else {
            return Err(fail(format!("unknown type {}", n.r#type)));
        };
        dress(&mut e, n.size.as_deref(), n.yaw, n.tag, n.color.as_deref(), n.shape.as_deref()).map_err(fail)?;
        if let (Element::Surface(s), None) = (&mut e, n.y) {
            s.position.y = s.basin_level(t).unwrap_or(at.y + if s.kind == SurfaceKind::Water { 1.0 } else { 0.3 });
        }
        if !e.is_valid() {
            return Err(fail("position or size out of range".into()));
        }
        new.push(e);
    }
    let group = if a.group && new.len() > 1 { ed.doc.new_id() } else { 0 };
    ed.doc.begin("KI-Agent: Setzen|AI agent: place");
    let mut placed = Vec::new();
    for mut e in new {
        e.set_group(group);
        let id = ed.doc.add(e.clone());
        placed.push(json!({ "id": number(id), "position": rounded(e.position()) }));
    }
    ed.doc.commit();
    Ok(if group == 0 { json!({ "elements": placed }) } else { json!({ "elements": placed, "group": group }) })
}

fn find(w: &World, id: u32) -> Result<ElementId> {
    [ElementId::Object(id), ElementId::Surface(id), ElementId::Marker(id)]
        .into_iter()
        .find(|i| w.element(*i).is_some())
        .ok_or_else(|| format!("There is no element with id {id}."))
}

fn find_all(w: &World, ids: &[u32]) -> Result<Vec<ElementId>> {
    ids.iter().map(|id| find(w, *id)).collect()
}

fn update(ed: &mut Editor, a: Update) -> Result<Value> {
    let w = ed.doc.world();
    let mut changed: Vec<(ElementId, Element)> = Vec::new();
    for c in a.elements {
        let fail = |e: String| format!("id {}: {e}", c.id);
        let id = find(w, c.id)?;
        // Dieselbe Nummer darf mehrfach vorkommen.
        let earlier = changed.iter().rposition(|(i, _)| *i == id).map(|i| changed.remove(i).1);
        let Some(mut e) = earlier.or_else(|| w.element(id)) else { continue };
        let old = e.position();
        let mut to = Vec3::new(c.x.unwrap_or(old.x), c.y.unwrap_or(old.y), c.z.unwrap_or(old.z));
        check(ed, [[to.x, to.z]]).map_err(fail)?;
        if c.on_ground {
            to.y = w.terrain.sample(to.x, to.z);
        }
        place(&mut e, to);
        dress(&mut e, c.size.as_deref(), c.yaw, c.tag, c.color.as_deref(), c.shape.as_deref()).map_err(fail)?;
        if !e.is_valid() {
            return Err(fail("position or size out of range".into()));
        }
        changed.push((id, e));
    }
    let result: Vec<Value> = changed.iter().map(|(id, e)| describe(*id, e)).collect();
    ed.doc.begin("KI-Agent: Ändern|AI agent: change");
    for (id, e) in changed {
        ed.doc.replace(id, e);
    }
    ed.doc.commit();
    Ok(json!({ "elements": result }))
}

fn save(ed: &mut Editor, jobs: &mut Jobs, a: Save) -> Result<Outcome> {
    let path = match (a.path, &ed.path) {
        (Some(p), current) if Some(&p) != current.as_ref() => {
            if !p.is_absolute() || p.extension().is_none_or(|e| e != project::EXTENSION) {
                return Err(format!("path must be absolute and end in .{}", project::EXTENSION));
            }
            if p.exists() {
                return Err("This file exists already. Choose another name.".into());
            }
            p
        }
        (_, Some(p)) => p.clone(),
        _ => return Err("The world has never been saved, so a path is needed.".into()),
    };
    ed.save_to(path.clone(), None, jobs);
    Ok(Job::wait(json!({ "saved": path })))
}

fn export(ed: &mut Editor, jobs: &mut Jobs, set: &Settings, a: Export) -> Result<Outcome> {
    let engine = kind_of(&Engine::ALL, &a.engine, Engine::folder_suffix)
        .ok_or_else(|| format!("Unknown engine: {}", a.engine))?;
    if !a.directory.is_absolute() || !a.directory.is_dir() {
        return Err("directory must be the absolute path of an existing folder".into());
    }
    let name = a.name.unwrap_or_else(|| ed.display_name(set));
    let folder = a.directory.join(format!("{}_{}", blockora_export::safe_name(&name), engine.folder_suffix()));
    let opt = ExportOptions {
        engine,
        directory: a.directory,
        name,
        terrain_mesh: true,
        heightmap_resolution: engine.heightmap_resolutions(ed.doc.terrain().cells()).first().copied().unwrap_or(0),
        language: set.language.export(),
    };
    ed.export(opt, jobs);
    Ok(Job::wait(json!({ "folder": folder })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(ed: &mut Editor, tool: &str, args: Value) -> Result<Value> {
        let (mut jobs, set) = (Jobs::default(), Settings::default());
        match run(tool, args, ed, &mut jobs, &set)? {
            Outcome::Done(v) => Ok(v),
            Outcome::Shot(_) => Ok(json!("Bild")),
            Outcome::Job(j) => Ok(j.result),
        }
    }

    #[test]
    fn every_listed_tool_exists() {
        for t in super::super::bridge::tools().as_array().expect("Liste") {
            let name = t["name"].as_str().expect("Name");
            assert_eq!(t["inputSchema"]["type"], "object", "{name}");
            assert!(t["description"].as_str().is_some_and(|d| d.len() > 20), "{name}");
            // Ein unbekanntes Feld muss jedes Werkzeug ablehnen, und keines darf fehlen.
            let e = call(&mut Editor::new(), name, json!({ "quatsch": 1 })).expect_err(name);
            assert!(e.starts_with("Invalid arguments"), "{name}: {e}");
        }
    }

    #[test]
    fn building_a_house_is_one_step() {
        let mut ed = Editor::new();
        let house = json!({ "group": true, "elements": [
            { "type": "wall", "x": 0, "z": 5, "size": [10, 3, 0.5] },
            { "type": "wall", "x": 5, "z": 0, "yaw": 90 },
            { "type": "trigger", "x": 0, "z": 0, "tag": "house", "size": [8, 3, 8] },
            { "type": "water", "x": 40, "z": 0, "color": "#112233", "shape": "rect", "size": [6, 8] },
        ]});
        let r = call(&mut ed, "add_elements", house).expect("Haus");
        assert!(r["group"].as_u64().is_some_and(|g| g > 0));
        let w = call(&mut ed, "get_world", json!({})).expect("Welt");
        assert_eq!(w["elements"].as_array().map(Vec::len), Some(4));
        assert_eq!(ed.doc.world().surfaces.values().next().map(|s| s.color), Some([0x11, 0x22, 0x33]));
        let undone = call(&mut ed, "undo", json!({})).expect("undo");
        assert_eq!(undone["steps"], json!(["AI agent: place"]));
        assert_eq!(ed.doc.world().elements().count(), 0);
    }

    #[test]
    fn one_mistake_changes_nothing() {
        let mut ed = Editor::new();
        for bad in [
            json!({ "type": "cube", "x": 99999, "z": 0 }),
            json!({ "type": "haus", "x": 0, "z": 0 }),
            json!({ "type": "cube", "x": 0, "z": 0, "size": [1, -1, 1] }),
            json!({ "type": "cube", "x": 0, "z": 0, "tag": "a" }),
            json!({ "type": "water", "x": 0, "z": 0, "color": "#äöü" }),
            json!({ "type": "start", "x": 0, "z": 0, "size": [1, 1, 1] }),
        ] {
            let e = call(&mut ed, "add_elements", json!({ "elements": [{ "type": "cube", "x": 0, "z": 0 }, bad] }));
            assert!(e.expect_err("Fehler").starts_with("elements[1]"));
        }
        assert_eq!(ed.doc.world().elements().count(), 0);
        assert!(ed.doc.undo_label().is_none());
    }

    #[test]
    fn update_delete_and_group() {
        let mut ed = Editor::new();
        let r = call(
            &mut ed,
            "add_elements",
            json!({ "elements": [
                { "type": "cube", "x": 0, "z": 0 }, { "type": "enemy", "x": 3, "z": 0 },
            ]}),
        );
        let r = r.expect("setzen");
        let id = |i: usize| r["elements"][i]["id"].clone();
        call(&mut ed, "sculpt", json!({ "brush": "raise", "points": [[20, 0]], "radius": 10, "amount": 4 }))
            .expect("heben");
        let moved = json!({ "elements": [{ "id": id(0), "x": 20, "on_ground": true, "yaw": 45 }] });
        let u = call(&mut ed, "update_elements", moved).expect("ändern");
        assert_eq!(u["elements"][0]["position"], json!([20.0, 4.0, 0.0]));
        assert_eq!(u["elements"][0]["yaw"], 45.0);
        call(&mut ed, "group_elements", json!({ "ids": [id(0), id(1)] })).expect("Gruppe");
        assert!(ed.can_ungroup());
        assert!(call(&mut ed, "delete_elements", json!({ "ids": [id(0), 999] })).is_err());
        call(&mut ed, "delete_elements", json!({ "ids": [id(0), id(1)] })).expect("löschen");
        assert_eq!(ed.doc.world().elements().count(), 0);
    }

    #[test]
    fn terrain_tools_report_the_result() {
        let mut ed = Editor::new();
        let r =
            call(&mut ed, "add_landform", json!({ "type": "plateau", "x": 100, "z": 0, "height": 20, "variation": 0 }));
        assert!(r.expect("Plateau")["ground_height_m"].as_f64().is_some_and(|h| (h - 20.0).abs() < 1.0));
        let r = call(&mut ed, "build_road", json!({ "points": [[-100, 0], [100, 0]] })).expect("Weg");
        assert!(r["length_m"].as_f64().is_some_and(|l| l >= 200.0));
        call(&mut ed, "sculpt", json!({ "brush": "cut_hole", "points": [[0, 90]], "radius": 4 })).expect("Loch");
        let h = call(&mut ed, "get_heights", json!({ "points": [[0, 90], [5000, 0], [200, 200]] })).expect("Höhen");
        assert_eq!(h["heights"], json!([null, null, 0.0]));
        let m = call(&mut ed, "measure", json!({ "from": [0, 0, 0], "to": [3, 0, 0] })).expect("messen");
        assert_eq!(m["jump_possible"]["running"], true);
    }

    #[test]
    fn water_bodies_of_every_kind() {
        let mut ed = Editor::new();
        call(&mut ed, "add_landform", json!({ "type": "hill", "x": -200, "z": 0, "height": 60, "radius": 250 }))
            .expect("Hügel");
        let sea = call(&mut ed, "add_water", json!({ "body": "sea", "points": [[300, 0], [400, 0]] })).expect("Meer");
        assert_eq!((sea["type"].clone(), sea["shape"].clone()), (json!("water"), json!("outline")));
        let lava = json!({ "body": "river", "type": "lava", "points": [[-180, 0], [0, 60], [380, 20]], "width": 12 });
        let river = call(&mut ed, "add_water", lava).expect("Fluss");
        assert_eq!((river["type"].clone(), river["shape"].clone()), (json!("lava"), json!("river")));
        for (body, kind) in [("lake", "ice"), ("pond", "swamp")] {
            let r = call(&mut ed, "add_water", json!({ "body": body, "type": kind, "points": [[0, -250]] }));
            assert_eq!(r.expect(body)["type"], kind);
        }
        let dry = call(&mut ed, "add_water", json!({ "body": "fill", "points": [[0, 400]] }));
        assert!(dry.is_err(), "{dry:?}");
        assert!(call(&mut ed, "add_water", json!({ "body": "river", "points": [[0, 0]] })).is_err());
        assert!(call(&mut ed, "add_water", json!({ "body": "lake", "points": [] })).is_err());
        let square = json!({ "elements": [{ "id": river["id"], "shape": "rect" }] });
        assert!(call(&mut ed, "update_elements", square).is_err());
        assert_eq!(ed.doc.world().surfaces.len(), 4);
        assert_eq!(ed.river.seed, 1, "Regler des Benutzers bleiben");
    }

    #[test]
    fn unsaved_work_and_foreign_files_are_safe() {
        let mut ed = Editor::new();
        call(&mut ed, "add_elements", json!({ "elements": [{ "type": "cube", "x": 0, "z": 0 }] })).expect("setzen");
        assert!(call(&mut ed, "new_world", json!({})).is_err());
        assert!(call(&mut ed, "save_world", json!({})).is_err());
        assert!(call(&mut ed, "save_world", json!({ "path": "/etc/passwd" })).is_err());
        assert!(call(&mut ed, "save_world", json!({ "path": "welt.blockora" })).is_err());
        assert!(call(&mut ed, "export_world", json!({ "engine": "godot", "directory": "relativ" })).is_err());
    }
}
