//! Blockora: 3D-Welten als Graybox bauen, für Godot, Unity und Unreal.

mod agent;
mod camera;
mod editor;
mod gizmo;
mod i18n;
mod jobs;
mod physics;
mod playtest;
mod settings;
mod ui;
mod view;

use bevy::camera::{CameraOutputMode, visibility::RenderLayers};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::window::{ExitCondition, PrimaryWindow, WindowCloseRequested};
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use editor::{Action, Dialog, Editor};
use jobs::Jobs;
use settings::Settings;
use std::path::PathBuf;
use std::time::Duration;

fn main() -> AppExit {
    if std::env::args().any(|a| a == "--version") {
        println!("Blockora {}", env!("CARGO_PKG_VERSION"));
        return AppExit::Success;
    }
    if std::env::args().any(|a| a == "--mcp") {
        return match agent::bridge::run() {
            Ok(()) => AppExit::Success,
            Err(_) => AppExit::error(),
        };
    }
    let window = Window {
        title: "Blockora".into(),
        name: Some("blockora".into()),
        resolution: (1440u32, 900u32).into(),
        resize_constraints: bevy::window::WindowResizeConstraints { min_width: 1000.0, min_height: 640.0, ..default() },
        ..default()
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(window),
                // Das Schließen fragt bei ungespeicherten Änderungen erst nach.
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            })
            .set(LogPlugin { filter: "warn,wgpu_hal=error,wgpu_core=error,blockora=info".into(), ..default() }),
    )
    .add_plugins((EguiPlugin::default(), FrameTimeDiagnosticsPlugin::default(), view::ViewPlugin))
    .insert_resource(ClearColor(Color::srgb_u8(38, 42, 48)))
    .insert_resource(GlobalAmbientLight { color: Color::srgb(0.82, 0.88, 1.0), brightness: 230.0, ..default() })
    // Im Hintergrund kaum Rechenzeit verbrauchen.
    .insert_resource(WinitSettings {
        focused_mode: UpdateMode::Continuous,
        unfocused_mode: UpdateMode::reactive(Duration::from_millis(100)),
    })
    .insert_resource(Settings::load())
    .insert_resource(Editor::new())
    .init_resource::<Jobs>()
    .init_resource::<agent::Agent>()
    .init_resource::<camera::OrbitCam>()
    .init_resource::<playtest::Play>()
    .init_resource::<ui::viewport::Looking>()
    .init_resource::<ui::viewport::Preview>()
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            close_request,
            run_jobs,
            agent::run,
            playtest::update,
            playtest::grab_cursor,
            place_camera,
            ui::viewport::draw_preview,
        )
            .chain()
            .before(view::sync_document),
    )
    .add_systems(EguiPrimaryContextPass, ui::draw)
    .add_systems(Last, (store_settings, window_title, quit));
    app.run()
}

fn setup(mut commands: Commands, mut egui: ResMut<EguiGlobalSettings>, mut ed: ResMut<Editor>, mut jobs: ResMut<Jobs>) {
    egui.auto_create_primary_context = false;
    commands.spawn((
        view::MainCamera,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: camera::FOV_Y.to_radians(),
            near: 0.1,
            far: 8000.0,
            ..default()
        }),
        Tonemapping::None,
        DebandDither::Disabled,
        DistanceFog {
            color: Color::srgb_u8(38, 42, 48),
            falloff: FogFalloff::Linear { start: 900.0, end: 5200.0 },
            ..default()
        },
    ));
    // Eigene Kamera für die Oberfläche: Die 3D-Kamera zeichnet nur in die Mitte.
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Camera {
            order: 1,
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
    ));
    let orphans = editor::orphaned_autosaves();
    if !orphans.is_empty() {
        ed.dialog = Some(Dialog::Recover(orphans));
    } else if let Some(path) = std::env::args_os().nth(1) {
        ed.load(PathBuf::from(path), false, &mut jobs);
    }
}

fn close_request(
    mut events: MessageReader<WindowCloseRequested>,
    mut ed: ResMut<Editor>,
    mut jobs: ResMut<Jobs>,
    mut play: ResMut<playtest::Play>,
    set: Res<Settings>,
) {
    if events.read().next().is_some() {
        play.session = None;
        ed.request(Action::Quit, &mut jobs, &set);
    }
}

fn run_jobs(
    mut ed: ResMut<Editor>,
    mut jobs: ResMut<Jobs>,
    mut set: ResMut<Settings>,
    mut play: ResMut<playtest::Play>,
    mut cam: ResMut<camera::OrbitCam>,
) {
    while let Some(done) = jobs.poll() {
        ed.finish(done, &mut jobs, &mut set);
    }
    if std::mem::take(&mut ed.overview) {
        let t = ed.doc.terrain();
        cam.overview(t.cells() as f32, t.height_range());
    }
    if let Some(p) = ed.start_play.take() {
        play.session = Some(playtest::begin(p, ed.play_yaw));
    }
    ed.update_live(&mut jobs);
    if ed.autosave_due(&set) {
        ed.autosave_now(&mut jobs, None);
    }
}

fn place_camera(
    cam: Res<camera::OrbitCam>,
    play: Res<playtest::Play>,
    mut camera: Single<(&mut Transform, &mut Projection), With<view::MainCamera>>,
) {
    let (transform, projection) = &mut *camera;
    let (at, rotation, fov) = match &play.session {
        Some(s) => {
            let q = Quat::from_rotation_y(s.yaw) * Quat::from_rotation_x(s.pitch);
            (s.eye(), q, 70f32)
        }
        None => (cam.eye(), cam.rotation(), camera::FOV_Y),
    };
    **transform = Transform::from_translation(at).with_rotation(rotation);
    if let Projection::Perspective(p) = &mut **projection {
        p.fov = fov.to_radians();
    }
}

/// Schreibt Einstellungen erst, wenn sich länger nichts geändert hat.
fn store_settings(set: Res<Settings>, time: Res<Time<Real>>, mut state: Local<(Option<Settings>, f32)>) {
    let (stored, quiet) = &mut *state;
    match stored {
        None => *stored = Some(set.clone()),
        Some(old) if *old != *set => {
            *quiet += time.delta_secs();
            if *quiet > 0.6 {
                set.store();
                *old = set.clone();
                *quiet = 0.0;
            }
        }
        Some(_) => *quiet = 0.0,
    }
}

fn window_title(ed: Res<Editor>, set: Res<Settings>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    let mark = if ed.doc.is_modified() { "*" } else { "" };
    let title = format!("{}{mark} – Blockora", ed.display_name(&set));
    if window.title != title {
        window.title = title;
    }
}

/// Laufende Speichervorgänge dürfen vor dem Ende noch fertig werden.
fn quit(ed: Res<Editor>, jobs: Res<Jobs>, set: Res<Settings>, mut exit: MessageWriter<AppExit>) {
    if ed.quit && jobs.is_idle() {
        set.store();
        exit.write(AppExit::Success);
    }
}
