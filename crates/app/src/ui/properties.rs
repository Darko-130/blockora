//! Rechte Leiste: Einstellungen des Werkzeugs oder der Auswahl.

use super::viewport::Measurement;
use super::{Cx, icons, theme, tools, widgets};
use crate::editor::{Body, Dialog, Tool};
use crate::i18n;
use crate::physics::MAX_SLOPE;
use bevy_egui::egui::{Align, Button, ComboBox, DragValue, Layout, RichText, Ui, collapsing_header::CollapsingHeader};
use blockora_core::element::{base, bounds};
use blockora_core::object::{MAX_SIZE, MIN_SIZE};
use blockora_core::{
    BrushKind, Element, ElementId, GrayObject, Lake, LandformKind, Marker, MarkerKind, Motion, Road, Surface,
    SurfaceKind, SurfaceShape, road, water,
};
use glam::{EulerRot, Quat, Vec3};
use std::collections::BTreeMap;

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let selected = if cx.ed.tool == Tool::Select { cx.ed.selected() } else { Vec::new() };
    match selected.as_slice() {
        [(id, Element::Object(o))] => object(ui, cx, *id, *o),
        [(id, Element::Surface(s))] => surface(ui, cx, *id, s),
        [(id, Element::Marker(m))] => marker(ui, cx, *id, m),
        [_, _, ..] => several(ui, cx, &selected),
        [] => {
            let title = lang.t(tools::name(cx.ed.tool));
            ui.heading(title);
            ui.label(RichText::new(lang.t(tools::hint(cx.ed))).color(theme::WEAK));
            ui.add_space(4.0);
            tool(ui, cx);
        }
    }
    ui.add_space(10.0);
    ui.separator();
    outline(ui, cx);
    ui.separator();
    view_options(ui, cx);
}

fn tool(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    match cx.ed.tool {
        Tool::Select => {}
        Tool::Brush(BrushKind::CutHole | BrushKind::FillHole) => {
            widgets::slider(ui, lang.t("Radius|Radius"), &mut cx.ed.hole_radius, 0.5..=100.0, " m", 1, true);
        }
        Tool::Brush(k) => {
            widgets::slider(ui, lang.t("Radius|Radius"), &mut cx.ed.radius, 1.0..=300.0, " m", 1, true)
                .on_hover_text(lang.t("Strg + Mausrad|Ctrl + wheel"));
            widgets::percent(ui, lang.t("Stärke|Strength"), &mut cx.ed.strength)
                .on_hover_text(lang.t("Umschalt + Mausrad|Shift + wheel"));
            widgets::percent(ui, lang.t("Weicher Rand|Soft edge"), &mut cx.ed.softness);
            if k == BrushKind::Flatten {
                ui.checkbox(&mut cx.ed.flatten_fixed, lang.t("Feste Zielhöhe|Fixed target height"));
                ui.add_enabled_ui(cx.ed.flatten_fixed, |ui| {
                    ui.add(
                        DragValue::new(&mut cx.ed.flatten_height)
                            .suffix(" m")
                            .speed(0.1)
                            .range(-500.0..=1500.0)
                            .max_decimals(2),
                    );
                });
            }
            if k == BrushKind::Noise {
                seed(ui, cx, |cx| &mut cx.ed.noise_seed);
            }
        }
        Tool::Ramp => {
            widgets::slider(ui, lang.t("Breite|Width"), &mut cx.ed.ramp_width, 1.0..=100.0, " m", 1, true);
            widgets::percent(ui, lang.t("Weicher Rand|Soft edge"), &mut cx.ed.ramp_softness);
        }
        Tool::Form(k) => form(ui, cx, k),
        Tool::Surface(k) => surface_preset(ui, cx, k),
        Tool::Object(k) => {
            let mut size = cx.ed.object_sizes[k as usize].to_array();
            if widgets::vec3(ui, lang.t("Maße (B, H, T)|Size (W, H, D)"), &mut size, 0.05, MIN_SIZE..=MAX_SIZE, " m") {
                cx.ed.object_sizes[k as usize] = Vec3::from_array(size);
            }
            widgets::slider(ui, lang.t("Drehung|Rotation"), &mut cx.ed.object_yaw, -180.0..=180.0, "°", 1, false);
            if ui.button(lang.t("Standardmaße|Default size")).clicked() {
                cx.ed.object_sizes[k as usize] = k.default_size();
            }
        }
        Tool::Marker(_) => {
            widgets::slider(ui, lang.t("Drehung|Rotation"), &mut cx.ed.object_yaw, -180.0..=180.0, "°", 1, false);
        }
        Tool::Prefab => prefab(ui, cx),
        Tool::Road => road_tool(ui, cx),
        Tool::Measure => measurement(ui, cx),
        Tool::Generate => generator(ui, cx),
    }
}

