//! A world for stress tests: chambers, interiors. A solid cube of `size` cells hollowed into box
//! rooms on a grid of `pitch` cells, walls `wall` cells thick (so a room's inside is `pitch` less
//! `wall` cells a side), as many rooms a side as fit; each wall between two neighbouring rooms is
//! pierced, in `doors` per cent of the walls (100 = every wall, 0 = sealed rooms), by a door
//! `door` cells wide and high whose place along the wall is hashed per wall by `random::hash`
//! under `seed`; the outer walls have none and what the rooms leave of the cube is solid. Not a
//! height field: a view ends within a room's length whatever the world's size (occlusion is
//! everything), long sight lines run only through aligned doors, and walls are flat and large.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, a run along x or z set to materials 0-5 (dug or built), chosen by `seed` and
//! the value's number. How it ideally looks, the same every value: the colours of its
//! materials and its lights and sky.
use std::any::TypeId;

use crate::edges::{
    lights::Lights,
    materials::{self, Material},
    world_changes::{self, Change},
};
use crate::edits::edits;
use crate::random::{hash, hash3};

#[cfg(test)]
mod tests;

/// The chambers' shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
    pitch: i32,
    wall: i32,
    door: i32,
    doors: u32,
    seed: u32,
}

impl Shape {
    fn of(values: &[f64]) -> Shape {
        let at = |i: usize, lo: i32, hi: i32| (values[i] as i32).clamp(lo, hi);
        // A room's inside is at least two cells, and a door no wider than it.
        let pitch = at(1, 4, 64);
        let wall = at(2, 1, pitch - 2);
        Shape {
            size: at(0, 4, 256),
            pitch,
            wall,
            door: at(3, 1, pitch - wall),
            doors: at(4, 0, 100) as u32,
            seed: values[5] as u32,
        }
    }

    /// How many rooms stand along each axis (at least one: the cube is then at least pitch).
    fn rooms(&self) -> i32 {
        ((self.size - self.wall) / self.pitch).max(1)
    }

    /// The edge of what the rooms fill, from 0: their walls, the last one included.
    fn extent(&self) -> i32 {
        self.rooms() * self.pitch + self.wall
    }

    /// Whether the wall that crosses axis `a` at room line `i` (between rooms `i - 1` and `i`),
    /// in the room column (`j`, `k`) of the other two axes, has its door open at offsets
    /// (`u`, `v`) along them from the room's inside edge, those two axes in order after `a`.
    fn doorway(&self, a: i32, i: i32, j: i32, k: i32, u: i32, v: i32) -> bool {
        let h = hash3(self.seed ^ (a as u32 + 1).wrapping_mul(0x85eb_ca6b), i, j, k);
        let room = self.pitch - self.wall;
        let place = |w: u32| (hash(h ^ w) % (room - self.door + 1) as u32) as i32;
        let (u0, v0) = (place(1), place(2));
        h % 100 < self.doors
            && (u0..u0 + self.door).contains(&u)
            && (v0..v0 + self.door).contains(&v)
    }

    /// Whether cell `c` is solid.
    fn solid(&self, c: [i32; 3]) -> bool {
        if c.iter().any(|&a| a >= self.extent()) {
            return true;
        }
        let in_wall = |a: usize| c[a] % self.pitch < self.wall;
        let walls: Vec<usize> = (0..3).filter(|&a| in_wall(a)).collect();
        match walls[..] {
            [] => false,
            [a] => {
                let (b, d) = ((a + 1) % 3, (a + 2) % 3);
                let line = c[a] / self.pitch;
                let inside = |x: usize| c[x] % self.pitch - self.wall;
                // The outer walls have no door; where two walls cross there is none either.
                let (j, k) = (c[b] / self.pitch, c[d] / self.pitch);
                !(line > 0
                    && line < self.rooms()
                    && !in_wall(b)
                    && !in_wall(d)
                    && self.doorway(a as i32, line, j, k, inside(b), inside(d)))
            }
            _ => true,
        }
    }

    /// Every full cell, as changes.
    fn whole(&self) -> Vec<Change> {
        let mut out = vec![];
        for x in 0..self.size {
            for y in 0..self.size {
                for z in 0..self.size {
                    if self.solid([x, y, z]) {
                        out.push(Change { cell: [x, y, z], material: 1 });
                    }
                }
            }
        }
        out
    }

    /// The cube it fills: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.size)
    }
}

/// The colour of material 1, then grey for every material after it.
const COLOURS: [[f32; 3]; 2] = [[0.75, 0.55, 0.4], [0.7, 0.7, 0.7]];

/// A pale sky; warm light from above, cool from below, the sides between.
const LIGHTS: Lights = Lights { sky: [0.75, 0.8, 0.9], sides: [0.9, 0.85, 0.75, 0.4, 0.5, 0.65] };

/// The settings, in the order a feed is given their values: the shape's, then `edits`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 64.0, "edge of the cube, cells (4 to 256)"),
    ("pitch", 16.0, "cells from one room's wall to the next (4 to 64)"),
    ("wall", 2.0, "thickness of a wall, cells (1 to pitch - 2)"),
    ("door", 4.0, "width and height of a door, cells (1 to the room's inside)"),
    ("doors", 60.0, "per cent of the walls between rooms with a door, 0 sealed (0 to 100)"),
    ("seed", 0.0, "which doors' places and which edits"),
    ("edits", 4.0, "cells changed each value after the first"),
];

/// Its world changes, value by value.
fn changes(values: &[f64]) -> crate::Feed {
    let (shape, edited) = (Shape::of(values), values[6].max(0.0) as u32);
    let mut f = 0u32;
    Box::new(move || {
        let (lo, s) = shape.cube();
        let changes = if f == 0 { shape.whole() } else { edits(lo, s, edited, shape.seed, f) };
        f += 1;
        changes
            .iter()
            .flat_map(|c: &Change| {
                [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]
            })
            .collect()
    })
}

/// The colours of its materials, each value.
fn colours(_: &[f64]) -> crate::Feed {
    Box::new(|| {
        let mut out = vec![];
        COLOURS.iter().for_each(|&colour| mr_core::Element::write(&Material { colour }, &mut out));
        out
    })
}

/// Its lights and sky, each value.
fn lights(_: &[f64]) -> crate::Feed {
    Box::new(|| LIGHTS.words())
}

/// The chambers as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::World {
        doc: "Chambers: a solid cube of `size` cells hollowed into box rooms on a grid of `pitch` cells with walls `wall` thick; each wall between two neighbouring rooms has, in `doors` per cent of them (100 = every wall, 0 = sealed rooms), a door `door` cells wide and high at a place along the wall hashed per wall under `seed`; outer walls and what the rooms leave of the cube are solid. Not a height field: a view ends within one room's length whatever the world's size (occlusion is everything: a walk does little work, a rasteriser draws every room's faces), long sight lines only through aligned doors, flat large faces for merging. Then `edits` cells a value. Colours, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<world_changes::Value>(), changes),
            (TypeId::of::<materials::Value>(), colours),
            (TypeId::of::<Lights>(), lights),
        ],
    }
}
