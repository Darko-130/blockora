//! Hält die sichtbare 3D-Szene mit dem Dokument synchron.

use crate::camera::OrbitCam;
use crate::editor::Editor;
use crate::settings::Settings;
use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use blockora_core::terrain::LOD_STEPS;
use blockora_core::{GrayObject, Marker, MarkerKind, Surface, SurfaceKind, SurfaceShape, Terrain, TriMesh};
use std::collections::HashMap;

/// Rasterweiten der Detailstufen und die Entfernung, ab der sie gelten.
const LODS: [(usize, f32); 4] =
    [(LOD_STEPS[0], 0.0), (LOD_STEPS[1], 220.0), (LOD_STEPS[2], 480.0), (LOD_STEPS[3], 1000.0)];
/// Begrenzt gleichzeitige Mesh-Aufgaben, damit auch schwache CPUs flüssig bleiben.
const MAX_TASKS: usize = 48;

pub type GridMaterial = ExtendedMaterial<StandardMaterial, GridExtension>;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
pub struct GridExtension {
    #[uniform(100)]
    params: Vec4,
}

impl MaterialExtension for GridExtension {
    fn fragment_shader() -> ShaderRef {
        "embedded://blockora/grid.wesl".into()
    }
}

pub type LiquidMaterial = ExtendedMaterial<StandardMaterial, LiquidExtension>;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
pub struct LiquidExtension {
    #[uniform(100)]
    params: Vec4,
}

impl MaterialExtension for LiquidExtension {
    fn fragment_shader() -> ShaderRef {
        "embedded://blockora/liquid.wesl".into()
    }
}

/// Aussehen einer Fläche; Flüsse zeigen ihre Strömung.
fn liquid_material(s: &Surface) -> LiquidMaterial {
    let [r, g, b] = s.color;
    let water = s.kind == SurfaceKind::Water;
    let color = Color::srgba_u8(r, g, b, if water { 190 } else { 255 });
    let speed = match (s.shape, s.kind) {
        (SurfaceShape::River, SurfaceKind::Water) => 1.5,
        (SurfaceShape::River, SurfaceKind::Lava) => 0.5,
        (SurfaceShape::River, SurfaceKind::Swamp) => 0.2,
        _ => 0.0,
    };
    ExtendedMaterial {
        base: StandardMaterial {
            base_color: color,
            emissive: if s.kind == SurfaceKind::Lava { color.to_linear() * 1.2 } else { LinearRgba::BLACK },
            alpha_mode: if water { AlphaMode::Blend } else { AlphaMode::Opaque },
            perceptual_roughness: if s.kind == SurfaceKind::Ice { 0.35 } else { 0.9 },
            reflectance: 0.2,
            double_sided: true,
            cull_mode: None,
            ..default()
        },
        extension: LiquidExtension { params: Vec4::new(s.kind as u8 as f32, speed, 0.0, 0.0) },
    }
}

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "grid.wesl");
        embedded_asset!(app, "liquid.wesl");
        app.add_plugins((MaterialPlugin::<GridMaterial>::default(), MaterialPlugin::<LiquidMaterial>::default()))
            .init_resource::<Scene>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (sync_document, build_chunks, choose_lod, apply_settings, hide_markers_while_playing).chain(),
            );
    }
}

/// Die Kamera im Fenster. Bilder für KI-Agenten entstehen mit einer zweiten.
#[derive(Component)]
pub struct MainCamera;

#[derive(Component)]
pub struct Sun;

struct Chunk {
    entity: Entity,
    lods: [Handle<Mesh>; 4],
    shown: usize,
    center: Vec3,
    dirty: bool,
    task: Option<Task<Vec<TriMesh>>>,
}

struct Shape {
    entity: Entity,
    object: GrayObject,
    mesh: TriMesh,
}

struct Sign {
    entity: Entity,
    marker: Marker,
    mesh: TriMesh,
}

#[derive(Resource, Default)]
pub struct Scene {
    chunks: HashMap<(usize, usize), Chunk>,
    objects: HashMap<u32, Shape>,
    surfaces: HashMap<u32, Entity>,
    markers: HashMap<u32, Sign>,
    terrain_material: Handle<GridMaterial>,
    object_material: Handle<GridMaterial>,
}

impl Scene {
    /// Alle Netze zeigen den aktuellen Stand.
    pub fn is_settled(&self) -> bool {
        self.chunks.values().all(|c| !c.dirty && c.task.is_none())
    }

    /// Lokales Mesh eines Objekts, z. B. zum Anklicken.
    pub fn object_mesh(&self, id: u32) -> Option<&TriMesh> {
        self.objects.get(&id).map(|s| &s.mesh)
    }

    pub fn marker_mesh(&self, id: u32) -> Option<&TriMesh> {
        self.markers.get(&id).map(|s| &s.mesh)
    }
}

fn to_bevy(m: TriMesh) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs)
        .with_inserted_indices(Indices::U32(m.indices))
}

fn aabb(m: &TriMesh) -> Aabb {
    let (lo, hi) = m.bounds().unwrap_or_default();
    Aabb::from_min_max(lo, hi)
}

