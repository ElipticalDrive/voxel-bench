//! The world's exposed faces: keeps the cells the world changes set and gives every side of a
//! solid cell whose neighbour there is empty. Knob `update`: 1 (default) patches the faces
//! around each changed cell (its own six and the six facing it) in the list it gives, a face
//! gone filled by the last one (so in an order the changes made); 0 finds them all afresh, in
//! order by cell, then side. Both give the same set of faces.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crate::edges::{
    faces::{self, Face},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Mode, Out, Read, Write};

const SIDES: [[i8; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Default)]
struct Node {
    patch: bool,
    /// Solid cells and their materials; ordered, so the faces come in the same order each run.
    cells: BTreeMap<[i32; 3], u16>,
    /// Rebuilding: the exposed faces by cell and side (an index into [`SIDES`]), with their
    /// materials.
    exposed: BTreeMap<([i32; 3], u8), u16>,
    /// Patching: each exposed face's place in `faces`, by cell and side.
    at: HashMap<([i32; 3], u8), usize>,
    faces: faces::Value,
    /// Patching: the list `faces` was patched from, given before it; nobody else holding it,
    /// it is brought up to date and patched instead of copying `faces`, which the program
    /// still holds as the last value given.
    spare: faces::Value,
    /// The places in `faces` written since it was `spare` (`None`: unknown).
    since: Option<Vec<usize>>,
    /// Faces of the list written by patches.
    touched: u64,
    /// Times the whole list was copied to be patched.
    copies: u64,
}

fn step(cell: [i32; 3], side: usize) -> [i32; 3] {
    [0, 1, 2].map(|a| cell[a] + SIDES[side][a] as i32)
}

impl Node {
    /// Makes the faces of `cell` what the cells say.
    fn refresh(&mut self, cell: [i32; 3]) {
        for side in 0..SIDES.len() {
            match self.cells.get(&cell) {
                Some(&m) if !self.cells.contains_key(&step(cell, side)) => self.exposed.insert((cell, side as u8), m),
                _ => self.exposed.remove(&(cell, side as u8)),
            };
        }
    }
    fn rebuild(&mut self) {
        self.exposed.clear();
        let cells: Vec<_> = self.cells.keys().copied().collect();
        for cell in cells {
            self.refresh(cell);
        }
    }
    /// The list made what the cells say around each changed cell, face by face: one added at
    /// the end, one gone filled by the last.
    fn patch(&mut self, changed: impl Iterator<Item = [i32; 3]>) {
        let near: BTreeSet<_> = changed.flat_map(|c| std::iter::once(c).chain((0..SIDES.len()).map(move |s| step(c, s)))).collect();
        let mut faces = std::mem::take(&mut self.faces);
        if Arc::get_mut(&mut faces).is_none() {
            let mut spare = std::mem::take(&mut self.spare);
            match (Arc::get_mut(&mut spare), self.since.take()) {
                (Some(old), Some(since)) => {
                    let (n, kept) = (faces.len(), old.len().min(faces.len()));
                    old.truncate(n);
                    old.extend_from_slice(&faces[kept..]);
                    since.into_iter().filter(|&i| i < kept).for_each(|i| old[i] = faces[i]);
                }
                _ => {
                    spare = Arc::new(faces.to_vec());
                    self.copies += 1;
                }
            }
            (self.spare, faces, self.since) = (faces, spare, Some(vec![]));
        }
        let list = Arc::get_mut(&mut faces).unwrap();
        let mut wrote = |i: usize, touched: &mut u64| {
            *touched += 1;
            if let Some(since) = &mut self.since {
                since.push(i);
            }
        };
        for cell in near {
            for (side, &normal) in SIDES.iter().enumerate() {
                let key = (cell, side as u8);
                let want = self.cells.get(&cell).filter(|_| !self.cells.contains_key(&step(cell, side)));
                match (want, self.at.get(&key).copied()) {
                    (Some(&m), Some(i)) if list[i].material != m => {
                        list[i].material = m;
                        wrote(i, &mut self.touched);
                    }
                    (Some(&material), None) => {
                        self.at.insert(key, list.len());
                        wrote(list.len(), &mut self.touched);
                        list.push(Face { cell, normal, material });
                    }
                    (None, Some(i)) => {
                        self.at.remove(&key);
                        list.swap_remove(i);
                        if let Some(moved) = list.get(i) {
                            let side = SIDES.iter().position(|&n| n == moved.normal).unwrap();
                            self.at.insert((moved.cell, side as u8), i);
                        }
                        wrote(i, &mut self.touched);
                    }
                    _ => {}
                }
            }
        }
        self.faces = faces;
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &world_changes::Value = io.input(0);
        for c in changes.iter() {
            match c.material {
                0 => self.cells.remove(&c.cell),
                m => self.cells.insert(c.cell, m),
            };
        }
        if !changes.is_empty() {
            if self.patch {
                self.patch(changes.iter().map(|c| c.cell));
            } else {
                self.rebuild();
                let faces = self.exposed.iter().map(|(&(cell, side), &material)| Face { cell, normal: SIDES[side as usize], material });
                (self.faces, self.since) = (Arc::new(faces.collect()), None);
            }
        }
        io.put::<faces::Value>(0, self.faces.clone());
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![faces::port("faces")],
        knobs: vec![KnobDecl { name: "update", default: 1.0, doc: "1 patches the faces around each change, 0 finds them all afresh", modes: &[Mode { value: 1.0, name: "patch" }, Mode { value: 0.0, name: "rebuild" }] }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("faces", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Every side of a solid cell facing an empty one, from the world's changes.",
            mr_core::node_maker(|k: &Knobs| Box::new(Node { patch: k.get("update") != 0.0, ..Node::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of changes the patched list holds the faces found afresh (as a
    /// set), each once, and a change writes at most two faces of the list for each of the
    /// twelve it can expose or hide (one written, one moved into a gap). The list held by the
    /// program as the last value given is copied whole at most once: after that the one given
    /// before it is patched.
    #[test]
    fn patched_list_holds_the_faces_found_afresh() {
        let mut s = 3u64;
        for round in 0..100 {
            let mut r = |m: u32| next(&mut s) % m;
            let (mut kept, mut fresh) = (Node { patch: true, ..Node::default() }, Node::default());
            let span = 2 + r(6) as i32;
            // What the program holds of the last value given, most frames.
            let mut held = None;
            for _ in 0..20 {
                let mut batch = BTreeMap::new();
                for _ in 0..r(30) {
                    let c = [0, 0, 0].map(|_: i32| r(span as u32) as i32 - 1);
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(4) as u16 });
                }
                for (&c, &m) in &batch {
                    for n in [&mut kept, &mut fresh] {
                        if m == 0 { n.cells.remove(&c) } else { n.cells.insert(c, m) };
                    }
                }
                let before = kept.touched;
                kept.patch(batch.keys().copied());
                assert!(kept.touched - before <= 24 * batch.len() as u64, "round {round}");
                held = (r(4) != 0).then(|| kept.faces.clone());
                fresh.rebuild();
                let mut list: Vec<_> = kept.faces.iter().map(|f| (f.cell, f.normal, f.material)).collect();
                list.sort();
                let mut want: Vec<_> = fresh.exposed.iter().map(|(&(c, side), &m)| (c, SIDES[side as usize], m)).collect();
                want.sort();
                assert_eq!(list, want, "round {round}");
            }
            assert!(kept.copies <= 1 && held.is_none_or(|h| Arc::ptr_eq(&h, &kept.faces)), "round {round}");
        }
    }
}