fn seed(ui: &mut Ui, cx: &mut Cx, get: impl for<'a> Fn(&'a mut Cx) -> &'a mut u32) {
    let lang = cx.lang;
    ui.horizontal(|ui| {
        ui.label("Seed");
        ui.add(DragValue::new(get(cx)));
        if widgets::icon_button(ui, icons::DICE, lang.t("Neuer Zufallswert|New random value"), false).clicked() {
            let s = get(cx);
            // Gut verteilte Folge, bleibt gut lesbar kurz.
            *s = (s.wrapping_mul(1_103_515_245).wrapping_add(12_345) >> 8) % 1_000_000;
        }
    });
}

fn form(ui: &mut Ui, cx: &mut Cx, k: LandformKind) {
    let lang = cx.lang;
    let long = k.is_elongated();
    let down = long || k == LandformKind::Crater;
    let lf = cx.ed.form(k);
    let radius = if long { "Halbe Länge|Half length" } else { "Radius|Radius" };
    widgets::slider(ui, lang.t(radius), &mut lf.radius, 5.0..=1000.0, " m", 0, true);
    if long {
        widgets::slider(ui, lang.t("Breite|Width"), &mut lf.width, 2.0..=400.0, " m", 1, true);
    }
    let height = if down { "Tiefe|Depth" } else { "Höhe|Height" };
    widgets::slider(ui, lang.t(height), &mut lf.height, 0.5..=400.0, " m", 1, true);
    if long {
        widgets::slider(ui, lang.t("Richtung|Direction"), &mut lf.angle, -180.0..=180.0, "°", 0, false);
    }
    widgets::percent(ui, lang.t("Unregelmäßigkeit|Irregularity"), &mut lf.variation);
    seed(ui, cx, move |cx| &mut cx.ed.form(k).seed);
    ui.checkbox(&mut cx.ed.vary_forms, lang.t("Jede Form anders|Vary each shape"));
    if k == LandformKind::Island {
        let lf = cx.ed.form(k);
        widgets::slider(ui, lang.t("Meeresspiegel|Sea level"), &mut lf.sea_level, -50.0..=50.0, " m", 1, false);
        ui.checkbox(&mut lf.sink_surroundings, lang.t("Umgebung zu Meer absenken|Sink surroundings into sea"));
        ui.checkbox(&mut cx.ed.island_sea, lang.t("Meer anlegen, falls keines da ist|Create sea if missing"));
    }
    if ui.button(lang.t("Zurücksetzen|Reset")).clicked() {
        *cx.ed.form(k) = blockora_core::Landform::preset(k);
    }
}

