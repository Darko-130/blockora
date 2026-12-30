//! Maus und Tastatur in der 3D-Ansicht: Kamera, Werkzeuge, Vorschau.

use super::{Cx, theme, tools};
use crate::editor::{Body, Drag, GizmoMode, Tool};
use crate::gizmo::{self, Snap, Target};
use crate::i18n;
use crate::physics;
use bevy::prelude::{ButtonInput, Color, Gizmos, KeyCode, Res, ResMut, Resource};
use bevy_egui::egui::{self, Color32, CursorIcon, Event, MouseWheelUnit, PointerButton, Pos2, Sense, Ui};
use blockora_core::brush::{Brush, ramp, ramp_rect};
use blockora_core::water::{self, RiverPoint};
use blockora_core::{BrushKind, Coast, Element, ElementId, Landform, MarkerKind, Surface, SurfaceKind, Terrain, road};
use glam::{Vec2, Vec3};
use std::collections::BTreeSet;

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

/// Aus der Ferne wären Marker nur wenige Pixel groß. Dann steht an ihrer Stelle ein Symbol
/// in fester Größe.
fn badges(cx: &Cx) -> impl Iterator<Item = (ElementId, MarkerKind, Pos2)> {
    cx.ed.doc.world().markers.iter().filter_map(|(id, m)| {
        let middle = m.position + Vec3::Y * m.size.y * 0.5;
        let small = m.size.y / cx.cam.world_per_point(middle) < 26.0;
        let at = cx.cam.project(middle).filter(|p| small && cx.cam.rect.contains(*p))?;
        Some((ElementId::Marker(*id), m.kind, at))
    })
}

const BADGE: f32 = 10.0;

fn draw_badges(ui: &Ui, cx: &Cx) {
    let p = ui.painter();
    for (id, kind, at) in badges(cx) {
        let [r, g, b] = kind.color();
        let on = cx.ed.selection.contains(&id);
        let ring = if on { Color32::WHITE } else { Color32::from_black_alpha(150) };
        p.circle(at, BADGE, Color32::from_rgb(r, g, b), egui::Stroke::new(if on { 2.0 } else { 1.0 }, ring));
        let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(BADGE * 1.3));
        tools::marker_icon(kind).paint(p, rect, Color32::from_rgb(20, 22, 26));
    }
}

/// Nächstes Element unter der Maus, wenn kein Terrain davor liegt. Auslöser
/// umschließen oft andere Dinge und zählen deshalb nur, wenn sonst nichts getroffen ist.
fn pick(cx: &Cx, m: Pos2, o: Vec3, d: Vec3) -> Option<ElementId> {
    if let Some((id, ..)) = badges(cx).find(|(.., at)| at.distance(m) <= BADGE + 1.0) {
        return Some(id);
    }
    let w = cx.ed.doc.world();
    let ground = w.terrain.raycast(o, d, true).map_or(f32::INFINITY, |h| h.distance);
    let nearest = |hits: &mut dyn Iterator<Item = (f32, ElementId)>| {
        hits.filter(|(t, _)| *t <= ground + 0.02).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
    };
    let mut objects = w.objects.iter().filter_map(|(id, obj)| {
        let t = obj.raycast(cx.scene.object_mesh(*id)?, o, d)?;
        Some((t, ElementId::Object(*id)))
    });
    let mut surfaces = w.surfaces.iter().filter_map(|(id, s)| Some((s.raycast(o, d)?, ElementId::Surface(*id))));
    let marker = |zone: bool| {
        w.markers.iter().filter(move |(_, m)| m.kind.is_zone() == zone).filter_map(|(id, m)| {
            let t = m.raycast(cx.scene.marker_mesh(*id)?, o, d)?;
            Some((t, ElementId::Marker(*id)))
        })
    };
    let solid = nearest(&mut objects.by_ref().chain(marker(false)));
    // Ein Auslöser im Meer soll greifbar bleiben, deshalb kommt er vor den Flächen.
    solid.or_else(|| nearest(&mut marker(true))).or_else(|| nearest(&mut surfaces))
}

