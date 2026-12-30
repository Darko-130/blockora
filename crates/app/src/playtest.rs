//! Testmodus: mit einer 1,80 m großen Figur in Ego-Sicht durch die Welt.

use crate::camera::OrbitCam;
use crate::editor::Editor;
use crate::jobs::{Done, Jobs};
use crate::physics::{DT, EYE, Input, Physics, Respawn};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use blockora_core::MarkerKind;
use std::time::{Duration, Instant};

#[derive(Resource, Default)]
pub struct Play {
    pub session: Option<Session>,
}

pub struct Session {
    pub physics: Box<Physics>,
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
    accumulator: f32,
    previous: Vec3,
    pub respawned: Option<(Instant, Respawn)>,
}

impl Session {
    pub fn eye(&self) -> Vec3 {
        let a = (self.accumulator / DT).clamp(0.0, 1.0);
        self.previous.lerp(self.physics.feet, a) + Vec3::Y * EYE
    }

    pub fn just_respawned(&self) -> Option<Respawn> {
        self.respawned.filter(|(t, _)| t.elapsed() < Duration::from_secs(3)).map(|(_, why)| why)
    }
}

/// Startet am ersten Startpunkt. Gibt es keinen oder ist `here` gesetzt,
/// dort, wo die Editor-Kamera hinschaut.
pub fn start(ed: &mut Editor, jobs: &mut Jobs, cam: &OrbitCam, here: bool) {
    ed.doc.commit();
    let marker = ed.doc.world().markers.values().find(|m| m.kind == MarkerKind::Start && !here);
    let (spawn, yaw) = match marker {
        Some(m) => (m.position + Vec3::Y * 0.1, m.yaw.to_radians()),
        None => (viewed_place(ed, cam), cam.yaw),
    };
    ed.play_yaw = yaw;
    let world = ed.doc.world().clone();
    jobs.spawn("Testmodus wird vorbereitet|Preparing test mode", true, move |_| {
        Done::PhysicsReady(Box::new(Physics::build(&world, spawn)))
    });
}

fn viewed_place(ed: &Editor, cam: &OrbitCam) -> Vec3 {
    let t = ed.doc.terrain();
    let look = cam.rotation() * Vec3::NEG_Z;
    let edge = t.half() - 2.0;
    let mut at = t.raycast(cam.eye(), look, true).map_or(cam.focus, |h| h.point);
    at.x = at.x.clamp(-edge, edge);
    at.z = at.z.clamp(-edge, edge);
    at.y = t.sample(at.x, at.z);
    // Nicht in einem Objekt starten, sondern darauf.
    for o in ed.doc.world().objects.values() {
        if let Some(d) = o.raycast(&o.mesh(), Vec3::new(at.x, 2000.0, at.z), Vec3::NEG_Y) {
            at.y = at.y.max(2000.0 - d);
        }
    }
    for s in ed.doc.world().surfaces.values() {
        if let Some(y) = s.level_at(at.x, at.z) {
            at.y = at.y.max(y);
        }
    }
    at + Vec3::Y * 0.3
}

pub fn begin(physics: Box<Physics>, yaw: f32) -> Session {
    Session { previous: physics.feet, physics, yaw, pitch: 0.0, speed: 0.0, accumulator: 0.0, respawned: None }
}

pub fn update(
    mut play: ResMut<Play>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::F5) {
        play.session = None;
    }
    let Some(s) = &mut play.session else {
        return;
    };
    if !window.focused {
        return;
    }
    s.yaw -= motion.delta.x * 0.0022;
    s.pitch = (s.pitch - motion.delta.y * 0.0022).clamp(-1.54, 1.54);
    let held = |a: KeyCode, b: KeyCode| (keys.pressed(a) || keys.pressed(b)) as i8 as f32;
    let forward = held(KeyCode::KeyW, KeyCode::ArrowUp) - held(KeyCode::KeyS, KeyCode::ArrowDown);
    let right = held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft);
    let dir = Quat::from_rotation_y(s.yaw) * Vec3::new(right, 0.0, -forward);
    let input = Input {
        direction: Vec2::new(dir.x, dir.z).clamp_length_max(1.0),
        run: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
        jump: keys.pressed(KeyCode::Space),
    };
    // Nach einem Ruckler höchstens 0,1 s nachholen.
    s.accumulator += time.delta_secs().min(0.1);
    while s.accumulator >= DT {
        s.accumulator -= DT;
        s.previous = s.physics.feet;
        if let Some(why) = s.physics.step(input) {
            s.previous = s.physics.feet;
            s.respawned = Some((Instant::now(), why));
        }
        let d = s.physics.feet - s.previous;
        s.speed = Vec2::new(d.x, d.z).length() / DT;
    }
}

/// Fängt den Mauszeiger im Testmodus und beim freien Umsehen.
pub fn grab_cursor(
    play: Res<Play>,
    looking: Res<crate::ui::viewport::Looking>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let (window, mut cursor) = window.into_inner();
    let grab = (play.session.is_some() || looking.0) && window.focused;
    let mode = if grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
    if cursor.grab_mode != mode {
        cursor.grab_mode = mode;
        cursor.visible = !grab;
    }
}