fn surface_preset(ui: &mut Ui, cx: &mut Cx, k: SurfaceKind) {
    let lang = cx.lang;
    let before = cx.ed.preset(k).body;
    let mut body = before;
    for row in [[Body::River, Body::Lake, Body::Pond], [Body::Sea, Body::Fill, Body::Area]] {
        widgets::segmented(ui, &mut body, &row.map(|b| (b, lang.t(i18n::body(b)))));
    }
    if body != before {
        cx.ed.preset(k).body = body;
        cx.ed.road_points.clear();
    }
    ui.add_space(4.0);
    match body {
        Body::River => river_settings(ui, cx),
        Body::Lake | Body::Pond => {
            lake_settings(ui, cx, body);
        }
        Body::Sea => sea_settings(ui, cx),
        Body::Fill => {}
        Body::Area => {
            let p = cx.ed.preset(k);
            shape(ui, lang, &mut p.shape);
            let label = lang.t("Abstand zum Boden|Offset from ground");
            widgets::slider(ui, label, &mut p.offset, -20.0..=50.0, " m", 1, false);
        }
    }
    let p = cx.ed.preset(k);
    ui.horizontal(|ui| {
        ui.label(lang.t("Farbe|Color"));
        ui.color_edit_button_srgb(&mut p.color);
    });
    ui.label(lang.t("Typ-Tag|Type tag"));
    ui.add(widgets::field(&mut p.tag).desired_width(f32::INFINITY).char_limit(64));
}

fn river_settings(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let r = &mut cx.ed.river;
    widgets::slider(ui, lang.t("Breite|Width"), &mut r.width, 1.0..=100.0, " m", 1, true)
        .on_hover_text(lang.t("Strg + Mausrad|Ctrl + wheel"));
    widgets::percent(ui, lang.t("Breite an der Quelle|Width at the source"), &mut r.source);
    r.source = r.source.max(0.1);
    widgets::slider(ui, lang.t("Tiefe|Depth"), &mut r.depth, 0.3..=30.0, " m", 1, true);
    widgets::slider(ui, lang.t("Flaches Ufer|Gentle bank"), &mut r.bank, 0.5..=60.0, " m", 1, true);
    widgets::percent(ui, lang.t("Windungen|Winding"), &mut r.winding);
    seed(ui, cx, |cx| &mut cx.ed.river.seed);
    ui.checkbox(&mut cx.ed.vary_forms, lang.t("Jede Form anders|Vary each shape"));
    let line = cx.ed.river.line(cx.ed.doc.world(), &cx.ed.road_points);
    if !line.is_empty() {
        let (length, drop) = water::measure(&line);
        value(ui, lang.t("Länge|Length"), format!("{length:.0} m"));
        value(ui, lang.t("Gefälle|Drop"), format!("{drop:.1} m"));
        if widgets::primary(ui, lang.t("Fluss anlegen|Build river"), true).clicked() {
            cx.ed.finish_path();
        }
    }
    if ui.button(lang.t("Zurücksetzen|Reset")).clicked() {
        cx.ed.river = Default::default();
    }
}

fn lake_settings(ui: &mut Ui, cx: &mut Cx, body: Body) {
    let lang = cx.lang;
    let pond = body == Body::Pond;
    let l = if pond { &mut cx.ed.pond } else { &mut cx.ed.lake };
    widgets::slider(ui, lang.t("Radius|Radius"), &mut l.radius, 2.0..=600.0, " m", 1, true)
        .on_hover_text(lang.t("Strg + Mausrad|Ctrl + wheel"));
    widgets::slider(ui, lang.t("Tiefe|Depth"), &mut l.depth, 0.3..=100.0, " m", 1, true);
    widgets::slider(ui, lang.t("Flaches Ufer|Gentle bank"), &mut l.bank, 0.5..=100.0, " m", 1, true);
    widgets::percent(ui, lang.t("Unregelmäßigkeit|Irregularity"), &mut l.variation);
    seed(ui, cx, move |cx| if pond { &mut cx.ed.pond.seed } else { &mut cx.ed.lake.seed });
    ui.checkbox(&mut cx.ed.vary_forms, lang.t("Jede Form anders|Vary each shape"));
    if ui.button(lang.t("Zurücksetzen|Reset")).clicked() {
        if pond { cx.ed.pond = Lake::pond() } else { cx.ed.lake = Lake::large() }
    }
}

