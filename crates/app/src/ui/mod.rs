//! Aufbau der Oberfläche: oben Menü, links Werkzeuge, rechts Eigenschaften,
//! unten Status, dazwischen die 3D-Ansicht.

mod dialogs;
pub mod file_dialog;
mod icons;
mod properties;
pub mod theme;
mod tools;
pub mod viewport;
mod widgets;

use crate::camera::OrbitCam;
use crate::editor::{Action, Dialog, Drag, Editor, GizmoMode, Tool};
use crate::i18n::{self, Lang};
use crate::jobs::Jobs;
use crate::physics::Respawn;
use crate::playtest::{self, Play, Session};
use crate::settings::Settings;
use crate::view::Scene;
use bevy::camera::Viewport;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::EguiContexts;
use bevy_egui::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, Context, CornerRadius, DragValue, Frame, Key, Layout, Margin,
    Modifiers, Panel, Rect, RichText, ScrollArea, Stroke, UiBuilder,
};
use blockora_core::{LandformKind, MarkerKind, ObjectKind, SurfaceKind};

/// Alles, was Bedienelemente lesen und ändern dürfen.
pub struct Cx<'a> {
    pub ed: &'a mut Editor,
    pub jobs: &'a mut Jobs,
    pub set: &'a mut Settings,
    pub cam: &'a mut OrbitCam,
    pub scene: &'a Scene,
    pub lang: Lang,
}

#[expect(clippy::too_many_arguments, reason = "Bevy-System")]
pub fn draw(
    mut contexts: EguiContexts,
    mut ed: ResMut<Editor>,
    mut jobs: ResMut<Jobs>,
    mut set: ResMut<Settings>,
    mut cam: ResMut<OrbitCam>,
    play: Res<Play>,
    mut looking: ResMut<viewport::Looking>,
    mut preview: ResMut<viewport::Preview>,
    scene: Res<Scene>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    diagnostics: Res<DiagnosticsStore>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut camera: Single<&mut Camera, With<crate::view::MainCamera>>,
    mut ready: Local<bool>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    if !*ready {
        // Schriften gelten erst ab dem nächsten Frame.
        theme::install(&ctx);
        *ready = true;
        return Ok(());
    }
    theme::warm_up(&ctx);
    if let Some(s) = &play.session {
        looking.0 = false;
        play_hud(&ctx, s, set.language);
        set_viewport(&mut camera, &window, ctx.viewport_rect());
        return Ok(());
    }
    let lang = set.language;
    let mut before = set.clone();
    let mut cx = Cx { ed: &mut ed, jobs: &mut jobs, set: &mut before, cam: &mut cam, scene: &scene, lang };
    let mut root = egui::Ui::new(
        ctx.clone(),
        "root".into(),
        UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()),
    );
    let bar = Frame::new().fill(theme::BAR).inner_margin(Margin::symmetric(10, 6));
    Panel::top("menu").frame(bar).show(&mut root, |ui| menu(ui, &mut cx));
    let fps = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed());
    let status_frame = Frame::new().fill(theme::BAR).inner_margin(Margin::symmetric(12, 4));
    Panel::bottom("status").frame(status_frame).show(&mut root, |ui| {
        status(ui, &mut cx, preview.cursor, fps);
    });
    let side = Frame::new().fill(theme::PANEL);
    Panel::left("tools").exact_size(248.0).resizable(false).frame(side).show(&mut root, |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| tools::show(ui, &mut cx));
        });
    });
    Panel::right("properties").exact_size(292.0).resizable(false).frame(side).show(&mut root, |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| properties::show(ui, &mut cx));
        });
    });
    CentralPanel::no_frame().show(&mut root, |ui| {
        viewport::show(ui, &mut cx, &keys, motion.delta, &mut looking, &mut preview);
    });
    // Erst nach der Ansicht: Ein im selben Frame beendeter Klick zählt zuerst.
    shortcuts(&ctx, &mut cx, &keys, looking.0, preview.cursor);
    dialogs::show(&ctx, &mut cx);
    toasts(&ctx, &mut cx);

    // Regler und Zahlenfelder ergeben einen Schritt, sobald sie losgelassen werden.
    let busy = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
    if cx.ed.doc.is_editing() && cx.ed.drag == Drag::None && !busy {
        cx.ed.doc.commit();
    }
    let rect = cx.cam.rect;
    if *set != before {
        *set = before;
    }
    set_viewport(&mut camera, &window, rect);
    Ok(())
}

