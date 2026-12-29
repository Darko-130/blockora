//! Maus und Tastatur in der 3D-Ansicht: Kamera, Werkzeuge, Vorschau.

use super::{Cx, theme};
use crate::editor::{Drag, GizmoMode, Selection, Tool};
use crate::gizmo::{self, Snap, Target};
use crate::i18n;
use bevy::prelude::{ButtonInput, Color, Gizmos, KeyCode, Res, ResMut, Resource};
use bevy_egui::egui::{self, Color32, CursorIcon, Event, MouseWheelUnit, PointerButton, Pos2, Sense, Ui};
use blockora_core::brush::{Brush, ramp, ramp_rect};
use blockora_core::{BrushKind, Landform, Surface, Terrain};
use glam::{Vec2, Vec3};

/// Freies Umsehen mit gehaltener rechter Maustaste ist aktiv.
#[derive(Resource, Default)]
pub struct Looking(pub bool);

/// Linien, die im nächsten Bild in der Szene erscheinen.
#[derive(Resource, Default)]
pub struct Preview {
    lines: Vec<(Vec<Vec3>, Color32)>,
    pub cursor: Option<Vec3>,
}

pub fn draw_preview(mut preview: ResMut<Preview>, mut gizmos: Gizmos, play: Res<crate::playtest::Play>) {
    if play.session.is_some() {
        preview.lines.clear();
    }
    for (points, c) in preview.lines.drain(..) {
        gizmos.linestrip(points, Color::srgba_u8(c.r(), c.g(), c.b(), c.a()));
    }
}

fn drape(t: &Terrain, points: impl IntoIterator<Item = Vec2>) -> Vec<Vec3> {
    points.into_iter().map(|p| Vec3::new(p.x, t.sample(p.x, p.y) + 0.08, p.y)).collect()
}

fn circle(c: Vec2, r: f32) -> impl Iterator<Item = Vec2> {
    (0..=96).map(move |i| c + Vec2::from_angle(i as f32 / 96.0 * std::f32::consts::TAU) * r)
}

fn polyline(corners: &[Vec2]) -> Vec<Vec2> {
    corners.windows(2).flat_map(|w| (0..=24).map(|i| w[0].lerp(w[1], i as f32 / 24.0))).collect()
}

fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

/// Fläche aus zwei gegenüberliegenden Ecken; ein kurzer Klick ergibt 30 m.
/// In einer Senke füllt sie das Becken, sonst liegt sie knapp über dem Boden.
fn spanned_surface(cx: &mut Cx, kind: blockora_core::SurfaceKind, a: Vec3, b: Vec3) -> Surface {
    let d = (flat(b) - flat(a)).abs();
    let p = cx.ed.preset(kind).clone();
    let (center, size) = if d.max_element() < 1.0 {
        (flat(a), Vec2::splat(30.0))
    } else {
        ((flat(a) + flat(b)) * 0.5, d.max(Vec2::splat(1.0)))
    };
    let t = cx.ed.doc.terrain();
    let mut s = Surface::new(kind, Vec3::new(center.x, 0.0, center.y), size);
    (s.shape, s.color, s.tag) = (p.shape, p.color, p.tag);
    s.position.y = s.basin_level(t).unwrap_or(t.sample(center.x, center.y) + p.offset);
    s
}

fn form_outline(t: &Terrain, lf: &Landform, c: Vec2) -> Vec<Vec3> {
    if !lf.kind.is_elongated() {
        return drape(t, circle(c, lf.radius));
    }
    let a = lf.angle.to_radians();
    let u = Vec2::new(a.sin(), a.cos()) * lf.radius;
    let v = Vec2::new(a.cos(), -a.sin()) * lf.width * 0.5;
    drape(t, polyline(&[c - u - v, c + u - v, c + u + v, c - u + v, c - u - v]))
}

/// Pinsel mit den aktuellen Reglern; Umschalt glättet, Strg kehrt um.
fn brush(cx: &Cx, kind: BrushKind, shift: bool, ctrl: bool) -> Brush {
    use BrushKind::*;
    let kind = match (kind, shift, ctrl) {
        (CutHole, _, true) => FillHole,
        (FillHole, _, true) => CutHole,
        (CutHole | FillHole, ..) => kind,
        (_, true, _) => Smooth,
        (Raise, _, true) => Lower,
        (Lower, _, true) => Raise,
        _ => kind,
    };
    let hole = matches!(kind, CutHole | FillHole);
    Brush {
        kind,
        radius: if hole { cx.ed.hole_radius } else { cx.ed.radius },
        strength: cx.ed.strength,
        softness: if hole { 0.0 } else { cx.ed.softness },
        target: cx.ed.flatten_height,
        seed: cx.ed.noise_seed,
    }
}