/// Standfläche für neue Objekte: Terrain oder die Oberseite anderer Objekte.
fn placement(cx: &Cx, o: Vec3, d: Vec3) -> Option<Vec3> {
    let w = cx.ed.doc.world();
    let ground = w.terrain.raycast(o, d, false).map(|h| h.distance);
    let objects = w.objects.iter().filter_map(|(id, obj)| obj.raycast(cx.scene.object_mesh(*id)?, o, d));
    objects.chain(ground).min_by(f32::total_cmp).map(|t| o + d * t)
}

pub fn target_of(cx: &Cx) -> Option<Target> {
    Target::of(&cx.ed.selected())
}

fn write_target(cx: &mut Cx, g: &gizmo::GizmoDrag, t: &Target) {
    let label = match cx.ed.gizmo {
        GizmoMode::Move => "Verschieben|Move",
        GizmoMode::Rotate => "Drehen|Rotate",
        GizmoMode::Scale => "Skalieren|Scale",
    };
    let start = std::mem::take(&mut cx.ed.grabbed);
    if let [(id, e)] = start.as_slice() {
        let mut e = e.clone();
        t.write(&mut e);
        cx.ed.doc.begin(label);
        cx.ed.doc.replace(*id, e);
    } else {
        cx.ed.move_elements(label, &start, &g.start().motion_to(t));
    }
    cx.ed.grabbed = start;
}