fn grid_material(gray: f32, grid: bool) -> GridMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(gray, gray * 1.01, gray * 1.03),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        },
        extension: GridExtension { params: Vec4::new(grid as u8 as f32, 0.0, 0.0, 0.0) },
    }
}

fn setup(
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    mut materials: ResMut<Assets<GridMaterial>>,
    mut gizmos: ResMut<GizmoConfigStore>,
) {
    scene.terrain_material = materials.add(grid_material(0.60, true));
    scene.object_material = materials.add(grid_material(0.76, true));
    commands.spawn((
        Sun,
        DirectionalLight { illuminance: 3_300.0, shadow_maps_enabled: true, ..default() },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            maximum_distance: 500.0,
            first_cascade_far_bound: 45.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(-0.65, 0.85, 0.45).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Schwaches Gegenlicht, damit Formen auch auf der Schattenseite lesbar bleiben.
    commands.spawn((
        DirectionalLight { illuminance: 900.0, ..default() },
        Transform::from_xyz(0.7, 0.45, -0.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let (config, _) = gizmos.config_mut::<DefaultGizmoConfigGroup>();
    config.depth_bias = -0.003;
    config.line.width = 2.5;
}

pub fn sync_document(
    mut commands: Commands,
    mut ed: ResMut<Editor>,
    mut scene: ResMut<Scene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut liquids: ResMut<Assets<LiquidMaterial>>,
) {
    let scene = &mut *scene;
    if ed.replaced {
        ed.replaced = false;
        for (_, c) in scene.chunks.drain() {
            commands.entity(c.entity).despawn();
        }
        for (_, s) in scene.objects.drain() {
            commands.entity(s.entity).despawn();
        }
        for (_, s) in scene.markers.drain() {
            commands.entity(s.entity).despawn();
        }
        for (_, e) in scene.surfaces.drain() {
            commands.entity(e).despawn();
        }
    }
    let changes = ed.doc.take_changes();
    if changes.is_empty() {
        return;
    }
    let world = ed.doc.world();
    for key in changes.chunks {
        let chunk = scene.chunks.entry(key).or_insert_with(|| {
            // Die Netze folgen, sobald der Hintergrund-Thread fertig ist.
            let lods = std::array::from_fn(|_| meshes.reserve_handle());
            let entity = commands
                .spawn((
                    MeshMaterial3d(scene.terrain_material.clone()),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    NoAutoAabb,
                ))
                .id();
            let s = blockora_core::CHUNK_CELLS as f32;
            let at = |v: usize| (v as f32 + 0.5) * s - world.terrain.half();
            Chunk {
                entity,
                lods,
                shown: usize::MAX,
                center: Vec3::new(at(key.0), 0.0, at(key.1)),
                dirty: true,
                task: None,
            }
        });
        chunk.dirty = true;
    }
    for id in changes.objects {
        let Some(o) = world.objects.get(&id) else {
            if let Some(s) = scene.objects.remove(&id) {
                commands.entity(s.entity).despawn();
            }
            continue;
        };
        let transform = Transform::from_translation(o.position).with_rotation(o.rotation);
        match scene.objects.get_mut(&id) {
            Some(s) if s.object.kind == o.kind && s.object.size == o.size => {
                commands.entity(s.entity).insert(transform);
                s.object = *o;
            }
            old => {
                let mesh = o.mesh();
                let entity = match old {
                    Some(s) => s.entity,
                    None => commands.spawn(MeshMaterial3d(scene.object_material.clone())).id(),
                };
                commands.entity(entity).insert((
                    Mesh3d(meshes.add(to_bevy(mesh.clone()))),
                    aabb(&mesh),
                    NoAutoAabb,
                    transform,
                ));
                scene.objects.insert(id, Shape { entity, object: *o, mesh });
            }
        }
    }
    for id in changes.markers {
        let Some(m) = world.markers.get(&id) else {
            if let Some(s) = scene.markers.remove(&id) {
                commands.entity(s.entity).despawn();
            }
            continue;
        };
        let transform = Transform::from_translation(m.position).with_rotation(m.rotation());
        if let Some(s) = scene.markers.get_mut(&id).filter(|s| s.marker.kind == m.kind && s.marker.size == m.size) {
            commands.entity(s.entity).insert(transform);
            s.marker = m.clone();
            continue;
        }
        if let Some(s) = scene.markers.remove(&id) {
            commands.entity(s.entity).despawn();
        }
        let mesh = m.mesh();
        let [r, g, b] = m.kind.color();
        let zone = m.kind.is_zone();
        let color = Color::srgba_u8(r, g, b, if zone { 70 } else { 255 });
        let mut e = commands.spawn((
            Mesh3d(meshes.add(to_bevy(mesh.clone()))),
            aabb(&mesh),
            NoAutoAabb,
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                emissive: color.to_linear() * 0.25,
                alpha_mode: if zone { AlphaMode::Blend } else { AlphaMode::Opaque },
                perceptual_roughness: 0.9,
                reflectance: 0.1,
                // Der Zonenboden liegt genau auf dem Terrain und würde sonst flimmern.
                depth_bias: if zone { 8.0 } else { 0.0 },
                double_sided: zone,
                cull_mode: if zone { None } else { Some(bevy::render::render_resource::Face::Back) },
                ..default()
            })),
            transform,
        ));
        if zone {
            e.insert(bevy::light::NotShadowCaster);
        }
        let entity = e.id();
        scene.markers.insert(id, Sign { entity, marker: m.clone(), mesh });
    }
    for id in changes.surfaces {
        if let Some(e) = scene.surfaces.remove(&id) {
            commands.entity(e).despawn();
        }
        let Some(s) = world.surfaces.get(&id) else {
            continue;
        };
        let mesh = s.mesh();
        let e = commands
            .spawn((
                Mesh3d(meshes.add(to_bevy(mesh.clone()))),
                aabb(&mesh),
                NoAutoAabb,
                MeshMaterial3d(liquids.add(liquid_material(s))),
                Transform::from_translation(s.position).with_rotation(Quat::from_rotation_y(s.yaw.to_radians())),
                bevy::light::NotShadowCaster,
            ))
            .id();
        scene.surfaces.insert(id, e);
    }
}

fn mesh_chunk(t: &Terrain, key: (usize, usize)) -> Task<Vec<TriMesh>> {
    // Nur der kleine Ausschnitt wird kopiert, gerechnet wird im Hintergrund.
    let region = t.chunk_region(key.0, key.1);
    AsyncComputeTaskPool::get().spawn(async move { LODS.iter().map(|(step, _)| region.mesh(*step, true)).collect() })
}

fn build_chunks(
    mut commands: Commands,
    ed: Res<Editor>,
    cam: Res<OrbitCam>,
    mut scene: ResMut<Scene>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut running = 0;
    let mut waiting: Vec<((usize, usize), f32)> = Vec::new();
    for (key, c) in &mut scene.chunks {
        if let Some(task) = &mut c.task {
            match block_on(poll_once(task)) {
                Some(done) => {
                    c.task = None;
                    let bounds = done.first().map(aabb).unwrap_or_default();
                    let empty = done.first().is_none_or(TriMesh::is_empty);
                    c.center.y = bounds.center.y;
                    for (h, m) in c.lods.iter().zip(done) {
                        // Schlägt nur bei veralteten Handles fehl, und diese hier leben.
                        let _ = meshes.insert(h.id(), to_bevy(m));
                    }
                    let show = if empty { Visibility::Hidden } else { Visibility::Inherited };
                    commands.entity(c.entity).insert((bounds, show));
                }
                None => running += 1,
            }
        }
        if c.dirty && c.task.is_none() {
            waiting.push((*key, c.center.distance_squared(cam.focus)));
        }
    }
    // Was im Blick liegt, zuerst.
    waiting.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (key, _) in waiting.into_iter().take(MAX_TASKS.saturating_sub(running)) {
        if let Some(c) = scene.chunks.get_mut(&key) {
            c.dirty = false;
            c.task = Some(mesh_chunk(ed.doc.terrain(), key));
        }
    }
}

fn choose_lod(mut commands: Commands, mut scene: ResMut<Scene>, camera: Single<&Transform, With<MainCamera>>) {
    let eye = camera.translation;
    for c in scene.chunks.values_mut() {
        let d = c.center.distance(eye);
        let mut lod = LODS.iter().rposition(|(_, from)| d >= *from).unwrap_or(0);
        // Hysterese gegen Hin- und Herspringen an der Grenze.
        if c.shown < LODS.len() && lod != c.shown && (d - LODS[lod.max(c.shown)].1).abs() < 15.0 {
            lod = c.shown;
        }
        if lod != c.shown {
            c.shown = lod;
            commands.entity(c.entity).insert(Mesh3d(c.lods[lod].clone()));
        }
    }
}

fn apply_settings(
    set: Res<Settings>,
    scene: Res<Scene>,
    mut sun: Single<&mut DirectionalLight, With<Sun>>,
    mut materials: ResMut<Assets<GridMaterial>>,
    mut last: Local<Option<(bool, bool)>>,
) {
    let now = (set.shadows, set.ground_grid);
    if *last == Some(now) {
        return;
    }
    *last = Some(now);
    sun.shadow_maps_enabled = set.shadows;
    for (h, gray) in [(&scene.terrain_material, 0.60), (&scene.object_material, 0.76)] {
        let _ = materials.insert(h.id(), grid_material(gray, set.ground_grid));
    }
}

/// Startpunkt und Auslöser sind im Spiel unsichtbar und würden im Test nur die Sicht verstellen.
fn hide_markers_while_playing(
    mut commands: Commands,
    scene: Res<Scene>,
    play: Res<crate::playtest::Play>,
    mut last: Local<bool>,
) {
    let playing = play.session.is_some();
    if *last == playing {
        return;
    }
    *last = playing;
    for s in scene.markers.values().filter(|s| matches!(s.marker.kind, MarkerKind::Start | MarkerKind::Trigger)) {
        commands.entity(s.entity).insert(if playing { Visibility::Hidden } else { Visibility::Inherited });
    }
}
