//! A technique for openness is scored against the openness itself: one whose rays all go to one
//! side is exact by the contract of a reference casting the same ones, and further from its truth
//! than one casting the rays of the reference as it is; and eight of those are nearer it than four.
use crate::edges::{
    ray_query::{Finds, Plain, RayQuery},
    sky_openness::Openness,
};
use crate::nodes::sky_opennesses;
use mr_core::check::{Sampling, TRUTH, check};
use mr_core::{Component, Departs, DynNode, Io, Nil, Ray};

/// Openness by four diagonals on the side of +x alone, each mirrored to the surface's side.
struct OneSided<Q>(Q, f32);

impl<Q: Finds> Openness for OneSided<Q> {
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let free = |&(y, z): &(f32, f32)| {
            let e = [1.0, y, z];
            let along = n[0] * e[0] + n[1] * e[1] + n[2] * e[2];
            let dir = [0, 1, 2].map(|k| if along < 0.0 { e[k] - 2.0 * along * n[k] } else { e[k] });
            RayQuery::<Plain>::cast(&self.0, &Ray { origin: p, dir }, self.1).is_none()
        };
        [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().filter(|e| free(e)).count() as f32 / 4.0
    }
}

/// The reference's node, its contract those rays (`reach` in lengths of a diagonal), its truth its own.
struct Sided(Box<dyn DynNode>, f32);

impl DynNode for Sided {
    fn call(&mut self, function: usize, io: &mut Io) {
        match function {
            0 => sky_opennesses::run(io, 0, Nil, |q, _, _| OneSided(q, self.1)),
            _ => self.0.call(function, io),
        }
    }
}

/// The reference as the library holds it.
fn whole() -> Component {
    crate::library().component(own()).expect("in the library")
}

/// The name the library holds it by: its directory's.
fn own() -> &'static str {
    module_path!().split("::").nth(2).expect("the component's directory")
}

/// The reference, its contract cast to one side; trusted by the known answers of its truth, those
/// of its contract being its own rays'.
fn sided() -> Component {
    let made = whole();
    let (new, known) = (made.new.clone(), made.known.clone());
    Component {
        code: vec![],
        new: mr_core::node_maker(move |k| Box::new(Sided(new(k), k.get("reach") as f32))),
        known: mr_core::known_maker(move || known().into_iter().filter(|k| k.frames.iter().all(|f| f.expect[0].is_none())).collect()),
        ..made
    }
}

/// Of the points, the share a technique casting the rays of the contract of `reference` answers
/// less than half or more than twice the truth, with four rays (the default) and with eight; it is
/// exact by that contract.
fn far(reference: fn() -> Component) -> [f64; 2] {
    let mut lib = crate::library();
    let (_, make) = lib.components_mut().iter_mut().find(|(n, _)| *n == own()).expect("in the library");
    *make = mr_core::component_maker(reference);
    lib.components_mut().push(("a_planted_technique", mr_core::component_maker(move || {
        let mut c = Component { meta: &[("is", "technique")], known: mr_core::known_maker(Vec::new), code: vec![], ..reference() };
        c.outputs.truncate(1);
        c.functions.truncate(1);
        c
    })));
    let scores = check(&lib, "a_planted_technique", &Sampling { seeds: vec![1], ..Sampling::default() });
    [None, Some(Departs::Knob("occlusion_rays", 8.0))].map(|at| {
        let usual = scores.iter().filter(|s| s.departs.iter().eq(at.iter()));
        let outputs: Vec<_> = usual.flat_map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{}: {e:?}", s.placement)).outputs.clone()).collect();
        assert!(!outputs.is_empty() && outputs.iter().all(|o| o.total > 0 && o.equal == o.total), "exact by the contract: {outputs:?}");
        // From 2^24 steps on: a factor of two or more.
        let off: usize = outputs.iter().filter_map(|o| o.kind(TRUTH)).map(|k| k.steps.iter().skip(25).sum::<usize>()).sum();
        off as f64 / outputs.iter().map(|o| o.total).sum::<usize>() as f64
    })
}

#[test]
fn rays_to_one_side_are_further_from_the_true_openness() {
    let ([own, eight], [wrong, _]) = std::thread::scope(|s| {
        let own = s.spawn(|| far(whole));
        let wrong = far(sided);
        (own.join().expect("scored"), wrong)
    });
    assert!(own > 0.0 && wrong > 1.4 * own, "far from the truth: by its own rays {own}, by those to one side {wrong}");
    assert!(eight < 0.8 * own, "far from the truth: by four rays {own}, by eight {eight}");
}