/// Alles, was vollständig im Rahmen liegt; bei Flächen verhindert das, dass
/// das Meer ständig mit ausgewählt wird.
fn framed(cx: &Cx, frame: egui::Rect) -> BTreeSet<ElementId> {
    let w = cx.ed.doc.world();
    let inside = |id: &ElementId| {
        let points = match w.element(*id) {
            Some(e @ Element::Surface(_)) => e.hull(),
            Some(Element::Object(o)) => vec![o.center()],
            Some(Element::Marker(m)) => vec![m.position + Vec3::Y * m.size.y * 0.5],
            None => return false,
        };
        points.iter().all(|p| cx.cam.project(*p).is_some_and(|s| frame.contains(s)))
    };
    w.elements().map(|(id, _)| id).filter(inside).collect()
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
        tool(ui, cx, preview, m, pressed, down, r.double_clicked(), mods, dt);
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
        Tool::Surface(k) => match cx.ed.preset(k).body {
            Body::River => cx.ed.river.width = (cx.ed.river.width * f).clamp(1.0, 100.0),
            Body::Lake => cx.ed.lake.radius = (cx.ed.lake.radius * f).clamp(2.0, 600.0),
            Body::Pond => cx.ed.pond.radius = (cx.ed.pond.radius * f).clamp(2.0, 600.0),
            _ => {}
        },
        Tool::Road => cx.ed.road.width = (cx.ed.road.width * f).clamp(1.0, 50.0),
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
    double: bool,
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
        Tool::Surface(kind) if cx.ed.surface_presets[kind as usize].body != Body::Area => {
            water_tool(ui, cx, preview, kind, m, ground, pressed, down, mods.shift);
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
                    after_placing(cx, [ElementId::Surface(id)].into(), mods.shift);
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
                after_placing(cx, [ElementId::Object(id)].into(), mods.shift);
            }
        }
        Tool::Marker(kind) => {
            let Some(p) = placement(cx, o, d).map(snapped) else {
                return;
            };
            let e = Element::Marker(cx.ed.pending_marker(kind, p));
            preview.lines.extend(outline(&e).into_iter().map(|l| (l, theme::ACCENT)));
            if pressed {
                cx.ed.doc.begin(i18n::marker(kind));
                let id = cx.ed.doc.add(e);
                cx.ed.doc.commit();
                after_placing(cx, [id].into(), mods.shift);
            }
        }
        Tool::Prefab => {
            let Some(p) = placement(cx, o, d).map(snapped) else {
                return;
            };
            if let Some((_, prefab)) = &cx.ed.prefab {
                for e in prefab.place(p, cx.ed.object_yaw, 0).iter().take(MAX_OUTLINES) {
                    preview.lines.extend(outline(e).into_iter().map(|l| (l, theme::ACCENT)));
                }
            }
            if pressed {
                let ids = cx.ed.place_prefab(p);
                after_placing(cx, ids, mods.shift);
            }
        }
        Tool::Road => {
            let Some(points) = click_path(cx, m, ground, pressed) else {
                return;
            };
            let line = cx.ed.road.line(cx.ed.doc.terrain(), &points);
            draw_road(cx, preview, &line);
            if line.is_empty() {
                if let Some(p) = ground {
                    let ring = circle(flat(p), cx.ed.road.width * 0.5);
                    preview.lines.push((drape(cx.ed.doc.terrain(), ring), theme::ACCENT));
                }
            } else {
                let (length, steep) = road::measure(&line);
                cursor_note(ui, m, &format!("{length:.0} m   max. {steep:.0}°"));
            }
        }
        Tool::Measure => {
            let Some(p) = placement(cx, o, d) else {
                if !down {
                    cx.ed.drag = Drag::None;
                }
                return;
            };
            if pressed {
                cx.ed.drag = Drag::Measure { from: p };
            }
            if let Drag::Measure { from } = cx.ed.drag {
                cx.ed.measured = (from.distance(p) > 0.01).then_some((from, p));
                if !down {
                    cx.ed.drag = Drag::None;
                }
            }
        }
        Tool::Select => match cx.ed.drag {
            Drag::Gizmo(g) if down => {
                let snap = Snap { grid, angle: (cx.set.snap != mods.ctrl).then_some(cx.set.angle_snap) };
                if let Some(t) = g.update(&*cx.cam, m, snap) {
                    write_target(cx, &g, &t);
                }
            }
            Drag::Gizmo(_) => {
                cx.ed.drag = Drag::None;
                cx.ed.doc.commit();
                // Der Griff liegt oft genau über dem Element, das doppelt angeklickt wurde.
                if double {
                    cx.ed.selection = pick(cx, m, o, d).into_iter().collect();
                }
            }
            _ => {
                if pressed {
                    let grabbed = target_of(cx).filter(|_| !mods.shift).and_then(|t| {
                        let h = gizmo::pick(&*cx.cam, cx.ed.gizmo, &t, m)?;
                        gizmo::begin(&*cx.cam, cx.ed.gizmo, t, h, m)
                    });
                    if let Some(g) = grabbed {
                        cx.ed.doc.commit();
                        cx.ed.grabbed = cx.ed.selected();
                        cx.ed.drag = Drag::Gizmo(g);
                        return;
                    }
                    cx.ed.drag = Drag::Select { from: m };
                }
                if let Drag::Select { from } = cx.ed.drag {
                    select_or_frame(ui, cx, from, m, down, double, mods.shift);
                }
            }
        },
        Tool::Generate => {}
    }
}

/// Setzt per Klick Punkte eines Wegs oder Flusses. Liefert alle Punkte samt dem
/// unter der Maus, oder nichts, wenn der Klick den Zug abgeschlossen hat.
fn click_path(cx: &mut Cx, m: Pos2, ground: Option<Vec3>, pressed: bool) -> Option<Vec<Vec2>> {
    let near_last = cx.ed.road_points.last().is_some_and(|l| {
        let at = Vec3::new(l.x, cx.ed.doc.terrain().sample(l.x, l.y), l.y);
        cx.cam.project(at).is_some_and(|s| (s - m).length() < 9.0)
    });
    // Ein zweiter Klick auf den letzten Punkt schließt ab, also auch ein Doppelklick.
    if pressed && near_last {
        cx.ed.finish_path();
        return None;
    }
    if let (true, Some(p)) = (pressed, ground) {
        cx.ed.road_points.push(flat(p));
    }
    let mut points = cx.ed.road_points.clone();
    points.extend(ground.filter(|_| !near_last && !pressed).map(flat));
    Some(points)
}