/// Die 3D-Kamera zeichnet nur in `rect`; immer vollständig im Fenster.
fn set_viewport(camera: &mut Camera, window: &Window, rect: Rect) {
    let full = UVec2::new(window.physical_width(), window.physical_height());
    let k = window.scale_factor();
    let lo = UVec2::new((rect.min.x * k).round() as u32, (rect.min.y * k).round() as u32).min(full);
    let hi = UVec2::new((rect.max.x * k).round() as u32, (rect.max.y * k).round() as u32).min(full);
    let size = hi.saturating_sub(lo);
    camera.is_active = size.x > 0 && size.y > 0;
    if camera.is_active {
        camera.viewport = Some(Viewport { physical_position: lo, physical_size: size, ..default() });
    }
}

fn menu(ui: &mut egui::Ui, cx: &mut Cx) {
    let lang = cx.lang;
    let ctrl = lang.t("Strg|Ctrl");
    ui.horizontal(|ui| {
        ui.menu_button(lang.t("Datei|File"), |ui| {
            ui.set_min_width(230.0);
            let item = |ui: &mut egui::Ui, label: &'static str, key: String| {
                ui.add(Button::new(lang.t(label)).shortcut_text(key).frame(false)).clicked()
            };
            if item(ui, "Neu …|New …", format!("{ctrl} + N")) {
                cx.ed.request(Action::ShowNew, cx.jobs, cx.set);
            }
            if item(ui, "Öffnen …|Open …", format!("{ctrl} + O")) {
                cx.ed.request(Action::ShowOpen, cx.jobs, cx.set);
            }
            if !cx.set.recent.is_empty() {
                ui.separator();
                for p in cx.set.recent.clone() {
                    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    if ui.add(Button::new(name).frame(false)).on_hover_text(p.display().to_string()).clicked() {
                        cx.ed.request(Action::Open(p), cx.jobs, cx.set);
                    }
                }
            }
            ui.separator();
            if item(ui, "Speichern|Save", format!("{ctrl} + S")) {
                cx.ed.save(None, cx.jobs, cx.set);
            }
            if item(ui, "Speichern unter …|Save as …", format!("{ctrl} + {} + S", lang.t("Umschalt|Shift"))) {
                save_as(cx);
            }
            if item(ui, "Exportieren …|Export …", format!("{ctrl} + E")) {
                cx.ed.show_export(cx.set);
            }
            ui.separator();
            if item(ui, "Heightmap importieren …|Import heightmap …", String::new()) {
                cx.ed.request(Action::ShowImport, cx.jobs, cx.set);
            }
            if item(ui, "Mit Godot verbinden …|Connect to Godot …", String::new()) {
                cx.ed.show_godot(cx.set);
            }
            if item(ui, "KI-Agent verbinden …|Connect AI agent …", String::new()) {
                cx.ed.dialog = Some(Dialog::Agent);
            }
            ui.separator();
            if item(ui, "Beenden|Quit", format!("{ctrl} + Q")) {
                cx.ed.request(Action::Quit, cx.jobs, cx.set);
            }
        });
        if ui.button(lang.t("Hilfe|Help")).on_hover_text("F1").clicked() {
            cx.ed.dialog = Some(Dialog::Help);
        }
        ui.separator();
        let undo = cx.ed.doc.undo_label().map(|l| lang.t(l));
        let tip = format!("{}: {} ({ctrl} + Z)", lang.t("Rückgängig|Undo"), undo.unwrap_or("–"));
        ui.add_enabled_ui(undo.is_some(), |ui| {
            if widgets::icon_button(ui, icons::UNDO, &tip, false).clicked() {
                cx.ed.undo();
            }
        });
        let redo = cx.ed.doc.redo_label().map(|l| lang.t(l));
        let tip = format!("{}: {} ({ctrl} + Y)", lang.t("Wiederholen|Redo"), redo.unwrap_or("–"));
        ui.add_enabled_ui(redo.is_some(), |ui| {
            if widgets::icon_button(ui, icons::REDO, &tip, false).clicked() {
                cx.ed.redo();
            }
        });
        ui.separator();
        for (mode, icon, tip) in [
            (GizmoMode::Move, icons::MOVE, "Verschieben (W)|Move (W)"),
            (GizmoMode::Rotate, icons::ROTATE, "Drehen (E)|Rotate (E)"),
            (GizmoMode::Scale, icons::SCALE, "Skalieren (R)|Scale (R)"),
        ] {
            let on = cx.ed.tool == Tool::Select && cx.ed.gizmo == mode;
            if widgets::icon_button(ui, icon, lang.t(tip), on).clicked() {
                set_gizmo(cx, mode);
            }
        }
        ui.separator();
        let tip = lang.t("Am Raster einrasten (X)|Snap to grid (X)");
        if widgets::icon_button(ui, icons::SNAP, tip, cx.set.snap).clicked() {
            cx.set.snap = !cx.set.snap;
        }
        ui.add_enabled_ui(cx.set.snap, |ui| {
            ui.add(DragValue::new(&mut cx.set.grid).suffix(" m").range(0.05..=50.0).speed(0.05).max_decimals(2))
                .on_hover_text(lang.t("Rasterweite|Grid size"));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (l, label) in [(Lang::En, "EN"), (Lang::De, "DE")] {
                let on = cx.set.language == l;
                let text =
                    RichText::new(label).font(theme::medium(12.0)).color(if on { theme::ACCENT } else { theme::WEAK });
                if ui.add(Button::new(text).frame(false)).clicked() {
                    cx.set.language = l;
                }
            }
            ui.separator();
            let idle = !cx.jobs.is_blocking();
            if widgets::labeled(ui, icons::EXPORT, lang.t("Exportieren|Export"), true, idle)
                .on_hover_text(format!("{ctrl} + E"))
                .clicked()
            {
                cx.ed.show_export(cx.set);
            }
            let test = widgets::labeled(ui, icons::PLAY, lang.t("Testen|Test"), false, idle);
            if test
                .on_hover_text(lang.t("F5, mit Umschalt an der Kameraposition|F5, with Shift at the camera position"))
                .clicked()
            {
                playtest::start(cx.ed, cx.jobs, cx.cam, ui.input(|i| i.modifiers.shift));
            }
            links(ui, cx);
            let mark = if cx.ed.doc.is_modified() { " •" } else { "" };
            let name = format!("{}{mark}", cx.ed.display_name(cx.set));
            ui.with_layout(Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                ui.add(egui::Label::new(RichText::new(name).font(theme::medium(13.0)).color(theme::WEAK)).truncate());
            });
        });
    });
}

