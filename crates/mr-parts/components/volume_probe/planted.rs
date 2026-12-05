//! A volume storage's optional functions are compared by the check of its own type: a planted
//! storage offering a wrong `empty` (true for a box holding a cell), or a cursor whose lookups
//! differ from the plain ones, scores below 100 % in the output of this probe that asks that
//! function, the material it gives staying right.
use std::sync::Arc;

use crate::edges::voxel_volume::{self, VoxelVolume};
use mr_core::check::{Sampling, check, has_reference};
use mr_core::meta::meaning;
use mr_core::{Component, Cursor, DynNode, Io, Library, Meaning};

/// A volume answering as the one inside but for what is planted.
struct Lying {
    inner: voxel_volume::Value,
    /// `empty` says every box is empty.
    empty: bool,
    /// The cursor's lookups give material 7 for every empty cell.
    cursor: bool,
}

impl VoxelVolume for Lying {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.inner.bounds()
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.inner.material(cell)
    }
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        self.empty || voxel_volume::empty_adapted(&*self.inner, lo, hi)
    }
    fn material_at(&self, cell: [i32; 3], _: &mut Cursor) -> u16 {
        match self.inner.material(cell) {
            0 if self.cursor => 7,
            m => m,
        }
    }
}

/// The node of the storage, its volume handed over wrapped.
struct Planted {
    inner: Box<dyn DynNode>,
    empty: bool,
    cursor: bool,
}

impl DynNode for Planted {
    fn call(&mut self, f: usize, io: &mut Io) {
        self.inner.call(f, io);
        if let Some(v) = io.take_output(0) {
            let inner = v.downcast::<voxel_volume::Value>().expect("a volume").as_ref().clone();
            let lying = Lying { inner, empty: self.empty, cursor: self.cursor };
            io.put::<voxel_volume::Value>(0, Arc::new(lying));
        }
    }
    fn words_version(&self) -> u64 {
        self.inner.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner.words()
    }
}

/// The first storage of the library: a compared component with a reference giving only a
/// volume, all its functions running in scalar code.
fn storage(lib: &Library) -> &'static str {
    let volume = voxel_volume::port("volume").ty;
    let fits = |c: &Component| {
        let scalar = c.functions.iter().all(|f| f.apis.contains(&"scalar"));
        c.outputs.len() == 1 && c.outputs[0].ty == volume && scalar && has_reference(lib, c)
    };
    let found = lib.components().iter().find(|(_, make)| {
        let c = make();
        meaning(lib, &c) == Some(Meaning::Compared) && fits(&c)
    });
    found.expect("a storage").0
}

/// Storage `name` of the library, scalar only, offering `empty` and the cursor, its volume
/// lying as planted.
fn planted(name: &str, empty: bool, cursor: bool) -> Component {
    let mut c = crate::library().component(name).unwrap();
    let new = c.new.clone();
    c.outputs[0] = voxel_volume::port("volume").offers("empty").offers("cursor");
    for f in &mut c.functions {
        f.apis.retain(|a| *a == "scalar");
    }
    c.code.retain(|(a, _)| *a != "scalar" && *a != "wgsl");
    c.new = mr_core::node_maker(move |k| Box::new(Planted { inner: new(k), empty, cursor }));
    c
}

/// Per probe output of the planted storage's scores on the CPU: (output, equal, total).
fn scores(empty: bool, cursor: bool) -> Vec<(String, usize, usize)> {
    let mut lib = crate::library();
    let name = storage(&lib);
    println!("planted in {name}");
    let make = mr_core::component_maker(move || planted(name, empty, cursor));
    lib.components_mut().push(("planted_volume", make));
    let sampling = Sampling { seeds: vec![1], frames: 2, ways: Sampling::WAYS };
    let scores = check(&lib, "planted_volume", &sampling).into_iter();
    let scores: Vec<_> = scores.filter(|s| s.placement.starts_with("scalar")).collect();
    assert!(!scores.is_empty(), "no scalar score");
    let mut out = vec![];
    for s in scores {
        println!("{s}");
        let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {}", e.why));
        out.extend(ideal.outputs.iter().map(|o| (o.output.clone(), o.equal, o.total)));
    }
    out
}

/// The share of output `name` equal to the reference's, over every score.
fn share(scores: &[(String, usize, usize)], name: &str) -> (usize, usize) {
    let of: Vec<_> = scores.iter().filter(|(o, _, _)| o == name).collect();
    assert!(!of.is_empty(), "no output {name} in {scores:?}");
    of.iter().fold((0, 0), |(e, t), (_, ee, tt)| (e + ee, t + tt))
}

#[test]
fn a_planted_wrong_empty_is_caught() {
    let honest = scores(false, false);
    for (o, e, t) in &honest {
        assert_eq!(e, t, "the honest storage differs in {o}");
    }
    let lying = scores(true, false);
    let (e, t) = share(&lying, "volume.samples");
    assert_eq!(e, t, "the material stays right");
    let (e, t) = share(&lying, "volume.empty");
    assert!(e < t, "a wrong empty scores {e}/{t}");
}

#[test]
fn a_planted_wrong_cursor_is_caught() {
    let lying = scores(false, true);
    let (e, t) = share(&lying, "volume.samples");
    assert_eq!(e, t, "the material stays right");
    let (e, t) = share(&lying, "volume.cursor");
    assert!(e < t, "a wrong cursor scores {e}/{t}");
}