fn sea_settings(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let s = &mut cx.ed.sea;
    widgets::slider(ui, lang.t("Tiefe|Depth"), &mut s.depth, 0.5..=200.0, " m", 1, true);
    widgets::slider(ui, lang.t("Strand|Beach"), &mut s.beach, 0.5..=150.0, " m", 1, true);
    widgets::slider(ui, lang.t("Spiegel unter dem Boden|Level below ground"), &mut s.below, 0.2..=50.0, " m", 1, true);
    widgets::percent(ui, lang.t("Buchten|Bays"), &mut s.variation);
    seed(ui, cx, |cx| &mut cx.ed.sea.seed);
    if ui.button(lang.t("Zurücksetzen|Reset")).clicked() {
        cx.ed.sea = Default::default();
    }
}

fn shape(ui: &mut Ui, lang: i18n::Lang, s: &mut SurfaceShape) -> bool {
    let options =
        [(SurfaceShape::Ellipse, lang.t("Ellipse|Ellipse")), (SurfaceShape::Rect, lang.t("Rechteck|Rectangle"))];
    widgets::segmented(ui, s, &options)
}

fn generator(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    seed(ui, cx, |cx| &mut cx.ed.generator.seed);
    let g = &mut cx.ed.generator;
    widgets::percent(ui, lang.t("Berge|Mountains"), &mut g.mountains);
    widgets::percent(ui, lang.t("Wasser|Water"), &mut g.water);
    widgets::percent(ui, lang.t("Rauheit|Roughness"), &mut g.roughness);
    ui.checkbox(&mut g.island, lang.t("Als Insel|As an island"));
    ui.checkbox(&mut cx.ed.generator_clear, lang.t("Alles andere entfernen|Remove everything else"));
    ui.add_space(4.0);
    if widgets::primary(ui, lang.t("Welt erzeugen|Generate world"), !cx.jobs.is_blocking()).clicked() {
        cx.ed.generate(cx.jobs);
    }
    ui.label(
        RichText::new(
            lang.t("Ersetzt das Terrain. Lässt sich rückgängig machen.|Replaces the terrain. Can be undone."),
        )
        .small()
        .color(theme::WEAK),
    );
}

fn value(ui: &mut Ui, label: &str, text: String) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        value_row(ui, label, text);
    });
}

fn value_row(ui: &mut Ui, label: &str, text: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::WEAK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(text));
    });
}

fn prefab(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let Some((name, p)) = &cx.ed.prefab else {
        return;
    };
    let (name, size) = (name.clone(), p.size());
    value(ui, lang.t("Name|Name"), name.replace('_', " "));
    value(ui, lang.t("Elemente|Elements"), p.len().to_string());
    value(ui, lang.t("Maße|Size"), format!("{:.1} × {:.1} × {:.1} m", size.x, size.y, size.z));
    widgets::slider(ui, lang.t("Drehung|Rotation"), &mut cx.ed.object_yaw, -180.0..=180.0, "°", 1, false);
    if ui.button(RichText::new(lang.t("Baustein löschen …|Delete prefab …")).color(theme::DANGER)).clicked() {
        cx.ed.dialog = Some(Dialog::DeletePrefab { name });
    }
}