/// Zeigt laufende Verbindungen; ein Klick öffnet den passenden Dialog.
fn links(ui: &mut egui::Ui, cx: &mut Cx) {
    let lang = cx.lang;
    if let Some(live) = &cx.ed.live {
        let current = live.synced == Some(cx.ed.doc.state());
        let tip = if current {
            "Godot ist auf dem neuesten Stand|Godot is up to date"
        } else {
            "Änderungen werden übertragen|Sending changes"
        };
        if widgets::link(ui, "Godot", lang.t(tip), current).clicked() {
            cx.ed.show_godot(cx.set);
        }
    }
    if cx.set.agents {
        let tip = "KI-Agenten dürfen diese Welt bearbeiten|AI agents may edit this world";
        if widgets::link(ui, lang.t("KI|AI"), lang.t(tip), true).clicked() {
            cx.ed.dialog = Some(Dialog::Agent);
        }
    }
}

fn save_as(cx: &mut Cx) {
    let name = cx.ed.display_name(cx.set);
    cx.ed.dialog = Some(Dialog::File(file_dialog::FileDialog::save(cx.set, &name, None)));
}

fn set_gizmo(cx: &mut Cx, mode: GizmoMode) {
    if cx.ed.tool != Tool::Select {
        cx.ed.set_tool(Tool::Select);
    }
    cx.ed.gizmo = mode;
}