fn stroke(cx: &mut Cx, b: Brush, from: Vec2, to: Vec2, dt: f32) {
    if let Some(r) = b.affected(cx.ed.doc.terrain(), from, to) {
        cx.ed.doc.edit_terrain(r, |t| b.stroke(t, from, to, dt));
    }
}

/// Nächstes Objekt oder nächste Fläche unter der Maus, wenn kein Terrain davor liegt.
fn pick(cx: &Cx, o: Vec3, d: Vec3) -> Option<Selection> {
    let w = cx.ed.doc.world();
    let ground = w.terrain.raycast(o, d, true).map_or(f32::INFINITY, |h| h.distance);
    let objects = w.objects.iter().filter_map(|(id, obj)| {
        let t = obj.raycast(cx.scene.object_mesh(*id)?, o, d)?;
        Some((t, Selection::Object(*id)))
    });
    let surfaces = w.surfaces.iter().filter_map(|(id, s)| Some((s.raycast(o, d)?, Selection::Surface(*id))));
    objects.chain(surfaces).filter(|(t, _)| *t <= ground + 0.02).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
}

/// Standfläche für neue Objekte: Terrain oder die Oberseite anderer Objekte.
fn placement(cx: &Cx, o: Vec3, d: Vec3) -> Option<Vec3> {
    let w = cx.ed.doc.world();
    let ground = w.terrain.raycast(o, d, false).map(|h| h.distance);
    let objects = w.objects.iter().filter_map(|(id, obj)| obj.raycast(cx.scene.object_mesh(*id)?, o, d));
    objects.chain(ground).min_by(f32::total_cmp).map(|t| o + d * t)
}

pub fn target_of(cx: &Cx) -> Option<Target> {
    match (cx.ed.selected_object(), cx.ed.selected_surface()) {
        (Some((_, o)), _) => Some(Target::object(&o)),
        (_, Some((_, s))) => Some(Target::surface(s)),
        _ => None,
    }
}

fn write_target(cx: &mut Cx, t: &Target) {
    let label = match cx.ed.gizmo {
        GizmoMode::Move => "Verschieben|Move",
        GizmoMode::Rotate => "Drehen|Rotate",
        GizmoMode::Scale => "Skalieren|Scale",
    };
    if let Some((id, mut o)) = cx.ed.selected_object() {
        t.write_object(&mut o);
        cx.ed.doc.begin(label);
        cx.ed.doc.set_object(id, Some(o));
    } else if let Some((id, s)) = cx.ed.selected_surface() {
        let mut s = s.clone();
        t.write_surface(&mut s);
        cx.ed.doc.begin(label);
        cx.ed.doc.set_surface(id, Some(s));
    }
}

