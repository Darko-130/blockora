//! Welt plus Änderungsverlauf. Jede Bearbeitung läuft über [`Document`], damit
//! Undo/Redo lückenlos ist und die Ansicht weiß, was neu zu zeichnen ist.

use crate::element::{Element, ElementId};
use crate::marker::Marker;
use crate::object::GrayObject;
use crate::surface::Surface;
use crate::terrain::{GridRect, Terrain};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// Speicherobergrenze des Verlaufs; die ältesten Schritte fallen zuerst weg.
const HISTORY_BYTES: usize = 512 * 1024 * 1024;
const TILE: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub terrain: Terrain,
    pub surfaces: BTreeMap<u32, Surface>,
    pub objects: BTreeMap<u32, GrayObject>,
    pub markers: BTreeMap<u32, Marker>,
}

impl World {
    pub fn new(cells: usize, height: f32) -> Self {
        Self {
            terrain: Terrain::new(cells, height),
            surfaces: BTreeMap::new(),
            objects: BTreeMap::new(),
            markers: BTreeMap::new(),
        }
    }
}

/// Was sich seit dem letzten Abholen geändert hat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub chunks: BTreeSet<(usize, usize)>,
    pub surfaces: BTreeSet<u32>,
    pub objects: BTreeSet<u32>,
    pub markers: BTreeSet<u32>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.surfaces.is_empty() && self.objects.is_empty() && self.markers.is_empty()
    }
}

#[derive(Clone)]
struct Tile {
    heights: Vec<f32>,
    holes: Vec<u8>,
}

/// Ein Eintrag speichert jeweils „den anderen Zustand“. Anwenden tauscht ihn
/// mit der Welt, derselbe Eintrag dient danach also der Gegenrichtung.
enum Edit {
    Tiles(Vec<((usize, usize), Tile)>),
    Surface(u32, Option<Surface>),
    Object(u32, Option<GrayObject>),
    Marker(u32, Option<Marker>),
}

struct Entry {
    label: &'static str,
    edits: Vec<Edit>,
    bytes: usize,
    /// Kennung des Zustands vor bzw. nach diesem Schritt.
    before: u64,
    after: u64,
}

#[derive(Default)]
struct Pending {
    label: &'static str,
    tiles: HashMap<(usize, usize), Tile>,
    surfaces: BTreeMap<u32, Option<Surface>>,
    objects: BTreeMap<u32, Option<GrayObject>>,
    markers: BTreeMap<u32, Option<Marker>>,
}

pub struct Document {
    world: World,
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    pending: Option<Pending>,
    changes: Changes,
    next_id: u32,
    next_state: u64,
    state: u64,
    saved_state: u64,
}

