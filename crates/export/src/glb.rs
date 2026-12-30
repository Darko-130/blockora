//! Schreibt die Welt als binäres glTF 2.0.

use crate::{Engine, ExportError};
use blockora_core::{Element, Marker, MarkerKind, SurfaceKind, SurfaceShape, TriMesh, World, element};
use glam::{Quat, Vec3};
use gltf_json as json;
use json::validation::Checked::Valid;
use json::validation::USize64;
use std::collections::BTreeMap;

/// Kantenlänge der exportierten Terrain-Kacheln. Groß genug für wenige Knoten,
/// klein genug für 16-Bit-Indizes und sinnvolles Culling in der Engine.
const EXPORT_CHUNK: usize = 128;

pub struct Glb {
    pub bytes: Vec<u8>,
    pub triangles: usize,
}

struct Builder {
    root: json::Root,
    bin: Vec<u8>,
    triangles: usize,
}

struct NodeSpec {
    name: String,
    position: Vec3,
    rotation: Quat,
    material: json::Index<json::Material>,
    extras: serde_json::Value,
}

/// Welcher Teil der Welt in die Datei kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    All,
    /// Alles außer dem Terrain.
    Elements,
    /// Eine einzelne Terrain-Kachel.
    Tile(usize, usize),
}

/// Anzahl der Terrain-Kacheln je Seite.
pub fn tiles_per_side(world: &World) -> usize {
    world.terrain.cells().div_ceil(EXPORT_CHUNK)
}

pub fn build(
    world: &World,
    engine: Engine,
    name: &str,
    part: Part,
    progress: &dyn Fn(f32),
) -> Result<Glb, ExportError> {
    let mut b = Builder {
        root: json::Root {
            asset: json::Asset { generator: Some("Blockora".into()), ..Default::default() },
            ..Default::default()
        },
        bin: Vec::new(),
        triangles: 0,
    };
    // Godot legt für Knoten mit "-col" beim Import automatisch Kollision an.
    let col = if engine == Engine::Godot { "-col" } else { "" };
    let mut groups = Vec::new();

    if part != Part::Elements {
        let gray = b.material("Graybox_Terrain", [138, 140, 144], 1.0, false);
        let t = &world.terrain;
        let n = tiles_per_side(world);
        let (xs, zs) = match part {
            Part::Tile(x, z) => (x..x + 1, z..z + 1),
            _ => (0..n, 0..n),
        };
        let mut children = Vec::new();
        for cz in zs {
            for cx in xs.clone() {
                let mesh = t.region(cx * EXPORT_CHUNK, cz * EXPORT_CHUNK, EXPORT_CHUNK).mesh(1, false);
                let spec = NodeSpec {
                    name: format!("Terrain_{cx:02}_{cz:02}{col}"),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    material: gray,
                    extras: serde_json::json!({ "type": "terrain" }),
                };
                children.extend(b.mesh_node(&mesh, spec)?);
            }
            progress((cz + 1) as f32 / n as f32);
        }
        groups.extend(b.group("Terrain", children)?);
    }
    if matches!(part, Part::Tile(..)) {
        return b.finish_scene(name, groups);
    }

    // Gruppen werden eigene Knoten; ihre Mitglieder liegen relativ dazu.
    let pivots = group_pivots(world);
    let mut members: BTreeMap<u32, Vec<Node>> = BTreeMap::new();
    let origin = |group: u32| pivots.get(&group).copied().unwrap_or(Vec3::ZERO);

    for kind in SurfaceKind::ALL {
        let mut children = Vec::new();
        for (i, s) in world.surfaces.values().filter(|s| s.kind == kind).enumerate() {
            let base = format!("{}_{:02}", kind.export_name(), i + 1);
            let alpha = if kind == SurfaceKind::Water { 0.75 } else { 1.0 };
            let material = b.material(&base, s.color, alpha, kind == SurfaceKind::Lava);
            // Nur Eis ist begehbar. Wasser, Lava und Sumpf bekommen nie Kollision.
            let suffix = if kind.is_solid() { col } else { "" };
            let mut extras = serde_json::json!({ "type": kind.default_tag(), "tag": s.tag });
            if s.shape == SurfaceShape::River {
                extras["shape"] = "river".into();
            }
            let spec = NodeSpec {
                name: format!("{base}{suffix}"),
                position: s.position - origin(s.group),
                rotation: Quat::from_rotation_y(s.yaw.to_radians()),
                material,
                extras,
            };
            let node = b.mesh_node(&s.mesh(), spec)?;
            sort_in(node, s.group, &pivots, &mut members, &mut children);
        }
        groups.extend(b.group(kind.export_name(), children)?);
    }

    if !world.objects.is_empty() {
        let gray = b.material("Graybox_Object", [176, 178, 182], 1.0, false);
        let mut count = BTreeMap::new();
        let mut children = Vec::new();
        for o in world.objects.values() {
            let n = count.entry(o.kind).or_insert(0);
            *n += 1;
            let spec = NodeSpec {
                name: format!("{}_{n:02}{col}", o.kind.export_name()),
                position: o.position - origin(o.group),
                rotation: o.rotation.normalize(),
                material: gray,
                extras: serde_json::json!({ "type": o.kind.export_name().to_lowercase() }),
            };
            let node = b.mesh_node(&o.mesh(), spec)?;
            sort_in(node, o.group, &pivots, &mut members, &mut children);
        }
        groups.extend(b.group("Objects", children)?);
    }

    let mut children = Vec::new();
    for (name, m) in named_markers(world) {
        let mut extras = serde_json::json!({ "type": m.kind.default_tag(), "tag": m.tag });
        if m.kind.is_zone() {
            extras["size"] = serde_json::json!(m.size.to_array());
        }
        let node = b.root.push(json::Node {
            name: Some(name),
            translation: Some((m.position - origin(m.group)).to_array()),
            rotation: Some(json::scene::UnitQuaternion(m.rotation().to_array())),
            extras: Some(serde_json::value::to_raw_value(&extras)?),
            ..Default::default()
        });
        sort_in(Some(node), m.group, &pivots, &mut members, &mut children);
    }
    groups.extend(b.group("Markers", children)?);

    let mut children = Vec::new();
    for (i, (group, nodes)) in members.into_iter().enumerate() {
        children.push(b.root.push(json::Node {
            name: Some(format!("Group_{:02}", i + 1)),
            translation: Some(origin(group).to_array()),
            children: Some(nodes),
            ..Default::default()
        }));
    }
    groups.extend(b.group("Groups", children)?);

    b.finish_scene(name, groups)
}