fn road_tool(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let r = &mut cx.ed.road;
    widgets::slider(ui, lang.t("Breite|Width"), &mut r.width, 1.0..=50.0, " m", 1, true)
        .on_hover_text(lang.t("Strg + Mausrad|Ctrl + wheel"));
    widgets::slider(ui, lang.t("Böschung|Shoulder"), &mut r.shoulder, 0.5..=60.0, " m", 1, true)
        .on_hover_text(lang.t("Übergang zum Gelände auf jeder Seite|Transition to the terrain on each side"));
    widgets::slider(ui, lang.t("Gefälle glätten|Smooth slopes"), &mut r.smoothing, 0.0..=200.0, " m", 0, false)
        .on_hover_text(lang.t(
            "Je größer, desto gleichmäßiger die Steigung, dafür mehr Einschnitte und Dämme|Higher values give a steadier slope but deeper cuts and dams",
        ));
    if ui.button(lang.t("Zurücksetzen|Reset")).clicked() {
        cx.ed.road = Road::default();
    }
    let line = cx.ed.road.line(cx.ed.doc.terrain(), &cx.ed.road_points);
    if !line.is_empty() {
        let (length, steep) = road::measure(&line);
        value(ui, lang.t("Länge|Length"), format!("{length:.0} m"));
        value(ui, lang.t("Größte Steigung|Steepest slope"), format!("{steep:.0}°"));
        if widgets::primary(ui, lang.t("Weg anlegen|Build road"), true).clicked() {
            cx.ed.finish_road();
        }
    }
}

fn measurement(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let Some((a, b)) = cx.ed.measured else {
        return;
    };
    let m = Measurement::new(a, b);
    value(ui, lang.t("Abstand|Distance"), format!("{:.2} m", m.distance));
    value(ui, lang.t("Waagerecht|Horizontal"), format!("{:.2} m", m.run));
    value(ui, lang.t("Höhenunterschied|Height difference"), format!("{:+.2} m", m.rise));
    value(ui, lang.t("Steigung|Slope"), format!("{:.1}°", m.slope));
    ui.add_space(6.0);
    ui.label(RichText::new(lang.t("Mit der Testfigur|With the test character")).font(theme::medium(12.0)));
    let answer = |yes: bool| lang.t(if yes { "ja|yes" } else { "nein|no" }).to_owned();
    value(ui, lang.t("Steigung begehbar (bis 50°)|Walkable slope (up to 50°)"), answer(m.slope <= MAX_SLOPE));
    value(ui, lang.t("Sprung aus dem Gehen|Jump while walking"), answer(m.can_jump(false)));
    value(ui, lang.t("Sprung aus dem Rennen|Jump while running"), answer(m.can_jump(true)));
}

fn actions(ui: &mut Ui, cx: &mut Cx, ground: bool) {
    let lang = cx.lang;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if widgets::icon_button(ui, icons::COPY, lang.t("Duplizieren (Strg + D)|Duplicate (Ctrl + D)"), false).clicked()
        {
            cx.ed.duplicate_selection();
        }
        if ground
            && widgets::icon_button(ui, icons::GROUND, lang.t("Auf Boden setzen (Ende)|Drop to ground (End)"), false)
                .clicked()
        {
            cx.ed.drop_to_ground();
        }
        if cx.ed.can_group()
            && widgets::icon_button(ui, icons::GROUP, lang.t("Gruppieren (Strg + G)|Group (Ctrl + G)"), false).clicked()
        {
            cx.ed.group_selection();
        }
        let tip = lang.t("Gruppe auflösen (Strg + Umschalt + G)|Ungroup (Ctrl + Shift + G)");
        if cx.ed.can_ungroup() && widgets::icon_button(ui, icons::UNGROUP, tip, false).clicked() {
            cx.ed.ungroup_selection();
        }
        if widgets::icon_button(ui, icons::TRASH, lang.t("Löschen (Entf)|Delete (Del)"), false).clicked() {
            cx.ed.delete_selection();
        }
    });
    if ui.button(lang.t("Als Baustein speichern …|Save as prefab …")).clicked() {
        cx.ed.dialog = Some(Dialog::SavePrefab { name: String::new() });
    }
}