impl Document {
    pub fn new(world: World) -> Self {
        // Elemente und Gruppen teilen sich einen Nummernkreis.
        let ids = world.surfaces.keys().chain(world.objects.keys()).chain(world.markers.keys()).copied();
        let next_id = ids.chain(world.elements().map(|(_, g)| g)).max().map_or(1, |m| m.saturating_add(1));
        let mut doc = Self {
            world,
            undo: VecDeque::new(),
            redo: Vec::new(),
            pending: None,
            changes: Changes::default(),
            next_id,
            next_state: 1,
            state: 0,
            saved_state: 0,
        };
        doc.mark_all_changed();
        doc
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn terrain(&self) -> &Terrain {
        &self.world.terrain
    }

    /// Kennung des aktuellen Zustands; ändert sich mit jedem Schritt.
    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn is_modified(&self) -> bool {
        self.state != self.saved_state
    }

    /// Merkt sich, dass `state` erfolgreich gespeichert wurde.
    pub fn mark_saved(&mut self, state: u64) {
        self.saved_state = state;
    }

    /// Kennzeichnet das Dokument als ungespeichert (z. B. nach Wiederherstellung).
    pub fn mark_unsaved(&mut self) {
        self.saved_state = u64::MAX;
    }

    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    fn mark_all_changed(&mut self) {
        let t = &self.world.terrain;
        self.changes.chunks.extend(t.chunks_touching(t.full_rect()));
        self.changes.surfaces.extend(self.world.surfaces.keys());
        self.changes.objects.extend(self.world.objects.keys());
        self.changes.markers.extend(self.world.markers.keys());
    }

    // --- Bearbeiten -------------------------------------------------------

    /// Beginnt einen Schritt. Läuft bereits einer, wird er fortgesetzt; so
    /// ergibt ein ganzer Pinselstrich genau einen Undo-Schritt.
    pub fn begin(&mut self, label: &'static str) {
        if self.pending.is_none() {
            self.pending = Some(Pending { label, ..Default::default() });
        }
    }

    pub fn is_editing(&self) -> bool {
        self.pending.is_some()
    }

    fn pending(&mut self) -> &mut Pending {
        self.pending.get_or_insert_with(Pending::default)
    }

    /// Ändert das Terrain innerhalb von `rect`. Der alte Zustand wird vorher gesichert.
    pub fn edit_terrain(&mut self, rect: GridRect, f: impl FnOnce(&mut Terrain)) {
        for z in rect.z0 / TILE..=rect.z1 / TILE {
            for x in rect.x0 / TILE..=rect.x1 / TILE {
                if !self.pending().tiles.contains_key(&(x, z)) {
                    let tile = copy_tile(&self.world.terrain, x, z);
                    self.pending().tiles.insert((x, z), tile);
                }
            }
        }
        f(&mut self.world.terrain);
        let chunks = self.world.terrain.chunks_touching(rect);
        self.changes.chunks.extend(chunks);
    }

    /// Setzt oder entfernt (`None`) ein Objekt.
    pub fn set_object(&mut self, id: u32, value: Option<GrayObject>) {
        let old = swap_entry(&mut self.world.objects, id, value);
        self.pending().objects.entry(id).or_insert(old);
        self.changes.objects.insert(id);
    }

    /// Setzt oder entfernt (`None`) eine Fläche.
    pub fn set_surface(&mut self, id: u32, value: Option<Surface>) {
        let old = swap_entry(&mut self.world.surfaces, id, value);
        self.pending().surfaces.entry(id).or_insert(old);
        self.changes.surfaces.insert(id);
    }

    /// Setzt oder entfernt (`None`) einen Marker.
    pub fn set_marker(&mut self, id: u32, value: Option<Marker>) {
        let old = swap_entry(&mut self.world.markers, id, value);
        self.pending().markers.entry(id).or_insert(old);
        self.changes.markers.insert(id);
    }

    pub fn add(&mut self, e: Element) -> ElementId {
        match e {
            Element::Object(o) => ElementId::Object(self.add_object(o)),
            Element::Surface(s) => ElementId::Surface(self.add_surface(s)),
            Element::Marker(m) => {
                let id = self.new_id();
                self.set_marker(id, Some(m));
                ElementId::Marker(id)
            }
        }
    }

    pub fn remove(&mut self, id: ElementId) {
        match id {
            ElementId::Object(i) => self.set_object(i, None),
            ElementId::Surface(i) => self.set_surface(i, None),
            ElementId::Marker(i) => self.set_marker(i, None),
        }
    }

    /// Ersetzt ein vorhandenes Element. Die Art muss zur Kennung passen, sonst passiert nichts.
    pub fn replace(&mut self, id: ElementId, e: Element) {
        match (id, e) {
            (ElementId::Object(i), Element::Object(o)) => self.set_object(i, Some(o)),
            (ElementId::Surface(i), Element::Surface(s)) => self.set_surface(i, Some(s)),
            (ElementId::Marker(i), Element::Marker(m)) => self.set_marker(i, Some(m)),
            _ => {}
        }
    }

    pub fn add_object(&mut self, o: GrayObject) -> u32 {
        let id = self.new_id();
        self.set_object(id, Some(o));
        id
    }

    pub fn add_surface(&mut self, s: Surface) -> u32 {
        let id = self.new_id();
        self.set_surface(id, Some(s));
        id
    }

    /// Unbenutzte Nummer für ein Element oder eine Gruppe.
    pub fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Schließt den Schritt ab. Ohne tatsächliche Änderung entsteht kein Eintrag.
    pub fn commit(&mut self) -> bool {
        let Some(p) = self.pending.take() else {
            return false;
        };
        let mut edits = Vec::new();
        let mut bytes = 256;
        let tiles: Vec<_> = p
            .tiles
            .into_iter()
            .filter(|((x, z), old)| {
                let now = copy_tile(&self.world.terrain, *x, *z);
                now.heights != old.heights || now.holes != old.holes
            })
            .collect();
        if !tiles.is_empty() {
            bytes += tiles.iter().map(|(_, t)| t.heights.len() * 5).sum::<usize>();
            edits.push(Edit::Tiles(tiles));
        }
        for (id, old) in p.surfaces {
            if self.world.surfaces.get(&id) != old.as_ref() {
                edits.push(Edit::Surface(id, old));
            }
        }
        for (id, old) in p.objects {
            if self.world.objects.get(&id) != old.as_ref() {
                edits.push(Edit::Object(id, old));
            }
        }
        for (id, old) in p.markers {
            if self.world.markers.get(&id) != old.as_ref() {
                edits.push(Edit::Marker(id, old));
            }
        }
        if edits.is_empty() {
            return false;
        }
        let before = self.state;
        self.state = self.next_state;
        self.next_state += 1;
        self.redo.clear();
        self.undo.push_back(Entry { label: p.label, edits, bytes, before, after: self.state });
        let mut total: usize = self.undo.iter().map(|e| e.bytes).sum();
        while total > HISTORY_BYTES && self.undo.len() > 1 {
            if let Some(e) = self.undo.pop_front() {
                total -= e.bytes;
            }
        }
        true
    }

    /// Verwirft den laufenden Schritt und stellt den vorherigen Stand her.
    pub fn cancel(&mut self) {
        let Some(p) = self.pending.take() else {
            return;
        };
        let mut edits = vec![Edit::Tiles(p.tiles.into_iter().collect())];
        edits.extend(p.surfaces.into_iter().map(|(id, s)| Edit::Surface(id, s)));
        edits.extend(p.objects.into_iter().map(|(id, o)| Edit::Object(id, o)));
        edits.extend(p.markers.into_iter().map(|(id, m)| Edit::Marker(id, m)));
        for e in &mut edits {
            self.swap(e);
        }
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.back().map(|e| e.label)
    }

    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(|e| e.label)
    }