/// Mitte der Unterseite je Gruppe. Gruppen mit nur einem Mitglied zählen nicht.
fn group_pivots(world: &World) -> BTreeMap<u32, Vec3> {
    let mut members: BTreeMap<u32, Vec<Element>> = BTreeMap::new();
    for (id, group) in world.elements().filter(|(_, g)| *g != 0) {
        members.entry(group).or_default().extend(world.element(id));
    }
    members
        .into_iter()
        .filter(|(_, m)| m.len() > 1)
        .filter_map(|(g, m)| Some((g, element::base(element::bounds(&m)?))))
        .collect()
}

/// Marker mit ihren Knotennamen, je Art durchnummeriert.
pub fn named_markers(world: &World) -> impl Iterator<Item = (String, &Marker)> {
    MarkerKind::ALL.into_iter().flat_map(|k| {
        let same = world.markers.values().filter(move |m| m.kind == k).enumerate();
        same.map(move |(i, m)| (format!("{}_{:02}", k.export_name(), i + 1), m))
    })
}

type Node = json::Index<json::Node>;

/// Ordnet einen Knoten seiner Gruppe zu, sonst seiner Kategorie.
fn sort_in(
    node: Option<Node>,
    group: u32,
    pivots: &BTreeMap<u32, Vec3>,
    members: &mut BTreeMap<u32, Vec<Node>>,
    category: &mut Vec<Node>,
) {
    if pivots.contains_key(&group) {
        members.entry(group).or_default().extend(node);
    } else {
        category.extend(node);
    }
}

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