fn several(ui: &mut Ui, cx: &mut Cx, selected: &[(ElementId, Element)]) {
    let lang = cx.lang;
    let first = selected.first().map_or(0, |(_, e)| e.group());
    let one_group = first != 0 && selected.iter().all(|(_, e)| e.group() == first);
    let title = if one_group { lang.t("Gruppe|Group") } else { lang.t("Mehrere Elemente|Several elements") };
    ui.heading(title);
    let count = |f: fn(&Element) -> bool| selected.iter().filter(|(_, e)| f(e)).count();
    for (label, n) in [
        ("Objekte|Objects", count(|e| matches!(e, Element::Object(_)))),
        ("Flächen|Surfaces", count(|e| matches!(e, Element::Surface(_)))),
        ("Marker|Markers", count(|e| matches!(e, Element::Marker(_)))),
    ] {
        if n > 0 {
            value(ui, lang.t(label), n.to_string());
        }
    }
    let Some(b) = bounds(selected.iter().map(|(_, e)| e)) else {
        return;
    };
    let (from, size) = (base(b), b.1 - b.0);
    value(ui, lang.t("Maße|Size"), format!("{:.1} × {:.1} × {:.1} m", size.x, size.y, size.z));
    let mut p = from.to_array();
    if widgets::vec3(
        ui,
        lang.t("Position der Mitte (X, Y, Z)|Position of the centre (X, Y, Z)"),
        &mut p,
        0.05,
        -5000.0..=5000.0,
        " m",
    ) {
        let m = Motion::shift(Vec3::from_array(p) - from);
        cx.ed.move_elements("Verschieben|Move", selected, &m);
    }
    actions(ui, cx, true);
}

fn marker(ui: &mut Ui, cx: &mut Cx, id: ElementId, old: &Marker) {
    let lang = cx.lang;
    let mut m = old.clone();
    ui.heading(lang.t(i18n::marker(m.kind)));
    ComboBox::from_id_salt("marker").selected_text(lang.t(i18n::marker(m.kind))).width(ui.available_width()).show_ui(
        ui,
        |ui| {
            for k in MarkerKind::ALL {
                ui.selectable_value(&mut m.kind, k, lang.t(i18n::marker(k)));
            }
        },
    );
    if m.kind != old.kind {
        // Eigene Tags bleiben erhalten, Vorgaben wechseln mit.
        let fresh = Marker::new(m.kind, m.position);
        m.size = fresh.size;
        if m.tag == old.kind.default_tag() {
            m.tag = fresh.tag;
        }
    }
    ui.label(lang.t("Typ-Tag|Type tag"))
        .on_hover_text(lang.t("Landet beim Export in den Metadaten des Knotens|Exported as node metadata"));
    ui.add(widgets::field(&mut m.tag).desired_width(f32::INFINITY).char_limit(64));
    let mut p = m.position.to_array();
    if widgets::vec3(ui, lang.t("Position (X, Y, Z)|Position (X, Y, Z)"), &mut p, 0.05, -5000.0..=5000.0, " m") {
        m.position = Vec3::from_array(p);
    }
    widgets::slider(ui, lang.t("Drehung|Rotation"), &mut m.yaw, -180.0..=180.0, "°", 1, false);
    if m.kind.is_zone() {
        let mut s = m.size.to_array();
        if widgets::vec3(ui, lang.t("Maße (B, H, T)|Size (W, H, D)"), &mut s, 0.05, MIN_SIZE..=MAX_SIZE, " m") {
            m.size = Vec3::from_array(s);
        }
    }
    if m != *old {
        cx.ed.doc.begin("Marker ändern|Change marker");
        cx.ed.doc.replace(id, Element::Marker(m));
    }
    actions(ui, cx, true);
}