    pub fn undo(&mut self) -> bool {
        self.commit();
        let Some(mut e) = self.undo.pop_back() else {
            return false;
        };
        for edit in e.edits.iter_mut().rev() {
            self.swap(edit);
        }
        self.state = e.before;
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.commit();
        let Some(mut e) = self.redo.pop() else {
            return false;
        };
        for edit in &mut e.edits {
            self.swap(edit);
        }
        self.state = e.after;
        self.undo.push_back(e);
        true
    }

    fn swap(&mut self, edit: &mut Edit) {
        match edit {
            Edit::Tiles(tiles) => {
                for ((x, z), tile) in tiles {
                    let now = copy_tile(&self.world.terrain, *x, *z);
                    paste_tile(&mut self.world.terrain, *x, *z, tile);
                    *tile = now;
                    let rect = tile_rect(&self.world.terrain, *x, *z);
                    let chunks = self.world.terrain.chunks_touching(rect);
                    self.changes.chunks.extend(chunks);
                }
            }
            Edit::Surface(id, other) => {
                *other = swap_entry(&mut self.world.surfaces, *id, other.take());
                self.changes.surfaces.insert(*id);
            }
            Edit::Object(id, other) => {
                *other = swap_entry(&mut self.world.objects, *id, other.take());
                self.changes.objects.insert(*id);
            }
            Edit::Marker(id, other) => {
                *other = swap_entry(&mut self.world.markers, *id, other.take());
                self.changes.markers.insert(*id);
            }
        }
    }
}

fn swap_entry<T>(map: &mut BTreeMap<u32, T>, id: u32, value: Option<T>) -> Option<T> {
    match value {
        Some(v) => map.insert(id, v),
        None => map.remove(&id),
    }
}

fn tile_rect(t: &Terrain, x: usize, z: usize) -> GridRect {
    GridRect {
        x0: x * TILE,
        z0: z * TILE,
        x1: (x * TILE + TILE - 1).min(t.cells()),
        z1: (z * TILE + TILE - 1).min(t.cells()),
    }
}

fn copy_tile(t: &Terrain, x: usize, z: usize) -> Tile {
    let r = tile_rect(t, x, z);
    let mut tile = Tile { heights: Vec::new(), holes: Vec::new() };
    for z in r.z0..=r.z1 {
        let (a, b) = (t.idx(r.x0, z), t.idx(r.x1, z));
        tile.heights.extend_from_slice(&t.heights[a..=b]);
        tile.holes.extend_from_slice(&t.holes[a..=b]);
    }
    tile
}