impl Builder {
    fn material(&mut self, name: &str, rgb: [u8; 3], alpha: f32, glow: bool) -> json::Index<json::Material> {
        use json::material::*;
        let [r, g, b] = rgb.map(linear);
        self.root.push(json::Material {
            name: Some(name.to_owned()),
            alpha_mode: Valid(if alpha < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque }),
            double_sided: alpha < 1.0,
            emissive_factor: EmissiveFactor(if glow { [r, g, b] } else { [0.0; 3] }),
            pbr_metallic_roughness: PbrMetallicRoughness {
                base_color_factor: PbrBaseColorFactor([r, g, b, alpha]),
                metallic_factor: StrengthFactor(0.0),
                roughness_factor: StrengthFactor(if alpha < 1.0 { 0.2 } else { 0.9 }),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    fn group(
        &mut self,
        name: &str,
        children: Vec<json::Index<json::Node>>,
    ) -> Result<Option<json::Index<json::Node>>, ExportError> {
        if children.is_empty() {
            return Ok(None);
        }
        Ok(Some(self.root.push(json::Node {
            name: Some(name.to_owned()),
            children: Some(children),
            ..Default::default()
        })))
    }

    /// Hängt Daten 4-Byte-ausgerichtet an und legt View und Accessor an.
    fn accessor(
        &mut self,
        data: impl Iterator<Item = u8>,
        count: usize,
        component: json::accessor::ComponentType,
        type_: json::accessor::Type,
        bounds: Option<(Vec3, Vec3)>,
    ) -> json::Index<json::Accessor> {
        let start = self.bin.len();
        self.bin.extend(data);
        let length = self.bin.len() - start;
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let target = if type_ == json::accessor::Type::Scalar {
            json::buffer::Target::ElementArrayBuffer
        } else {
            json::buffer::Target::ArrayBuffer
        };
        let view = self.root.push(json::buffer::View {
            buffer: json::Index::new(0),
            byte_length: USize64::from(length),
            byte_offset: Some(USize64::from(start)),
            byte_stride: None,
            name: None,
            target: Some(Valid(target)),
            extensions: None,
            extras: None,
        });
        let v = |p: Vec3| serde_json::json!(p.to_array());
        self.root.push(json::Accessor {
            buffer_view: Some(view),
            byte_offset: None,
            count: USize64::from(count),
            component_type: Valid(json::accessor::GenericComponentType(component)),
            extensions: None,
            extras: None,
            type_: Valid(type_),
            min: bounds.map(|b| v(b.0)),
            max: bounds.map(|b| v(b.1)),
            name: None,
            normalized: false,
            sparse: None,
        })
    }

    /// Leere Meshes (z. B. komplett gelochte Kacheln) werden ausgelassen.
    fn mesh_node(&mut self, m: &TriMesh, spec: NodeSpec) -> Result<Option<json::Index<json::Node>>, ExportError> {
        use json::accessor::{ComponentType as C, Type as T};
        use json::mesh::Semantic;
        let Some(bounds) = m.bounds().filter(|_| !m.is_empty()) else {
            return Ok(None);
        };
        let n = m.positions.len();
        let bytes3 = |v: &[[f32; 3]]| v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>();
        let pos = self.accessor(bytes3(&m.positions).into_iter(), n, C::F32, T::Vec3, Some(bounds));
        let nor = self.accessor(bytes3(&m.normals).into_iter(), n, C::F32, T::Vec3, None);
        let uv = m.uvs.iter().flatten().flat_map(|f| f.to_le_bytes());
        let uv = self.accessor(uv, n, C::F32, T::Vec2, None);
        let count = m.indices.len();
        let idx = if n < u16::MAX as usize {
            let it = m.indices.iter().flat_map(|i| (*i as u16).to_le_bytes());
            self.accessor(it, count, C::U16, T::Scalar, None)
        } else {
            let it = m.indices.iter().flat_map(|i| i.to_le_bytes());
            self.accessor(it, count, C::U32, T::Scalar, None)
        };
        self.triangles += count / 3;
        if self.bin.len() > u32::MAX as usize - (64 << 20) {
            return Err(ExportError::TooLarge);
        }
        let mesh = self.root.push(json::Mesh {
            extensions: None,
            extras: None,
            name: Some(spec.name.trim_end_matches("-col").to_owned()),
            primitives: vec![json::mesh::Primitive {
                attributes: BTreeMap::from([
                    (Valid(Semantic::Positions), pos),
                    (Valid(Semantic::Normals), nor),
                    (Valid(Semantic::TexCoords(0)), uv),
                ]),
                extensions: None,
                extras: None,
                indices: Some(idx),
                material: Some(spec.material),
                mode: Valid(json::mesh::Mode::Triangles),
                targets: None,
            }],
            weights: None,
        });
        let extras = serde_json::value::to_raw_value(&spec.extras)?;
        Ok(Some(self.root.push(json::Node {
            name: Some(spec.name),
            mesh: Some(mesh),
            translation: (spec.position != Vec3::ZERO).then(|| spec.position.to_array()),
            rotation: (spec.rotation != Quat::IDENTITY).then(|| json::scene::UnitQuaternion(spec.rotation.to_array())),
            extras: Some(extras),
            ..Default::default()
        })))
    }

    fn finish_scene(mut self, name: &str, groups: Vec<Node>) -> Result<Glb, ExportError> {
        let root = self.root.push(json::Node {
            name: Some(name.to_owned()),
            children: (!groups.is_empty()).then_some(groups),
            ..Default::default()
        });
        let scene = json::Scene { name: Some(name.to_owned()), nodes: vec![root], extensions: None, extras: None };
        self.root.scene = Some(self.root.push(scene));
        self.finish()
    }

    fn finish(mut self) -> Result<Glb, ExportError> {
        if !self.bin.is_empty() {
            self.root.push(json::Buffer {
                byte_length: USize64::from(self.bin.len()),
                name: None,
                uri: None,
                extensions: None,
                extras: None,
            });
        }
        let mut text = serde_json::to_vec(&self.root)?;
        text.resize(text.len().next_multiple_of(4), b' ');
        let has_bin = !self.bin.is_empty();
        let total = 12 + 8 + text.len() + if has_bin { 8 + self.bin.len() } else { 0 };
        let total32 = u32::try_from(total).map_err(|_| ExportError::TooLarge)?;
        let mut out = Vec::with_capacity(total);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend(total32.to_le_bytes());
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(text);
        if has_bin {
            out.extend((self.bin.len() as u32).to_le_bytes());
            out.extend(b"BIN\0");
            out.extend(self.bin);
        }
        Ok(Glb { bytes: out, triangles: self.triangles })
    }
}