pub fn show(
    ui: &mut Ui,
    cx: &mut Cx,
    keys: &ButtonInput<KeyCode>,
    motion: Vec2,
    looking: &mut Looking,
    preview: &mut Preview,
) {
    let rect = ui.available_rect_before_wrap();
    let r = ui.allocate_rect(rect, Sense::click_and_drag());
    cx.cam.rect = rect;
    let (mods, dt, pressed, down, pointer_delta) = ui.input(|i| {
        (i.modifiers, i.stable_dt.min(0.05), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.delta())
    });

    // --- Kamera -----------------------------------------------------------
    looking.0 = r.is_pointer_button_down_on() && ui.input(|i| i.pointer.secondary_down());
    if looking.0 {
        cx.cam.look(motion.x, motion.y);
        let axis = |a: KeyCode, b: KeyCode| keys.pressed(a) as i8 as f32 - keys.pressed(b) as i8 as f32;
        let dir = Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyE, KeyCode::KeyQ),
            axis(KeyCode::KeyS, KeyCode::KeyW),
        );
        let speed = (cx.cam.distance * 0.7).clamp(6.0, 250.0) * if mods.shift { 3.0 } else { 1.0 };
        cx.cam.fly(dir * speed * dt);
    }
    let orbit = r.dragged_by(PointerButton::Middle) || (mods.alt && r.dragged_by(PointerButton::Primary));
    if orbit {
        if mods.shift {
            cx.cam.pan(pointer_delta.x, pointer_delta.y);
        } else {
            cx.cam.orbit(pointer_delta.x, pointer_delta.y);
        }
    }
    if r.hovered() {
        let wheel: f32 = ui.input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    Event::MouseWheel { unit, delta, .. } => {
                        let v = if delta.y != 0.0 { delta.y } else { delta.x };
                        v * if *unit == MouseWheelUnit::Point { 1.0 } else { 60.0 }
                    }
                    _ => 0.0,
                })
                .sum()
        });
        if wheel != 0.0 {
            if mods.ctrl {
                scale_brush(cx, (wheel * 0.0025).exp());
            } else if mods.shift {
                cx.ed.strength = (cx.ed.strength + wheel * 0.0008).clamp(0.01, 1.0);
            } else {
                cx.cam.zoom(wheel);
            }
        }
    }

    // --- Werkzeuge --------------------------------------------------------
    preview.lines.clear();
    preview.cursor = None;
    if cx.jobs.is_blocking() {
        if cx.ed.drag != Drag::None {
            cx.ed.cancel_drag();
        }
        return;
    }
    let mouse = r.interact_pointer_pos().or(r.hover_pos());
    // Kurze Klicks können komplett in ein Bild fallen; dann ist die Taste schon wieder oben.
    let pressed = pressed && (r.is_pointer_button_down_on() || r.clicked()) && !mods.alt && !looking.0;
    if let Some(m) = mouse.filter(|_| !looking.0 && !orbit) {
        tool(ui, cx, preview, m, pressed, down, mods, dt);
    } else if cx.ed.drag != Drag::None && !down {
        cx.ed.cancel_drag();
    }
    draw_selection(ui, cx, preview, mouse);
}

pub fn scale_brush(cx: &mut Cx, f: f32) {
    match cx.ed.tool {
        Tool::Brush(BrushKind::CutHole | BrushKind::FillHole) => {
            cx.ed.hole_radius = (cx.ed.hole_radius * f).clamp(0.5, 100.0);
        }
        Tool::Form(k) => {
            let lf = cx.ed.form(k);
            lf.radius = (lf.radius * f).clamp(5.0, 1000.0);
        }
        Tool::Ramp => cx.ed.ramp_width = (cx.ed.ramp_width * f).clamp(1.0, 100.0),
        _ => cx.ed.radius = (cx.ed.radius * f).clamp(1.0, 300.0),
    }
}