/// Flüsse, Seen, Teiche, Meere und gefüllte Senken.
#[expect(clippy::too_many_arguments, reason = "Eingabezustand eines Frames")]
fn water_tool(
    ui: &Ui,
    cx: &mut Cx,
    preview: &mut Preview,
    kind: SurfaceKind,
    m: Pos2,
    ground: Option<Vec3>,
    pressed: bool,
    down: bool,
    keep_tool: bool,
) {
    let body = cx.ed.preset(kind).body;
    let [r, g, b] = cx.ed.preset(kind).color;
    let color = Color32::from_rgb(r, g, b);
    if body == Body::River {
        let Some(points) = click_path(cx, m, ground, pressed) else {
            return;
        };
        let t = cx.ed.doc.terrain();
        for p in &cx.ed.road_points {
            preview.lines.push((drape(t, circle(*p, 0.8)), Color32::WHITE));
        }
        let line = cx.ed.river.line(cx.ed.doc.world(), &points);
        if line.is_empty() {
            if let Some(p) = ground {
                preview.lines.push((drape(t, circle(flat(p), cx.ed.river.width * 0.5)), color));
            }
            return;
        }
        draw_river(t, preview, &line, color);
        let (length, drop) = water::measure(&line);
        let note = cx.lang.t("Gefälle|drop");
        cursor_note(ui, m, &format!("{length:.0} m   {note} {drop:.1} m"));
        return;
    }
    let from = match cx.ed.drag {
        Drag::Surface { from } => Some(from),
        _ => None,
    };
    let Some(p) = ground.or(from) else {
        return;
    };
    if pressed && ground.is_some() {
        cx.ed.drag = Drag::Surface { from: p };
    }
    let released = matches!(cx.ed.drag, Drag::Surface { .. }) && !down;
    let from = from.unwrap_or(p);
    let pull = flat(p) - flat(from);
    let pulled = cx.cam.project(from).is_some_and(|s| (s - m).length() > 12.0) && pull.length() > 0.5;
    let new = match body {
        Body::Lake | Body::Pond => {
            let pond = body == Body::Pond;
            let l = if pond { &mut cx.ed.pond } else { &mut cx.ed.lake };
            if pulled {
                l.radius = pull.length().clamp(2.0, 600.0);
            }
            let l = *l;
            let t = cx.ed.doc.terrain();
            let mut line = drape(t, l.outline(t, flat(from), 0.0));
            line.extend(line.first().copied());
            preview.lines.push((line, color));
            cursor_note(ui, m, &format!("Ø {:.0} m", l.radius * 2.0));
            if !released {
                return;
            }
            let seed = cx.ed.next_seed(l.seed);
            if pond {
                cx.ed.pond.seed = seed
            } else {
                cx.ed.lake.seed = seed
            }
            cx.ed.place_lake(kind, l, flat(from))
        }
        Body::Sea => {
            let out = if pulled { pull.normalize() } else { Coast::nearest_edge(flat(from)) };
            let sea = cx.ed.sea;
            let t = cx.ed.doc.terrain();
            let level = t.sample(from.x, from.z) - sea.below;
            preview.lines.push((drape(t, sea.line(t, &Coast { at: flat(from), out, level })), color));
            arrow(preview, from + Vec3::Y * 0.3, out, (cx.cam.distance * 0.12).max(5.0), Color32::WHITE);
            if !released {
                return;
            }
            cx.ed.place_sea(kind, sea, flat(from), out)
        }
        _ => {
            preview.lines.push((drape(cx.ed.doc.terrain(), circle(flat(from), 1.5)), color));
            if !released {
                return;
            }
            let id = cx.ed.fill_basin(kind, flat(from));
            if id.is_none() {
                let text =
                    "Hier ist keine Senke, die Wasser halten könnte|There is no basin here that could hold water";
                cx.ed.toast(cx.lang.t(text), true);
            }
            id
        }
    };
    cx.ed.drag = Drag::None;
    if let Some(id) = new {
        after_placing(cx, [id].into(), keep_tool);
    }
}