fn paste_tile(t: &mut Terrain, x: usize, z: usize, tile: &Tile) {
    let r = tile_rect(t, x, z);
    let w = r.x1 - r.x0 + 1;
    for (i, z) in (r.z0..=r.z1).enumerate() {
        let a = t.idx(r.x0, z);
        t.heights[a..a + w].copy_from_slice(&tile.heights[i * w..(i + 1) * w]);
        t.holes[a..a + w].copy_from_slice(&tile.holes[i * w..(i + 1) * w]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ObjectKind;
    use crate::surface::SurfaceKind;
    use crate::{Brush, BrushKind};
    use glam::{Vec2, Vec3};

    fn stroke(d: &mut Document, kind: BrushKind, at: Vec2) {
        let b = Brush { kind, radius: 12.0, strength: 0.7, softness: 0.5, target: 0.0, seed: 1 };
        if let Some(r) = b.affected(d.terrain(), at, at) {
            d.edit_terrain(r, |t| b.stroke(t, at, at, 0.3));
        }
    }

    #[test]
    fn undo_redo_restores_every_state_exactly() {
        let mut d = Document::new(World::new(256, 0.0));
        let mut states = vec![d.world().clone()];
        // Pinselstrich über mehrere Kacheln, Loch, Fläche, Objekt, Löschen, alles gemischt.
        d.begin("a");
        stroke(&mut d, BrushKind::Raise, Vec2::new(-64.0, 0.0));
        stroke(&mut d, BrushKind::Raise, Vec2::new(127.0, 127.0));
        assert!(d.commit());
        states.push(d.world().clone());
        d.begin("b");
        stroke(&mut d, BrushKind::CutHole, Vec2::ZERO);
        assert!(d.commit());
        states.push(d.world().clone());
        d.begin("c");
        let s = d.add_surface(Surface::new(SurfaceKind::Water, Vec3::ZERO, Vec2::splat(5.0)));
        let o = d.add_object(GrayObject::new(ObjectKind::Cube, Vec3::ZERO));
        let m = d.add(Element::Marker(Marker::new(crate::MarkerKind::Goal, Vec3::ZERO)));
        assert!(d.commit());
        states.push(d.world().clone());
        d.begin("d");
        d.set_surface(s, None);
        d.remove(m);
        d.set_object(o, Some(GrayObject::new(ObjectKind::Arch, Vec3::ONE)));
        stroke(&mut d, BrushKind::Lower, Vec2::ZERO);
        assert!(d.commit());
        states.push(d.world().clone());

        for _ in 0..2 {
            for s in states.iter().rev().skip(1) {
                assert!(d.undo());
                assert_eq!(d.world(), s);
            }
            assert!(!d.undo() && !d.is_modified());
            for s in &states[1..] {
                assert!(d.redo());
                assert_eq!(d.world(), s);
            }
            assert!(!d.redo() && d.is_modified());
        }
    }

    #[test]
    fn cancel_and_empty_commit_leave_no_trace() {
        let mut d = Document::new(World::new(256, 3.0));
        let before = d.world().clone();
        d.begin("x");
        stroke(&mut d, BrushKind::Raise, Vec2::ZERO);
        let id = d.add_object(GrayObject::new(ObjectKind::Wall, Vec3::ZERO));
        d.set_object(id, None);
        d.cancel();
        assert_eq!(d.world(), &before);
        d.begin("leer");
        assert!(!d.commit());
        assert!(!d.is_modified() && d.undo_label().is_none());
    }

    #[test]
    fn dragging_merges_into_one_step() {
        let mut d = Document::new(World::new(256, 0.0));
        d.begin("setzen");
        let id = d.add_object(GrayObject::new(ObjectKind::Cube, Vec3::ZERO));
        d.commit();
        for i in 1..50 {
            d.begin("ziehen");
            d.set_object(id, Some(GrayObject::new(ObjectKind::Cube, Vec3::X * i as f32)));
        }
        d.commit();
        d.undo();
        assert_eq!(d.world().objects[&id].position, Vec3::ZERO);
    }

    #[test]
    fn saved_state_follows_undo() {
        let mut d = Document::new(World::new(256, 0.0));
        d.begin("a");
        stroke(&mut d, BrushKind::Raise, Vec2::ZERO);
        d.commit();
        d.mark_saved(d.state());
        assert!(!d.is_modified());
        d.undo();
        assert!(d.is_modified());
        d.redo();
        assert!(!d.is_modified());
    }

    #[test]
    fn reports_changed_chunks_only() {
        let mut d = Document::new(World::new(256, 0.0));
        assert_eq!(d.take_changes().chunks.len(), 16);
        d.begin("a");
        stroke(&mut d, BrushKind::Raise, Vec2::new(-96.0, -96.0));
        d.commit();
        assert_eq!(d.take_changes().chunks.into_iter().collect::<Vec<_>>(), [(0, 0)]);
        assert!(d.take_changes().is_empty());
    }
}