#[expect(clippy::too_many_arguments, reason = "Eingabezustand eines Frames")]
fn tool(
    ui: &Ui,
    cx: &mut Cx,
    preview: &mut Preview,
    m: Pos2,
    pressed: bool,
    down: bool,
    mods: egui::Modifiers,
    dt: f32,
) {
    let (o, d) = cx.cam.ray(m);
    // Pinsel sehen Löcher als Boden, sonst ließen sie sich nicht mehr füllen.
    let ground = cx.ed.doc.terrain().raycast(o, d, false).map(|h| h.point);
    preview.cursor = ground;
    let grid = (cx.set.snap != mods.ctrl).then_some(cx.set.grid);
    let snapped = |p: Vec3| match grid {
        Some(g) => Vec3::new((p.x / g).round() * g, p.y, (p.z / g).round() * g),
        None => p,
    };
    match cx.ed.tool {
        Tool::Brush(kind) => {
            let mut b = brush(cx, kind, mods.shift, mods.ctrl);
            let Some(p) = ground else {
                if !down {
                    end_stroke(cx);
                }
                return;
            };
            if pressed {
                if kind == BrushKind::Flatten && !cx.ed.flatten_fixed {
                    cx.ed.flatten_height = p.y;
                    b.target = p.y;
                }
                cx.ed.doc.begin(i18n::brush(kind));
                cx.ed.drag = Drag::Stroke { last: flat(p) };
            }
            if let Drag::Stroke { last } = cx.ed.drag {
                if down || pressed {
                    stroke(cx, b, last, flat(p), dt);
                    cx.ed.drag = Drag::Stroke { last: flat(p) };
                }
                if !down {
                    end_stroke(cx);
                }
            }
            let t = cx.ed.doc.terrain();
            let color = match b.kind {
                BrushKind::CutHole => theme::DANGER,
                _ => theme::ACCENT,
            };
            preview.lines.push((drape(t, circle(flat(p), b.radius)), color));
            let inner = b.radius * (1.0 - b.softness);
            if b.softness > 0.02 && inner > 0.5 {
                preview.lines.push((drape(t, circle(flat(p), inner)), color.gamma_multiply(0.45)));
            }
        }
        Tool::Ramp => {
            if let (true, Some(p)) = (pressed, ground) {
                cx.ed.drag = Drag::Ramp { from: p };
            }
            let (width, soft) = (cx.ed.ramp_width, cx.ed.ramp_softness);
            let Some(p) = ground else {
                if !down {
                    cx.ed.drag = Drag::None;
                }
                return;
            };
            if let Drag::Ramp { from } = cx.ed.drag {
                if down {
                    let dir = (flat(p) - flat(from)).normalize_or_zero();
                    let side = dir.perp() * width * 0.5;
                    let line = |off: Vec2| {
                        let k = |a: Vec3| Vec3::new(a.x + off.x, a.y + 0.1, a.z + off.y);
                        vec![k(from), k(p)]
                    };
                    for off in [side, Vec2::ZERO, -side] {
                        preview.lines.push((line(off), theme::ACCENT));
                    }
                    let (run, rise) = (flat(p).distance(flat(from)), p.y - from.y);
                    let deg = rise.abs().atan2(run.max(0.01)).to_degrees();
                    cursor_note(ui, m, &format!("{run:.1} m   {rise:+.1} m   {deg:.0}°"));
                } else {
                    cx.ed.drag = Drag::None;
                    if let Some(rect) = ramp_rect(cx.ed.doc.terrain(), from, p, width) {
                        cx.ed.doc.begin("Rampe|Ramp");
                        cx.ed.doc.edit_terrain(rect, |t| ramp(t, from, p, width, soft));
                        cx.ed.doc.commit();
                    }
                }
            } else {
                preview.lines.push((drape(cx.ed.doc.terrain(), circle(flat(p), width * 0.5)), theme::ACCENT));
            }
        }
        Tool::Form(kind) => {
            if let (true, Some(p)) = (pressed, ground) {
                cx.ed.drag = Drag::Form { at: p };
            }
            let at = match (cx.ed.drag, ground) {
                (Drag::Form { at }, _) => at,
                (_, Some(p)) => p,
                _ => return,
            };
            if let (Drag::Form { .. }, Some(p)) = (cx.ed.drag, ground) {
                let v = flat(p) - flat(at);
                let moved = cx.cam.project(at).is_some_and(|s| (s - m).length() > 12.0);
                if kind.is_elongated() && moved {
                    cx.ed.form(kind).angle = v.x.atan2(v.y).to_degrees();
                }
            }
            let lf = *cx.ed.form(kind);
            preview.lines.push((form_outline(cx.ed.doc.terrain(), &lf, flat(at)), theme::ACCENT));
            let up = if kind.is_elongated() { -lf.height } else { lf.height };
            preview.lines.push((vec![at, at + Vec3::Y * up], theme::ACCENT));
            if matches!(cx.ed.drag, Drag::Form { .. }) && !down {
                cx.ed.drag = Drag::None;
                cx.ed.place_landform(kind, at);
            }
        }
        Tool::Surface(kind) => {
            if let (true, Some(p)) = (pressed, ground) {
                cx.ed.drag = Drag::Surface { from: snapped(p) };
            }
            let Some(p) = ground.map(snapped) else {
                if !down {
                    cx.ed.drag = Drag::None;
                }
                return;
            };
            let from = if let Drag::Surface { from } = cx.ed.drag { from } else { p };
            let s = spanned_surface(cx, kind, from, p);
            let mut line = s.world_outline();
            line.extend(line.first().copied());
            let [r, g, b] = s.color;
            preview.lines.push((line, Color32::from_rgb(r, g, b)));
            if matches!(cx.ed.drag, Drag::Surface { .. }) {
                cursor_note(ui, m, &format!("{:.1} × {:.1} m", s.size.x, s.size.y));
                if !down {
                    cx.ed.drag = Drag::None;
                    cx.ed.doc.begin(i18n::surface(kind));
                    let id = cx.ed.doc.add_surface(s);
                    cx.ed.doc.commit();
                    after_placing(cx, Selection::Surface(id), mods.shift);
                }
            }
        }
        Tool::Object(kind) => {
            let Some(p) = placement(cx, o, d).map(snapped) else {
                return;
            };
            let obj = cx.ed.pending_object(kind, p);
            preview.lines.extend(box_lines(&obj.corners()).map(|l| (l, theme::ACCENT)));
            if pressed {
                cx.ed.doc.begin(i18n::object(kind));
                let id = cx.ed.doc.add_object(obj);
                cx.ed.doc.commit();
                after_placing(cx, Selection::Object(id), mods.shift);
            }
        }
        Tool::Select => {
            if let Drag::Gizmo(g) = cx.ed.drag {
                if down {
                    let snap = Snap { grid, angle: (cx.set.snap != mods.ctrl).then_some(cx.set.angle_snap) };
                    if let Some(t) = g.update(&*cx.cam, m, snap) {
                        write_target(cx, &t);
                    }
                } else {
                    cx.ed.drag = Drag::None;
                    cx.ed.doc.commit();
                }
            } else if pressed {
                let grabbed = target_of(cx).and_then(|t| {
                    let h = gizmo::pick(&*cx.cam, cx.ed.gizmo, &t, m)?;
                    gizmo::begin(&*cx.cam, cx.ed.gizmo, t, h, m)
                });
                match grabbed {
                    Some(g) => {
                        cx.ed.doc.commit();
                        cx.ed.drag = Drag::Gizmo(g);
                    }
                    None => cx.ed.selection = pick(cx, o, d),
                }
            }
        }
        Tool::Generate => {}
    }
}