/// Pfeil am Boden, der eine Richtung zeigt.
fn arrow(preview: &mut Preview, from: Vec3, dir: Vec2, length: f32, color: Color32) {
    let at = |v: Vec2| from + Vec3::new(v.x, 0.0, v.y);
    let tip = dir * length;
    let wing = |side: f32| at(tip - dir * length * 0.3 + dir.perp() * length * 0.18 * side);
    preview.lines.push((vec![from, at(tip)], color));
    preview.lines.push((vec![wing(1.0), at(tip), wing(-1.0)], color));
}

/// Beide Ufer und Pfeile in Fließrichtung, auf dem Boden vor dem Graben.
fn draw_river(t: &Terrain, preview: &mut Preview, line: &[RiverPoint], color: Color32) {
    for side in [-1.0, 1.0] {
        let edge = line.windows(2).map(|s| {
            let dir = (flat(s[1].pos) - flat(s[0].pos)).normalize_or_zero();
            flat(s[0].pos) + dir.perp() * side * s[0].half
        });
        preview.lines.push((drape(t, edge), color));
    }
    let gap = (line.len() / 6).max(4);
    for s in line.windows(2).skip(gap / 2).step_by(gap) {
        let dir = (flat(s[1].pos) - flat(s[0].pos)).normalize_or_zero();
        let p = flat(s[0].pos);
        let size = s[0].half * 1.6;
        let from = Vec3::new(p.x, t.sample(p.x, p.y) + 0.2, p.y);
        arrow(preview, from, dir, size, Color32::WHITE);
    }
}

