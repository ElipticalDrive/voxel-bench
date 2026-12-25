//! That the checks ask hits at both ends of a ray (`0 <= t <= tmax`, both counting): every
//! reference giving a ray query, found by its type, planted as a technique leaving one end out.
use mr_core::check::{Sampling, check};
use mr_core::{Cases, Component, DynNode, Io, Knobs, Meaning, Ray};

use super::{CONTACTS, Finds, Hit, Members, Value};

/// The hits a planted query leaves out, by their `t` and the ray's `tmax`.
type LeavesOut = fn(f32, f32) -> bool;

/// A query without the hits left out.
struct Short(Value, LeavesOut);

impl Finds for Short {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        self.0.find(ray, tmax, none).filter(|h| !self.1(h.t, tmax))
    }
}

/// A reference's node, its query made [`Short`].
struct Node(Box<dyn DynNode>, LeavesOut);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        self.0.call(f, io);
        if let Some(q) = io.take_output(0) {
            let q = q.downcast::<Value>().expect("a ray query");
            super::put(io, 0, Short(*q, self.1));
        }
    }
}

/// `reference` as a technique leaving out `out`, its knobs at their defaults.
fn planted(reference: Component, out: LeavesOut) -> Component {
    let (new, knobs) = (reference.new.clone(), reference.knobs.iter().map(|k| (k.name, k.default_value())).collect::<Vec<_>>());
    Component {
        doc: "Planted technique.",
        new: mr_core::node_maker(move |k| Box::new(Node(new(&Knobs { values: knobs.clone(), ..k.clone() }), out))),
        meta: &[("is", "technique")],
        knobs: vec![],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Cases::default(),
        code: vec![],
        ..reference
    }
}

/// The elements told apart from the reference's where the rays asked touch, and all compared
/// there, of `reference` leaving out `out`.
fn wrong(name: &str, reference: &Component, out: LeavesOut) -> (usize, usize) {
    let mut lib = crate::library();
    let reference = reference.clone();
    lib.components_mut().push(("planted_short", mr_core::component_maker(move || planted(reference.clone(), out))));
    let (mut wrong, mut all) = (0, 0);
    for s in check(&lib, "planted_short", &Sampling { seeds: vec![1, 2], frames: 3, ways: 1 }) {
        let i = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
        if s.reference == name && s.regions.iter().any(|(_, r)| *r == CONTACTS.name) {
            (wrong, all) = (wrong + i.total - i.equal, all + i.total);
        }
    }
    (wrong, all)
}

#[test]
fn a_query_leaving_out_an_end_of_the_ray_is_found_whatever_it_asks() {
    let lib = crate::library();
    let mut asked = 0;
    let mut unfound = vec![];
    for p in lib.made().parts.iter().filter(|p| p.meaning == Some(Meaning::Reference)) {
        let c = &p.component;
        if !c.outputs.first().is_some_and(|o| o.typed() == std::any::TypeId::of::<Value>()) {
            continue;
        }
        let [none, last, first] = [|_, _| false, |t, tmax| t == tmax, |t, _| t == 0.0].map(|out: LeavesOut| wrong(p.name, c, out));
        println!("{}: wrong of all: whole {none:?}, without t = tmax {last:?}, without t = 0 {first:?}", p.name);
        // A reference whose cases no touching rays exercise is asked none.
        if none.1 == 0 {
            continue;
        }
        asked += 1;
        if none.0 != 0 || last.0 == 0 || first.0 == 0 {
            unfound.push(p.name);
        }
    }
    assert!(asked > 1 && unfound.is_empty(), "{asked} references asked, not told: {unfound:?}");
}