fn status(ui: &mut egui::Ui, cx: &mut Cx, cursor: Option<Vec3>, fps: Option<f64>) {
    let lang = cx.lang;
    let small = |s: String| RichText::new(s).size(11.5).color(theme::WEAK);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(small(format!("{:.0} FPS", fps.unwrap_or(0.0))));
            ui.separator();
            let cells = cx.ed.doc.terrain().cells();
            ui.label(small(format!("{cells} × {cells} m")));
            if let Some(p) = cursor {
                ui.separator();
                ui.label(small(format!("X {:.1}   Z {:.1}   {} {:.1} m", p.x, p.z, lang.t("Höhe|Height"), p.y)));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some((label, progress)) = cx.jobs.current() {
                    ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
                    let mut text = lang.t(label).to_owned();
                    if progress > 0.0 {
                        text += &format!("  {:.0} %", progress * 100.0);
                    }
                    ui.label(RichText::new(text).size(11.5).color(theme::TEXT));
                } else {
                    ui.add(egui::Label::new(small(lang.t(tools::hint(cx.ed)).to_owned())).truncate());
                }
            });
        });
    });
}

fn toasts(ctx: &Context, cx: &mut Cx) {
    cx.ed.toasts.retain(|t| t.since.elapsed().as_secs_f32() < if t.error { 9.0 } else { 4.0 });
    let mut close = None;
    let at = cx.cam.rect.center_bottom() - egui::vec2(0.0, 18.0);
    egui::Area::new("toasts".into()).order(egui::Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(at).show(
        ctx,
        |ui| {
            for (i, t) in cx.ed.toasts.iter().enumerate() {
                let line = if t.error { theme::DANGER } else { theme::ACCENT };
                let frame = Frame::new()
                    .fill(theme::BAR)
                    .stroke(Stroke::new(1.0, line.gamma_multiply(0.7)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 9));
                let r = frame.show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.label(&t.text);
                });
                if r.response.interact(egui::Sense::click()).clicked() {
                    close = Some(i);
                }
            }
        },
    );
    if let Some(i) = close {
        cx.ed.toasts.remove(i);
    }
}

