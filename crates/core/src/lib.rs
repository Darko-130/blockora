//! Kern von Blockora: Weltmodell, Bearbeitung, Undo und Projektdateien.
//!
//! Koordinaten wie in glTF und Godot: rechtshändig, Y zeigt nach oben,
//! 1 Einheit = 1 Meter. Das Terrain ist um den Ursprung zentriert.

pub mod brush;
pub mod document;
pub mod element;
pub mod generator;
pub mod landform;
pub mod marker;
pub mod mesh;
pub mod noise;
pub mod object;
pub mod prefab;
pub mod project;
pub mod road;
pub mod surface;
pub mod terrain;
pub mod water;

pub use brush::{Brush, BrushKind};
pub use document::{Changes, Document, World};
pub use element::{Element, ElementId, Motion};
pub use generator::GeneratorParams;
pub use landform::{Landform, LandformKind};
pub use marker::{Marker, MarkerKind};
pub use mesh::TriMesh;
pub use object::{GrayObject, ObjectKind};
pub use prefab::Prefab;
pub use road::Road;
pub use surface::{Surface, SurfaceKind, SurfaceShape};
pub use terrain::{CHUNK_CELLS, GridRect, Terrain};
pub use water::{Coast, Lake, River, Sea};
