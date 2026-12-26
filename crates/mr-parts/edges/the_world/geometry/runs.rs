//! World changes as runs of cells: a compact way into a raw stream ([`mr_core::Way`]).
use mr_core::{KnobDecl, Knobs, Mode, Way};

use super::{Change, Value};

/// The way `runs`: changes following one another along an axis, set to one material, as one entry;
/// in their order, so the changes read back are those written, word for word.
pub struct Runs;

/// The bytes of a run: its first cell, its material and its number of cells. As many as one
/// change has in the stored form, so a stream of runs is never the longer.
const BYTES: usize = 16;

/// Runs go along z where nothing is said: the order most worlds state their cells in.
const AXIS: KnobDecl = KnobDecl {
    name: "axis",
    default: Some(2.0),
    doc: "the axis its runs of cells go along: the fastest in the order the cells are given makes the shortest stream",
    modes: &[Mode { value: 0.0, name: "x" }, Mode { value: 1.0, name: "y" }, Mode { value: 2.0, name: "z" }],
    step: 1.0,
    ..KnobDecl::NONE
};

/// The axis asked: the nearest of the three to a value naming none.
fn axis(knobs: &Knobs) -> usize {
    knobs.get(AXIS.name).clamp(0.0, 2.0) as usize
}

/// The cell `far` cells after `cell` along `axis`, if there is one.
fn along(mut cell: [i32; 3], axis: usize, far: u16) -> Option<[i32; 3]> {
    cell[axis] = cell[axis].checked_add(far.into())?;
    Some(cell)
}

impl Way for Runs {
    const NAME: &'static str = "runs";
    const KNOBS: &'static [KnobDecl] = &[AXIS];
    type Value = Value;
    fn write(v: &Value, knobs: &Knobs) -> Vec<u8> {
        let axis = axis(knobs);
        let mut runs: Vec<(Change, u16)> = vec![];
        for c in v.iter() {
            match runs.last_mut() {
                Some((first, n)) if *n < u16::MAX && first.material == c.material && along(first.cell, axis, *n) == Some(c.cell) => *n += 1,
                _ => runs.push((*c, 1)),
            }
        }
        let mut out = Vec::with_capacity(runs.len() * BYTES);
        for (first, n) in runs {
            first.cell.iter().for_each(|c| out.extend(c.to_le_bytes()));
            out.extend(first.material.to_le_bytes());
            out.extend(n.to_le_bytes());
        }
        out
    }
    fn read(bytes: &[u8], knobs: &Knobs) -> Result<Value, String> {
        let axis = axis(knobs);
        let (runs, rest) = bytes.as_chunks::<BYTES>();
        if !rest.is_empty() {
            return Err(format!("{} bytes are no whole runs of {BYTES}", bytes.len()));
        }
        let mut out = vec![];
        for (k, run) in runs.iter().enumerate() {
            let two = |at: usize| u16::from_le_bytes([run[at], run[at + 1]]);
            let coordinate = |k: usize| i32::from_le_bytes([run[4 * k], run[4 * k + 1], run[4 * k + 2], run[4 * k + 3]]);
            let (cell, material, n) = ([0, 1, 2].map(coordinate), two(12), two(14));
            for far in 0..n {
                let cell = along(cell, axis, far).ok_or_else(|| format!("run {k} leaves the space cells lie in"))?;
                out.push(Change { cell, material });
            }
        }
        Ok(crate::list::collect(out))
    }
}

#[cfg(test)]
mod tests {
    use mr_core::{Options, Program, Stream, Structure};

    use super::*;

    /// A slab of cells, z the fastest: its runs are far shorter than its cells, along that axis
    /// alone, and a program reads the changes back from an input node holding the bytes.
    #[test]
    fn a_slab_is_written_as_few_runs_and_read_back_from_an_input() {
        let cells = (0..4).flat_map(|x| (0..100).map(move |z| Change { cell: [x, -3, z], material: 1 + x as u16 }));
        let value: mr_core::Value = Box::new(crate::list::collect(cells.collect()));
        let port = super::super::port("value");
        let ways = port.ways();
        let written = |way: &str, axis: f64| {
            let knobs = Knobs { values: vec![(AXIS.name, axis)], ..Knobs::default() };
            ways.iter().find(|w| w.name() == way).unwrap().write(&port, &value, &knobs)
        };
        let (stored, z, x) = (written("stored", 0.0), written("runs", 2.0), written("runs", 0.0));
        let bytes = [&stored, &x, &z].map(|s| s.bytes().len());
        assert!(bytes[2] * 20 < bytes[0] && bytes[1] > 20 * bytes[2], "{bytes:?}");

        let lib = crate::library();
        let s = Structure::default();
        let read = s.node("read").of("world changes").knob("axis", "z").knob("way", "runs");
        read.read("stream", s.input("raw stream").named("file"));
        s.output(read.out("value")).named("o");
        let mut p = Program::compile_with(&s.built_in(&lib).unwrap(), &lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
        let element = p.input_element("file").unwrap().clone();
        p.set_input("file", &element, z.words()).unwrap();
        assert_eq!(p.next_stored().unwrap().remove(0).1.to_vec(), (port.stored.unwrap().upload)(&value));
        assert_eq!(Stream::of_words(&z.words()), z);
    }

    /// A run ends at the last cell there is, and one stated past it is none.
    #[test]
    fn a_run_past_the_last_cell_is_refused() {
        let last = Change { cell: [0, 0, i32::MAX], material: 1 };
        let knobs = Knobs { values: vec![(AXIS.name, 2.0)], ..Knobs::default() };
        let mut bytes = Runs::write(&crate::list::collect(vec![last, Change { cell: [0, 0, i32::MIN], ..last }]), &knobs);
        assert_eq!(bytes.len(), 2 * BYTES);
        assert_eq!(Runs::read(&bytes, &knobs).unwrap()[0], last);
        bytes[14] = 2;
        assert!(Runs::read(&bytes, &knobs).unwrap_err().contains("run 0 leaves the space"));
        assert!(Runs::read(&bytes[1..], &knobs).unwrap_err().contains("no whole runs"));
    }
}