fn shortcuts(ctx: &Context, cx: &mut Cx, keys: &ButtonInput<KeyCode>, looking: bool, cursor: Option<Vec3>) {
    if ctx.egui_wants_keyboard_input() || looking {
        return;
    }
    // Buchstaben nach Beschriftung (QWERTZ!), Ziffern nach Tastenposition.
    let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    if cx.ed.dialog.is_some() {
        return;
    }
    if hit(Modifiers::NONE, Key::F1) {
        cx.ed.dialog = Some(Dialog::Help);
    }
    let dragging = cx.ed.drag != Drag::None;
    if hit(Modifiers::NONE, Key::Escape) {
        if dragging {
            cx.ed.cancel_drag();
        } else if !cx.ed.road_points.is_empty() {
            cx.ed.road_points.clear();
        } else if cx.ed.measured.is_some() {
            cx.ed.measured = None;
        } else if !cx.ed.selection.is_empty() {
            cx.ed.selection.clear();
        } else {
            cx.ed.set_tool(Tool::Select);
        }
        return;
    }
    if cx.jobs.is_blocking() || dragging {
        return;
    }
    if hit(ctrl_shift, Key::S) {
        save_as(cx);
    } else if hit(Modifiers::CTRL, Key::S) {
        cx.ed.save(None, cx.jobs, cx.set);
    }
    if hit(ctrl_shift, Key::Z) || hit(Modifiers::CTRL, Key::Y) {
        cx.ed.redo();
    } else if hit(Modifiers::CTRL, Key::Z) {
        cx.ed.undo();
    }
    if hit(Modifiers::CTRL, Key::N) {
        cx.ed.request(Action::ShowNew, cx.jobs, cx.set);
    }
    if hit(Modifiers::CTRL, Key::O) {
        cx.ed.request(Action::ShowOpen, cx.jobs, cx.set);
    }
    if hit(Modifiers::CTRL, Key::Q) {
        cx.ed.request(Action::Quit, cx.jobs, cx.set);
    }
    if hit(Modifiers::CTRL, Key::E) {
        cx.ed.show_export(cx.set);
    }
    if hit(Modifiers::CTRL, Key::D) {
        cx.ed.duplicate_selection();
    }
    if hit(Modifiers::CTRL, Key::A) {
        cx.ed.select_all();
    }
    if hit(ctrl_shift, Key::G) {
        cx.ed.ungroup_selection();
    } else if hit(Modifiers::CTRL, Key::G) {
        cx.ed.group_selection();
    }
    if cx.ed.draws_path() {
        if hit(Modifiers::NONE, Key::Enter) {
            cx.ed.finish_path();
        }
        if hit(Modifiers::NONE, Key::Backspace) {
            cx.ed.road_points.pop();
        }
    }
    if hit(Modifiers::NONE, Key::M) {
        cx.ed.set_tool(Tool::Measure);
    }
    if hit(Modifiers::NONE, Key::Delete) {
        cx.ed.delete_selection();
    }
    if hit(Modifiers::NONE, Key::End) {
        cx.ed.drop_to_ground();
    }
    if hit(Modifiers::SHIFT, Key::F5) {
        playtest::start(cx.ed, cx.jobs, cx.cam, true);
    } else if hit(Modifiers::NONE, Key::F5) {
        playtest::start(cx.ed, cx.jobs, cx.cam, false);
    }
    if hit(Modifiers::NONE, Key::X) {
        cx.set.snap = !cx.set.snap;
    }
    if hit(Modifiers::NONE, Key::Q) {
        cx.ed.set_tool(Tool::Select);
    }
    if hit(Modifiers::NONE, Key::G) {
        cx.ed.set_tool(Tool::Generate);
    }
    if hit(Modifiers::NONE, Key::W) {
        set_gizmo(cx, GizmoMode::Move);
    }
    if hit(Modifiers::NONE, Key::E) {
        set_gizmo(cx, GizmoMode::Rotate);
    }
    if hit(Modifiers::NONE, Key::R) {
        if matches!(cx.ed.tool, Tool::Object(_) | Tool::Marker(_) | Tool::Prefab) {
            let turned = cx.ed.object_yaw + if cx.set.snap { cx.set.angle_snap } else { 15.0 };
            cx.ed.object_yaw = if turned > 180.0 { turned - 360.0 } else { turned };
        } else {
            set_gizmo(cx, GizmoMode::Scale);
        }
    }
    if hit(Modifiers::NONE, Key::F) {
        match (viewport::target_of(cx), cursor) {
            (Some(t), _) => cx.cam.frame(t.position, t.size.length()),
            (None, Some(p)) => cx.cam.focus = p,
            (None, None) => {
                let size = cx.ed.doc.terrain().cells() as f32;
                cx.cam.frame(Vec3::ZERO, size * 0.45);
            }
        }
    }
    // Umschaltzustand aus dem Ereignis selbst, damit auch bei niedriger Bildrate
    // nichts verloren geht. Umschalt + Ziffer liefert je nach Layout ein Sonderzeichen,
    // deshalb zählt dafür die Tastenposition.
    const DIGITS: [(Key, KeyCode); 9] = [
        (Key::Num1, KeyCode::Digit1),
        (Key::Num2, KeyCode::Digit2),
        (Key::Num3, KeyCode::Digit3),
        (Key::Num4, KeyCode::Digit4),
        (Key::Num5, KeyCode::Digit5),
        (Key::Num6, KeyCode::Digit6),
        (Key::Num7, KeyCode::Digit7),
        (Key::Num8, KeyCode::Digit8),
        (Key::Num9, KeyCode::Digit9),
    ];
    let event = ctx.input(|i| {
        i.events.iter().rev().find_map(|e| match e {
            egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } => {
                let k = physical_key.unwrap_or(*key);
                DIGITS.iter().position(|(d, _)| *d == k).map(|n| (n, *modifiers))
            }
            _ => None,
        })
    });
    let fallback = || {
        let n = DIGITS.iter().position(|(_, k)| keys.just_pressed(*k))?;
        Some((n, ctx.input(|i| i.modifiers)))
    };
    if let Some((n, m)) = event.or_else(fallback) {
        let tool = match (m.shift, m.ctrl, m.alt) {
            (false, false, false) => tools::BRUSHES.get(n).copied(),
            (true, false, false) => LandformKind::ALL.get(n).map(|k| Tool::Form(*k)),
            (false, true, false) => ObjectKind::ALL.get(n).map(|k| Tool::Object(*k)),
            (false, false, true) => {
                let marker = || MarkerKind::ALL.get(n.checked_sub(SurfaceKind::ALL.len())?).map(|k| Tool::Marker(*k));
                SurfaceKind::ALL.get(n).map(|k| Tool::Surface(*k)).or_else(marker)
            }
            _ => None,
        };
        if let Some(t) = tool {
            cx.ed.set_tool(t);
        }
    }
}