fn object(ui: &mut Ui, cx: &mut Cx, id: ElementId, mut o: GrayObject) {
    let lang = cx.lang;
    ui.heading(lang.t(i18n::object(o.kind)));
    let mut changed = false;
    let mut p = o.position.to_array();
    if widgets::vec3(ui, lang.t("Position (X, Y, Z)|Position (X, Y, Z)"), &mut p, 0.05, -5000.0..=5000.0, " m") {
        o.position = Vec3::from_array(p);
        changed = true;
    }
    let (y, x, z) = o.rotation.to_euler(EulerRot::YXZ);
    let clean = |v: f32| (v.to_degrees() * 100.0).round() / 100.0 + 0.0;
    let mut e = [clean(x), clean(y), clean(z)];
    if widgets::vec3(ui, lang.t("Drehung|Rotation"), &mut e, 0.5, -360.0..=360.0, "°") {
        let [x, y, z] = e.map(f32::to_radians);
        o.rotation = Quat::from_euler(EulerRot::YXZ, y, x, z).normalize();
        changed = true;
    }
    let mut s = o.size.to_array();
    if widgets::vec3(ui, lang.t("Maße (B, H, T)|Size (W, H, D)"), &mut s, 0.05, MIN_SIZE..=MAX_SIZE, " m") {
        o.size = Vec3::from_array(s);
        changed = true;
    }
    if changed {
        cx.ed.doc.begin("Objekt ändern|Change object");
        cx.ed.doc.replace(id, Element::Object(o));
    }
    actions(ui, cx, true);
}

fn surface(ui: &mut Ui, cx: &mut Cx, id: ElementId, old: &Surface) {
    let lang = cx.lang;
    let mut s = old.clone();
    ui.heading(i18n::surface_name(lang, &s));
    let kind = s.kind;
    // Flüsse und Ufer sind ins Gelände gegraben; ihre Form steht damit fest.
    let free = matches!(s.shape, SurfaceShape::Ellipse | SurfaceShape::Rect);
    ComboBox::from_id_salt("kind").selected_text(lang.t(i18n::surface(s.kind))).width(ui.available_width()).show_ui(
        ui,
        |ui| {
            for k in SurfaceKind::ALL {
                ui.selectable_value(&mut s.kind, k, lang.t(i18n::surface(k)));
            }
        },
    );
    if s.kind != kind {
        (s.color, s.tag) = (s.kind.default_color(), s.kind.default_tag().to_owned());
    }
    let ground = cx.ed.doc.terrain().sample(s.position.x, s.position.z);
    widgets::slider(ui, lang.t("Höhe|Height"), &mut s.position.y, ground - 30.0..=ground + 60.0, " m", 2, false);
    let level = s.basin_level(cx.ed.doc.terrain());
    if free {
        let fill = ui.add_enabled(level.is_some(), Button::new(lang.t(i18n::FILL)));
        let tip = lang.t(
        "Setzt die Höhe knapp unter den tiefsten Punkt am Rand|Sets the height just below the lowest point of the rim",
    );
        if let (true, Some(y)) = (fill.on_hover_text(tip).clicked(), level) {
            s.position.y = y;
        }
        ui.label(lang.t("Form|Shape"));
        shape(ui, lang, &mut s.shape);
    }
    let mut p = s.position.to_array();
    if widgets::vec3(ui, lang.t("Position (X, Y, Z)|Position (X, Y, Z)"), &mut p, 0.05, -5000.0..=5000.0, " m") {
        s.position = Vec3::from_array(p);
    }
    ui.label(lang.t("Ausdehnung (X, Z)|Extent (X, Z)"));
    ui.horizontal(|ui| {
        for v in [&mut s.size.x, &mut s.size.y] {
            ui.add(DragValue::new(v).suffix(" m").speed(0.2).range(1.0..=5000.0).max_decimals(1));
        }
        let cells = cx.ed.doc.terrain().cells() as f32;
        if free && ui.button(lang.t("Ganze Welt|Whole world")).clicked() {
            s.shape = SurfaceShape::Rect;
            s.size = glam::Vec2::splat(cells);
            (s.position.x, s.position.z, s.yaw) = (0.0, 0.0, 0.0);
        }
    });
    widgets::slider(ui, lang.t("Drehung|Rotation"), &mut s.yaw, -180.0..=180.0, "°", 1, false);
    ui.horizontal(|ui| {
        ui.label(lang.t("Farbe|Color"));
        ui.color_edit_button_srgb(&mut s.color);
    });
    ui.label(lang.t("Typ-Tag|Type tag"))
        .on_hover_text(lang.t("Landet beim Export in den Metadaten des Knotens|Exported as node metadata"));
    ui.add(widgets::field(&mut s.tag).desired_width(f32::INFINITY).char_limit(64));
    if s != *old {
        cx.ed.doc.begin("Fläche ändern|Change surface");
        cx.ed.doc.replace(id, Element::Surface(s));
    }
    actions(ui, cx, false);
}

