//! Testmodus: Kollisionswelt und Figur mit Rapier. Ohne Bevy, daher testbar.

use blockora_core::{Marker, MarkerKind, Surface, SurfaceKind, World};
use glam::{Vec2, Vec3};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::utils::Array2;
use rapier3d::prelude::*;

/// Maße der Figur in Metern.
pub const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.68;
const RADIUS: f32 = 0.3;
const WALK: f32 = 4.5;
const RUN: f32 = 9.0;
const JUMP: f32 = 5.2;
const GRAVITY: f32 = 14.0;
/// Schub je Sekunde auf Eis; so lange dauern Anlaufen und Bremsen.
const ICE_GRIP: f32 = 1.2;
/// Strömung in Flüssen in m/s.
const CURRENT: f32 = 1.5;
/// So lange hält man es in Lava aus, in Sekunden.
const LAVA_TIME: f32 = 0.8;
pub const DT: f32 = 1.0 / 120.0;

/// Steilster begehbarer Hang in Grad.
pub const MAX_SLOPE: f32 = 50.0;

/// Weite eines Sprungs auf ein um `rise` Meter höheres Ziel. `None`, wenn es zu hoch liegt.
pub fn jump_range(rise: f32, run: bool) -> Option<f32> {
    let d = JUMP * JUMP - 2.0 * GRAVITY * rise;
    (d >= 0.0).then(|| (JUMP + d.sqrt()) / GRAVITY * if run { RUN } else { WALK })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Laufrichtung in Weltkoordinaten (x, z), Länge höchstens 1.
    pub direction: Vec2,
    pub run: bool,
    pub jump: bool,
}

/// Warum die Figur wieder am Start steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Respawn {
    Fell,
    Burned,
}

pub struct Physics {
    bodies: RigidBodySet,
    colliders: ColliderSet,
    broad: DefaultBroadPhase,
    narrow: NarrowPhase,
    controller: KinematicCharacterController,
    surfaces: Vec<Surface>,
    lowest: f32,
    spawn: Vec3,
    /// Fußpunkt der Figur.
    pub feet: Vec3,
    velocity_y: f32,
    /// Waagerechte Geschwindigkeit; nur auf Eis träge.
    velocity: Vec2,
    burning: f32,
    pub grounded: bool,
    /// Fläche, in der die Figur gerade steht: Typ und Tag.
    pub inside: Option<(SurfaceKind, String)>,
    markers: Vec<Marker>,
    /// Auslöser oder Ziel, das die Figur gerade berührt: Art und Tag.
    pub zone: Option<(MarkerKind, String)>,
}

impl Physics {
    /// Baut alle Kollisionskörper. Dauert bei großen Welten spürbar, gehört
    /// also in einen Hintergrund-Thread.
    pub fn build(world: &World, spawn: Vec3) -> Self {
        let mut colliders = ColliderSet::new();
        let t = &world.terrain;
        let n = t.verts();
        let size = t.cells() as f32;
        // Rapier teilt Zellen entlang derselben Diagonale wie das sichtbare Mesh.
        let heights = Array2::from_fn(n, n, |z, x| t.height(x, z));
        let mut field = HeightField::new(heights, Vector::new(size, 1.0, size));
        for z in 0..t.cells() {
            for x in 0..t.cells() {
                if t.is_hole(x, z) {
                    field.set_cell_status(z, x, HeightFieldCellStatus::CELL_REMOVED);
                }
            }
        }
        colliders.insert(ColliderBuilder::new(SharedShape::new(field)));
        for o in world.objects.values() {
            let m = o.mesh();
            let points = m.positions.iter().map(|p| o.to_world(Vec3::from_array(*p))).collect();
            let tris = m.indices.as_chunks::<3>().0.to_vec();
            match ColliderBuilder::trimesh(points, tris) {
                Ok(c) => {
                    colliders.insert(c);
                }
                Err(e) => bevy::log::warn!("object without collision: {e}"),
            }
        }
        for s in world.surfaces.values().filter(|s| s.kind.is_solid()) {
            let q = glam::Quat::from_rotation_y(s.yaw.to_radians());
            let m = s.mesh();
            let points = m.positions.iter().map(|p| q * Vec3::from_array(*p) + s.position).collect();
            if let Ok(c) = ColliderBuilder::trimesh(points, m.indices.as_chunks::<3>().0.to_vec()) {
                colliders.insert(c);
            }
        }
        let mut p = Self {
            bodies: RigidBodySet::new(),
            colliders,
            broad: DefaultBroadPhase::new(),
            narrow: NarrowPhase::new(),
            controller: KinematicCharacterController {
                offset: CharacterLength::Absolute(0.02),
                autostep: Some(CharacterAutostep {
                    max_height: CharacterLength::Absolute(0.35),
                    min_width: CharacterLength::Absolute(0.1),
                    include_dynamic_bodies: false,
                }),
                max_slope_climb_angle: MAX_SLOPE.to_radians(),
                min_slope_slide_angle: MAX_SLOPE.to_radians(),
                snap_to_ground: Some(CharacterLength::Absolute(0.3)),
                ..Default::default()
            },
            surfaces: world.surfaces.values().cloned().collect(),
            lowest: t.height_range().0.min(0.0),
            spawn,
            feet: spawn,
            velocity_y: 0.0,
            velocity: Vec2::ZERO,
            burning: 0.0,
            grounded: false,
            inside: None,
            markers: world.markers.values().cloned().collect(),
            zone: None,
        };
        // Ein Schritt ohne bewegte Körper füllt den Suchbaum der Kollisionswelt.
        PhysicsPipeline::new().step(
            Vector::ZERO,
            &IntegrationParameters::default(),
            &mut IslandManager::new(),
            &mut p.broad,
            &mut p.narrow,
            &mut p.bodies,
            &mut p.colliders,
            &mut ImpulseJointSet::new(),
            &mut MultibodyJointSet::new(),
            &mut SoftBodySet::new(),
            &mut CCDSolver::new(),
            &(),
            &(),
        );
        p
    }