/// Klick wählt aus, Ziehen spannt einen Rahmen auf. Ein Doppelklick wählt ein
/// einzelnes Mitglied einer Gruppe, Umschalt ergänzt die Auswahl.
fn select_or_frame(ui: &Ui, cx: &mut Cx, from: Pos2, to: Pos2, down: bool, double: bool, add: bool) {
    let frame = egui::Rect::from_two_pos(from, to);
    let dragged = frame.size().length() > 5.0;
    if down {
        if dragged {
            let p = ui.painter();
            p.rect_filled(frame, 0, theme::ACCENT.gamma_multiply(0.12));
            p.rect_stroke(frame, 0, egui::Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
        }
        return;
    }
    cx.ed.drag = Drag::None;
    if dragged {
        let ids = cx.ed.doc.world().with_groups(framed(cx, frame));
        if !add {
            cx.ed.selection.clear();
        }
        cx.ed.selection.extend(ids);
        return;
    }
    let (o, d) = cx.cam.ray(from);
    let hit = pick(cx, from, o, d);
    if double && !add {
        cx.ed.selection = hit.into_iter().collect();
    } else {
        cx.ed.select(hit, add);
    }
}

fn draw_road(cx: &Cx, preview: &mut Preview, line: &[Vec3]) {
    let t = cx.ed.doc.terrain();
    for p in &cx.ed.road_points {
        preview.lines.push((drape(t, circle(*p, 0.8)), Color32::WHITE));
    }
    for (off, color) in [(0.0, theme::ACCENT.gamma_multiply(0.5)), (0.5, theme::ACCENT), (-0.5, theme::ACCENT)] {
        let edge = line.windows(2).map(|s| {
            let side = (flat(s[1]) - flat(s[0])).normalize_or_zero().perp() * off * cx.ed.road.width;
            s[0] + Vec3::new(side.x, 0.1, side.y)
        });
        preview.lines.push((edge.collect(), color));
    }
}

/// Messstrecke mit waagerechtem und senkrechtem Anteil.
fn draw_measure(ui: &Ui, cx: &Cx) {
    let Some((a, b)) = cx.ed.measured.filter(|_| cx.ed.tool == Tool::Measure) else {
        return;
    };
    let corner = if a.y < b.y { b.with_y(a.y) } else { a.with_y(b.y) };
    // Direkt auf die Oberfläche gezeichnet, damit nichts die Strecke verdeckt.
    let line = |from: Vec3, to: Vec3, width: f32, color: Color32| {
        if let (Some(p), Some(q)) = (cx.cam.project(from), cx.cam.project(to)) {
            ui.painter().line_segment([p, q], egui::Stroke::new(width, color));
        }
    };
    line(a, corner, 1.0, Color32::WHITE);
    line(corner, b, 1.0, Color32::WHITE);
    line(a, b, 2.5, theme::ACCENT);
    for p in [a, b].into_iter().filter_map(|p| cx.cam.project(p)) {
        ui.painter().circle_filled(p, 4.0, theme::ACCENT);
    }
    if let Some(m) = cx.cam.project(b) {
        let m = Measurement::new(a, b).note(cx.lang, m);
        cursor_note(ui, m.0, &m.1);
    }
}

/// Auswertung einer Messstrecke von `a` nach `b`.
pub struct Measurement {
    pub distance: f32,
    pub run: f32,
    pub rise: f32,
    pub slope: f32,
}

impl Measurement {
    pub fn new(a: Vec3, b: Vec3) -> Self {
        let (run, rise) = (flat(a).distance(flat(b)), b.y - a.y);
        Self { distance: a.distance(b), run, rise, slope: rise.abs().atan2(run.max(1e-3)).to_degrees() }
    }

    /// Schafft die Testfigur den Sprung von `a` nach `b`?
    pub fn can_jump(&self, running: bool) -> bool {
        physics::jump_range(self.rise, running).is_some_and(|r| r >= self.run)
    }

    fn note(&self, lang: i18n::Lang, at: Pos2) -> (Pos2, String) {
        let height = lang.t("Höhe|Height");
        (at, format!("{:.2} m   {height} {:+.2} m   {:.0}°", self.distance, self.rise, self.slope))
    }
}

fn end_stroke(cx: &mut Cx) {
    if matches!(cx.ed.drag, Drag::Stroke { .. }) {
        cx.ed.drag = Drag::None;
        cx.ed.doc.commit();
    }
}

/// Nach dem Setzen direkt anpassen; mit Umschalt weitere setzen.
fn after_placing(cx: &mut Cx, new: BTreeSet<ElementId>, keep_tool: bool) {
    if !keep_tool {
        cx.ed.tool = Tool::Select;
        cx.ed.selection = new;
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

/// Mehr Umrisse gleichzeitig kosten nur Zeit und zeigen nichts mehr.
const MAX_OUTLINES: usize = 200;

fn outline(e: &Element) -> Vec<Vec<Vec3>> {
    let hull = e.hull();
    if let Ok(corners) = <&[Vec3; 8]>::try_from(hull.as_slice()) {
        return box_lines(corners).collect();
    }
    let mut line = hull;
    line.iter_mut().for_each(|p| p.y += 0.05);
    line.extend(line.first().copied());
    vec![line]
}

fn draw_selection(ui: &Ui, cx: &Cx, preview: &mut Preview, mouse: Option<Pos2>) {
    draw_badges(ui, cx);
    draw_measure(ui, cx);
    if cx.ed.tool != Tool::Select {
        return;
    }
    for (_, e) in cx.ed.selected().iter().take(MAX_OUTLINES) {
        preview.lines.extend(outline(e).into_iter().map(|l| (l, theme::ACCENT)));
    }
    if matches!(cx.ed.drag, Drag::Select { .. }) {
        return;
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