fn outline(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let w = cx.ed.doc.world();
    // Gruppen als eine Zeile, danach alles Einzelne.
    let mut groups: BTreeMap<u32, Vec<ElementId>> = BTreeMap::new();
    let mut loose = Vec::new();
    for (id, g) in w.elements() {
        if g == 0 { loose.push(id) } else { groups.entry(g).or_default().push(id) }
    }
    let count = loose.len() + groups.len();
    let mut click = None;
    let title = format!("{} ({count})", lang.t("In dieser Welt|In this world"));
    CollapsingHeader::new(title).id_salt("outline").default_open(true).show_unindented(ui, |ui| {
        if count == 0 {
            ui.weak(lang.t("Noch nichts gesetzt|Nothing placed yet"));
        }
        ui.spacing_mut().item_spacing.y = 1.0;
        for (g, ids) in &groups {
            let label = format!("{} {g}  ({})", lang.t("Gruppe|Group"), ids.len());
            let on = ids.iter().all(|id| cx.ed.selection.contains(id));
            if widgets::row(ui, icons::GROUP, &label, on).clicked() {
                click = ids.first().copied();
            }
        }
        for id in loose {
            let (icon, label) = match w.element(id) {
                Some(Element::Surface(s)) => {
                    (tools::surface_icon(s.kind), format!("{}  {:.1} m", i18n::surface_name(lang, &s), s.position.y))
                }
                Some(Element::Object(o)) => {
                    (tools::object_icon(o.kind), format!("{} {}", lang.t(i18n::object(o.kind)), number(id)))
                }
                Some(Element::Marker(m)) => {
                    (tools::marker_icon(m.kind), format!("{}  {}", lang.t(i18n::marker(m.kind)), m.tag))
                }
                None => continue,
            };
            if widgets::row(ui, icon, &label, cx.ed.selection.contains(&id)).clicked() {
                click = Some(id);
            }
        }
    });
    if click.is_some() {
        let add = ui.input(|i| i.modifiers.shift) && cx.ed.tool == Tool::Select;
        if cx.ed.tool != Tool::Select {
            cx.ed.set_tool(Tool::Select);
        }
        cx.ed.select(click, add);
    }
}

fn number(id: ElementId) -> u32 {
    match id {
        ElementId::Object(i) | ElementId::Surface(i) | ElementId::Marker(i) => i,
    }
}

fn view_options(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    CollapsingHeader::new(lang.t("Einstellungen|Settings")).id_salt("view").show_unindented(ui, |ui| {
        ui.checkbox(&mut cx.set.ground_grid, lang.t("Meterraster anzeigen|Show metre grid"));
        ui.checkbox(&mut cx.set.shadows, lang.t("Schatten (aus = schneller)|Shadows (off = faster)"));
        ui.horizontal(|ui| {
            ui.label(lang.t("Winkelraster|Angle snap"));
            ui.add(DragValue::new(&mut cx.set.angle_snap).suffix("°").range(1.0..=90.0));
        });
        ui.horizontal(|ui| {
            ui.label(lang.t("Autosave alle|Autosave every"));
            ui.add(DragValue::new(&mut cx.set.autosave_minutes).suffix(" min").range(1..=60));
        });
    });
}