fn end_stroke(cx: &mut Cx) {
    if matches!(cx.ed.drag, Drag::Stroke { .. }) {
        cx.ed.drag = Drag::None;
        cx.ed.doc.commit();
    }
}

/// Nach dem Setzen direkt anpassen; mit Umschalt weitere setzen.
fn after_placing(cx: &mut Cx, new: Selection, keep_tool: bool) {
    if !keep_tool {
        cx.ed.tool = Tool::Select;
        cx.ed.selection = Some(new);
    }
}

fn box_lines(c: &[Vec3; 8]) -> impl Iterator<Item = Vec<Vec3>> {
    let l = |ids: &[usize]| ids.iter().map(|i| c[*i]).collect::<Vec<_>>();
    vec![l(&[0, 1, 5, 4, 0, 2, 3, 7, 6, 2]), l(&[1, 3]), l(&[5, 7]), l(&[4, 6])].into_iter()
}

fn cursor_note(ui: &Ui, m: Pos2, text: &str) {
    let p = ui.painter();
    let g = p.layout_no_wrap(text.to_owned(), theme::medium(12.0), Color32::WHITE);
    let rect = egui::Rect::from_min_size(m + egui::vec2(18.0, 14.0), g.size() + egui::vec2(16.0, 10.0));
    p.rect_filled(rect, 6, theme::BAR.gamma_multiply(0.92));
    p.galley(rect.min + egui::vec2(8.0, 5.0), g, Color32::WHITE);
}

fn draw_selection(ui: &Ui, cx: &Cx, preview: &mut Preview, mouse: Option<Pos2>) {
    if cx.ed.tool != Tool::Select {
        return;
    }
    if let Some((_, o)) = cx.ed.selected_object() {
        preview.lines.extend(box_lines(&o.corners()).map(|l| (l, theme::ACCENT)));
    }
    if let Some((_, s)) = cx.ed.selected_surface() {
        let mut line = s.world_outline();
        line.iter_mut().for_each(|p| p.y += 0.05);
        line.extend(line.first().copied());
        preview.lines.push((line, theme::ACCENT));
    }
    if let Some(t) = target_of(cx) {
        let hot = match cx.ed.drag {
            Drag::Gizmo(g) => Some(g.handle()),
            _ => mouse.and_then(|m| gizmo::pick(&*cx.cam, cx.ed.gizmo, &t, m)),
        };
        if hot.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        gizmo::draw(ui.painter(), &*cx.cam, cx.ed.gizmo, &t, hot);
    }
}