fn play_hud(ctx: &Context, s: &Session, lang: Lang) {
    let p = ctx.layer_painter(egui::LayerId::background());
    let rect = ctx.viewport_rect();
    p.circle(rect.center(), 2.5, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)));
    let label = |pos: egui::Pos2, anchor: Align2, text: String, color: Color32| {
        let g = p.layout_no_wrap(text, theme::medium(13.0), color);
        let r = anchor.anchor_size(pos, g.size() + egui::vec2(24.0, 14.0));
        p.rect_filled(r, 8, theme::BAR.gamma_multiply(0.85));
        p.galley(r.min + egui::vec2(12.0, 7.0), g, color);
    };
    let help = lang.t(
        "WASD gehen   Umschalt rennen   Leertaste springen   Esc beenden|WASD walk   Shift run   Space jump   Esc exit",
    );
    label(rect.center_bottom() - egui::vec2(0.0, 20.0), Align2::CENTER_BOTTOM, help.to_owned(), theme::TEXT);
    let f = s.physics.feet;
    let info = format!("{} {:.1} m   {:.1} m/s", lang.t("Höhe|Height"), f.y, s.speed);
    label(rect.left_top() + egui::vec2(20.0, 20.0), Align2::LEFT_TOP, info, theme::TEXT);
    if let Some(why) = s.just_respawned() {
        let text = lang.t(match why {
            Respawn::Fell => "Aus der Welt gefallen, zurück am Start|Fell out of the world, back at the start",
            Respawn::Burned => "In Lava verbrannt, zurück am Start|Burned in lava, back at the start",
        });
        label(rect.center_top() + egui::vec2(0.0, 20.0), Align2::CENTER_TOP, text.to_owned(), theme::DANGER);
    } else if let Some((kind, tag)) = &s.physics.inside {
        let [r, g, b] = kind.default_color();
        let text = format!("{}   Tag: {tag}", lang.t(i18n::surface(*kind)));
        let light = Color32::from_rgb(r.saturating_add(60), g.saturating_add(60), b.saturating_add(60));
        label(rect.center_top() + egui::vec2(0.0, 20.0), Align2::CENTER_TOP, text, light);
    }
    if let Some((kind, tag)) = &s.physics.zone {
        let [r, g, b] = kind.color();
        let text = match kind {
            MarkerKind::Goal => format!("{}   Tag: {tag}", lang.t("Ziel erreicht|Goal reached")),
            _ => format!("{}   Tag: {tag}", lang.t(i18n::marker(*kind))),
        };
        let light = Color32::from_rgb(r.saturating_add(40), g.saturating_add(40), b.saturating_add(20));
        label(rect.center_top() + egui::vec2(0.0, 58.0), Align2::CENTER_TOP, text, light);
    }
}