    /// Ein fester Zeitschritt von [`DT`]. Nennt den Grund, wenn die Figur neu gesetzt wurde.
    pub fn step(&mut self, input: Input) -> Option<Respawn> {
        let feet = self.feet;
        let liquid = self.surfaces.iter().filter(|s| !s.kind.is_solid()).find_map(|s| {
            let y = s.level_at(feet.x, feet.z)?;
            (feet.y < y - 0.05 && feet.y > y - 60.0).then_some((s, y - feet.y))
        });
        let depth = liquid.map_or(0.0, |(_, d)| d);
        self.inside = liquid.map(|(s, _)| (s.kind, s.tag.clone()));
        let kind = liquid.map(|(s, _)| s.kind);
        let current = match liquid {
            Some((s, d)) if s.kind == SurfaceKind::Water => {
                s.flow_at(feet.x, feet.z) * CURRENT * ((d - 0.3) / 0.7).clamp(0.0, 1.0)
            }
            _ => Vec2::ZERO,
        };
        let on_ice = self.grounded
            && self.surfaces.iter().any(|s| {
                s.kind == SurfaceKind::Ice && s.level_at(feet.x, feet.z).is_some_and(|y| (feet.y - y).abs() < 0.3)
            });
        self.burning = if kind == Some(SurfaceKind::Lava) { self.burning + DT } else { 0.0 };

        let body = self.feet + Vec3::Y * HEIGHT * 0.5;
        self.zone = self.markers.iter().find(|m| m.contains(body)).map(|m| (m.kind, m.tag.clone()));

        let mut speed = if input.run { RUN } else { WALK };
        let sticky = matches!(kind, Some(SurfaceKind::Swamp | SurfaceKind::Lava));
        if sticky {
            speed *= 0.3;
        } else if depth > 0.4 {
            speed *= 0.5;
        }
        if depth > HEIGHT * 0.7 {
            // Tiefes Wasser: sanft sinken, mit Leertaste auftauchen. Zähes hält fest.
            let target = match (input.jump, sticky) {
                (true, false) => 3.0,
                (true, true) => 0.9,
                (false, false) => -1.2,
                (false, true) => -0.4,
            };
            self.velocity_y += (target - self.velocity_y) * (DT * 5.0);
        } else {
            if self.grounded {
                self.velocity_y = match (input.jump, sticky) {
                    (true, false) => JUMP,
                    (true, true) => JUMP * 0.5,
                    _ => -1.0,
                };
            }
            self.velocity_y = (self.velocity_y - GRAVITY * DT).max(-55.0);
        }
        let wanted = input.direction.clamp_length_max(1.0) * speed;
        if on_ice {
            self.velocity += (wanted - self.velocity) * (1.0 - (-ICE_GRIP * DT).exp());
        } else {
            self.velocity = wanted;
        }
        let dir = self.velocity + current;
        let wish = Vector::new(dir.x, self.velocity_y, dir.y) * DT;
        let shape = Capsule::new_y(HEIGHT * 0.5 - RADIUS, RADIUS);
        let center = self.feet + Vec3::Y * HEIGHT * 0.5;
        // Beim Absprung würde das Haften am Boden die Figur sofort zurückziehen.
        let mut ctrl = self.controller;
        if self.velocity_y > 0.0 {
            ctrl.snap_to_ground = None;
        }
        let moved = ctrl.move_shape(
            DT,
            &self.broad.as_query_pipeline(
                self.narrow.query_dispatcher(),
                &self.bodies,
                &self.colliders,
                QueryFilter::default(),
            ),
            &shape,
            &Pose::from_translation(center),
            wish,
            |_| {},
        );
        self.feet += moved.translation;
        if on_ice {
            // Ein Aufprall bremst auch die Rutschpartie.
            let done = Vec2::new(moved.translation.x, moved.translation.z) / DT;
            self.velocity = self.velocity.clamp_length_max(done.length() + 0.05);
        }
        self.grounded = moved.grounded && self.velocity_y <= 0.0;
        if self.velocity_y > 0.0 && moved.translation.y < wish.y * 0.2 {
            self.velocity_y = 0.0; // Kopf angestoßen
        }
        let reason = if !self.feet.is_finite() || self.feet.y < self.lowest - 60.0 {
            Respawn::Fell
        } else if self.burning >= LAVA_TIME {
            Respawn::Burned
        } else {
            return None;
        };
        self.feet = self.spawn;
        (self.velocity_y, self.velocity, self.burning) = (0.0, Vec2::ZERO, 0.0);
        Some(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blockora_core::{GrayObject, ObjectKind};

    fn run(p: &mut Physics, input: Input, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            p.step(input);
        }
    }

    fn go(x: f32, z: f32) -> Input {
        Input { direction: Vec2::new(x, z), ..Default::default() }
    }

    #[test]
    fn stands_exactly_on_terrain() {
        let mut w = World::new(256, 3.0);
        w.terrain.set_height(100, 90, 9.0);
        let mut p = Physics::build(&w, Vec3::new(20.3, 6.0, 7.7));
        run(&mut p, Input::default(), 2.0);
        assert!(p.grounded && (p.feet.y - 3.0).abs() < 0.05, "{}", p.feet);
        // Achsen: Der Hügel liegt bei x = -28, z = -38 und nirgends sonst.
        let mut p = Physics::build(&w, Vec3::new(-28.0, 12.0, -38.0));
        p.step(Input::default());
        let mut top = p.feet.y;
        for _ in 0..200 {
            p.step(Input::default());
            if p.grounded {
                top = p.feet.y;
                break;
            }
        }
        assert!(top > 7.5, "{top}");
    }

    #[test]
    fn falls_through_hole_and_respawns() {
        let mut w = World::new(256, 0.0);
        for z in 126..131 {
            for x in 126..131 {
                w.terrain.set_hole(x, z, true);
            }
        }
        let mut p = Physics::build(&w, Vec3::new(0.5, 1.0, 0.5));
        run(&mut p, Input::default(), 1.5);
        assert!(p.feet.y < -5.0);
        let mut again = false;
        for _ in 0..2000 {
            again |= p.step(Input::default()) == Some(Respawn::Fell);
        }
        assert!(again);
    }

    #[test]
    fn walks_stairs_ramp_and_bridge_but_not_walls() {
        for (kind, top) in [(ObjectKind::Stairs, 3.0), (ObjectKind::Ramp, 2.0)] {
            let mut w = World::new(256, 0.0);
            let mut o = GrayObject::new(kind, Vec3::ZERO);
            o.size.y = top;
            w.objects.insert(1, o);
            let mut p = Physics::build(&w, Vec3::new(0.0, 0.1, 5.0));
            let mut max = 0.0f32;
            for _ in 0..360 {
                p.step(go(0.0, -1.0));
                max = max.max(p.feet.y);
            }
            assert!((max - top).abs() < 0.15, "{kind:?}: {max}");
        }
        let mut w = World::new(256, 0.0);
        w.objects.insert(1, GrayObject::new(ObjectKind::Wall, Vec3::ZERO));
        let mut p = Physics::build(&w, Vec3::new(0.0, 0.1, 4.0));
        run(&mut p, go(0.0, -1.0), 3.0);
        assert!(p.feet.z > 0.5 && p.feet.y < 0.1, "{}", p.feet);
        // Unter dem Bogen hindurch.
        w.objects.insert(1, GrayObject::new(ObjectKind::Arch, Vec3::ZERO));
        let mut p = Physics::build(&w, Vec3::new(0.0, 0.1, 4.0));
        run(&mut p, go(0.0, -1.0), 3.0);
        assert!(p.feet.z < -5.0, "{}", p.feet);
    }

    #[test]
    fn jump_height_and_tags() {
        let mut w = World::new(256, 0.0);
        let lava = Surface::new(SurfaceKind::Lava, Vec3::new(0.0, 0.5, 0.0), Vec2::splat(10.0));
        w.surfaces.insert(1, lava);
        let mut p = Physics::build(&w, Vec3::new(20.0, 0.1, 0.0));
        run(&mut p, Input::default(), 0.5);
        assert!(p.grounded && p.inside.is_none());
        let mut max = 0.0f32;
        for i in 0..200 {
            p.step(Input { jump: i == 0, ..Default::default() });
            max = max.max(p.feet.y);
        }
        assert!((0.8..1.2).contains(&max), "{max}");
        while p.inside.is_none() && p.feet.x > 0.0 {
            p.step(go(-1.0, 0.0));
        }
        assert_eq!(p.inside, Some((SurfaceKind::Lava, "lava".to_owned())));
        // Lava verbrennt nach kurzer Zeit, die Figur steht wieder am Start.
        let burned = (0..(1.0 / DT) as usize).find_map(|_| p.step(Input::default()));
        assert!(burned == Some(Respawn::Burned) && p.feet.x == 20.0);
    }

    #[test]
    fn measured_jump_range_matches_the_real_jump() {
        for (rise, run_fast) in [(0.0, false), (0.0, true), (-3.0, true)] {
            let mut w = World::new(256, 0.0);
            // Absprung auf einem 10 m hohen Block, Landung auf einem zweiten.
            for (x, top) in [(-20.0, 10.0), (30.0, 10.0 + rise)] {
                let mut o = GrayObject::new(ObjectKind::Cube, Vec3::new(x, 0.0, 0.0));
                o.size = Vec3::new(if x < 0.0 { 40.0 } else { 59.9 }, top, 10.0);
                w.objects.insert(x as i32 as u32, o);
            }
            let mut p = Physics::build(&w, Vec3::new(-1.0, 10.1, 0.0));
            run(&mut p, Input::default(), 0.5);
            let mut input = Input { run: run_fast, jump: true, ..go(1.0, 0.0) };
            let from = p.feet.x;
            p.step(input);
            input.jump = false;
            while !p.grounded {
                p.step(input);
            }
            let want = jump_range(rise, run_fast).expect("erreichbar");
            assert!((p.feet.x - from - want).abs() < 0.25, "{rise}: {} statt {want}", p.feet.x - from);
        }
        assert!(jump_range(0.9, true).is_some() && jump_range(1.1, true).is_none());
    }

    #[test]
    fn reports_triggers() {
        let mut w = World::new(256, 0.0);
        let mut m = Marker::new(MarkerKind::Trigger, Vec3::ZERO);
        m.tag = "tor".into();
        w.markers.insert(1, m);
        let mut p = Physics::build(&w, Vec3::new(5.0, 0.1, 0.0));
        p.step(Input::default());
        assert!(p.zone.is_none());
        run(&mut p, go(-1.0, 0.0), 1.1);
        assert_eq!(p.zone, Some((MarkerKind::Trigger, "tor".to_owned())));
    }

    #[test]
    fn ice_carries_water_does_not() {
        for (kind, stands) in [(SurfaceKind::Ice, true), (SurfaceKind::Water, false)] {
            let mut w = World::new(256, 0.0);
            w.surfaces.insert(1, Surface::new(kind, Vec3::new(0.0, 5.0, 0.0), Vec2::splat(20.0)));
            let mut p = Physics::build(&w, Vec3::new(0.0, 6.0, 0.0));
            run(&mut p, Input::default(), 3.0);
            assert_eq!(p.feet.y > 4.9, stands, "{kind:?} {}", p.feet.y);
        }
    }

    #[test]
    fn ice_slides_swamp_holds_and_rivers_push() {
        let world = |kind, y| {
            let mut w = World::new(256, 0.0);
            w.surfaces.insert(1, Surface::new(kind, Vec3::new(0.0, y, 0.0), Vec2::splat(200.0)));
            w
        };
        // Strecke nach einer Sekunde Laufen und das Nachrutschen danach.
        let walk = |w: &World| {
            let mut p = Physics::build(w, Vec3::new(0.0, 0.6, 0.0));
            run(&mut p, Input::default(), 0.5);
            run(&mut p, go(1.0, 0.0), 1.0);
            let walked = p.feet.x;
            run(&mut p, Input::default(), 1.0);
            (walked, p.feet.x - walked)
        };
        let (walked, slid) = walk(&world(SurfaceKind::Ice, 0.5));
        assert!(walked < 3.5 && slid > 1.0, "{walked} {slid}");
        let (walked, slid) = walk(&world(SurfaceKind::Swamp, 0.5));
        assert!((1.0..1.6).contains(&walked) && slid < 0.05, "{walked} {slid}");

        let mut w = World::new(256, 10.0);
        let river = blockora_core::River { winding: 0.0, ..Default::default() };
        let line = river.line(&w, &[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)]);
        river.apply(&mut w.terrain, &line);
        w.surfaces.insert(1, river.surface(SurfaceKind::Water, &line).expect("Fluss"));
        let mut p = Physics::build(&w, Vec3::new(0.0, 9.0, 0.0));
        run(&mut p, Input::default(), 4.0);
        let flow = w.surfaces[&1].flow_at(0.0, 0.0).x;
        assert!(p.feet.x * flow > 3.0, "{} {flow}", p.feet);
    }
}
