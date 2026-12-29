//! Rechte Leiste: Einstellungen des Werkzeugs oder der Auswahl.

use super::{Cx, icons, theme, tools, widgets};
use crate::editor::{Selection, Tool};
use crate::i18n;
use bevy_egui::egui::{Button, ComboBox, DragValue, RichText, Ui, collapsing_header::CollapsingHeader};
use blockora_core::object::{MAX_SIZE, MIN_SIZE};
use blockora_core::{BrushKind, LandformKind, SurfaceKind, SurfaceShape};
use glam::{EulerRot, Quat, Vec3};

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    match cx.ed.selection {
        Some(Selection::Object(_)) if cx.ed.tool == Tool::Select => object(ui, cx),
        Some(Selection::Surface(_)) if cx.ed.tool == Tool::Select => surface(ui, cx),
        _ => {
            let title = lang.t(tools::name(cx.ed.tool));
            ui.heading(title);
            ui.label(RichText::new(lang.t(tools::hint(cx.ed.tool))).color(theme::WEAK));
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
    let p = cx.ed.preset(k);
    ui.label(lang.t("Form|Shape"));
    shape(ui, lang, &mut p.shape);
    widgets::slider(ui, lang.t("Abstand zum Boden|Offset from ground"), &mut p.offset, -20.0..=50.0, " m", 1, false);
    ui.horizontal(|ui| {
        ui.label(lang.t("Farbe|Color"));
        ui.color_edit_button_srgb(&mut p.color);
    });
    ui.label(lang.t("Typ-Tag|Type tag"));
    ui.add(widgets::field(&mut p.tag).desired_width(f32::INFINITY).char_limit(64));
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
    ui.checkbox(&mut cx.ed.generator_clear, lang.t("Flächen und Objekte entfernen|Remove surfaces and objects"));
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
        if widgets::icon_button(ui, icons::TRASH, lang.t("Löschen (Entf)|Delete (Del)"), false).clicked() {
            cx.ed.delete_selection();
        }
    });
}

fn object(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let Some((id, mut o)) = cx.ed.selected_object() else {
        return;
    };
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
        cx.ed.doc.set_object(id, Some(o));
    }
    actions(ui, cx, true);
}

fn surface(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let Some((id, old)) = cx.ed.selected_surface() else {
        return;
    };
    let mut s = old.clone();
    ui.heading(lang.t(i18n::surface(s.kind)));
    let kind = s.kind;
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
    let fill = ui.add_enabled(level.is_some(), Button::new(lang.t("Senke füllen|Fill basin")));
    let tip = lang.t(
        "Setzt die Höhe knapp unter den tiefsten Punkt am Rand|Sets the height just below the lowest point of the rim",
    );
    if let (true, Some(y)) = (fill.on_hover_text(tip).clicked(), level) {
        s.position.y = y;
    }
    ui.label(lang.t("Form|Shape"));
    shape(ui, lang, &mut s.shape);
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
        if ui.button(lang.t("Ganze Welt|Whole world")).clicked() {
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
    if cx.ed.doc.world().surfaces.get(&id) != Some(&s) {
        cx.ed.doc.begin("Fläche ändern|Change surface");
        cx.ed.doc.set_surface(id, Some(s));
    }
    actions(ui, cx, false);
}

fn outline(ui: &mut Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let w = cx.ed.doc.world();
    let count = w.objects.len() + w.surfaces.len();
    let mut click = None;
    CollapsingHeader::new(format!("{} ({count})", lang.t("In dieser Welt|In this world")))
        .id_salt("outline")
        .default_open(true)
        .show_unindented(ui, |ui| {
            if count == 0 {
                ui.weak(lang.t("Noch keine Flächen oder Objekte|No surfaces or objects yet"));
            }
            ui.spacing_mut().item_spacing.y = 1.0;
            for (id, s) in &w.surfaces {
                let sel = Selection::Surface(*id);
                let label = format!("{}  {:.1} m", lang.t(i18n::surface(s.kind)), s.position.y);
                if widgets::row(ui, tools::surface_icon(s.kind), &label, cx.ed.selection == Some(sel)).clicked() {
                    click = Some(sel);
                }
            }
            for (id, o) in &w.objects {
                let sel = Selection::Object(*id);
                let label = format!("{} {id}", lang.t(i18n::object(o.kind)));
                if widgets::row(ui, tools::object_icon(o.kind), &label, cx.ed.selection == Some(sel)).clicked() {
                    click = Some(sel);
                }
            }
        });
    if let Some(s) = click {
        cx.ed.set_tool(Tool::Select);
        cx.ed.selection = Some(s);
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
