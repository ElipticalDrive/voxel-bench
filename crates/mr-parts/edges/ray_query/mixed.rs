//! That a free case is free of each element, with planted queries: one deciding one ray by one
//! mode of a free case and the next by another, one giving an answer of no mode.
use mr_core::check::{Sampling, Score, check};
use mr_core::{Cases, Component, DynNode, Keeps, Knobs, Ray};

use super::{CONTACTS, Hit, Orient};

/// How a planted query decides a free case, a ray at a time.
#[derive(Clone, Copy, PartialEq)]
pub enum Resolve {
    /// One mode for one ray, the other for the next (by the ray's numbers).
    Mixed,
    /// Every ray by the case's first mode; where the modes' answers differ, the answer of neither.
    Off,
}

/// The answer by `resolve` of the two a free case's modes give for `ray`.
pub fn resolved<O: Orient>(resolve: Resolve, ray: &Ray, modes: impl Fn(usize) -> Option<Hit<O>>) -> Option<Hit<O>> {
    if resolve == Resolve::Mixed {
        let bits = ray.origin.iter().chain(&ray.dir).fold(0u32, |a, x| (a ^ x.to_bits()).wrapping_mul(0x9e37_79b1).rotate_left(13));
        return modes((bits.wrapping_mul(0x85eb_ca6b) >> 31) as usize);
    }
    let (one, other) = (modes(0), modes(1));
    if one == other {
        return one;
    }
    // A material no generator gives (they are small).
    one.or(other).map(|h| Hit { material: 60_000, ..h })
}

/// A technique with the ports and functions of `reference`, made by `new`, stating `mode` of
/// `case`.
pub fn like(reference: Component, new: fn(&Knobs) -> Box<dyn DynNode>, case: &'static str, mode: &'static str) -> Component {
    let cases = Cases { keeps: vec![Keeps { case, mode, ..Default::default() }], ..Cases::default() };
    Component { doc: "Planted technique.", new: mr_core::node_maker(new), meta: &[("is", "technique")], knobs: vec![], known: mr_core::known_maker(mr_core::known::none), cases, ..reference }
}

/// The scores of planted technique `name`.
fn scores(lib: &mr_core::Library, name: &str) -> Vec<Score> {
    let s = check(lib, name, &Sampling { seeds: vec![1, 2], frames: 3, ways: Sampling::WAYS });
    for s in &s {
        println!("{s}");
    }
    s
}

/// Equal and compared, of `scores` on the made inputs of every placement together.
fn made(scores: &[Score]) -> (usize, usize) {
    let made = scores.iter().filter(|s| s.regions.iter().any(|(_, r)| *r == CONTACTS.name));
    made.map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"))).fold((0, 0), |(e, t), i| (e + i.equal, t + i.total))
}

/// Checks planted techniques of one case: one mixing its two modes scores equal where the case is
/// left free (`mixed`), though not where either mode is decided (`decided`, so both occur among
/// the rays asked); one giving an answer of neither (`off`) is refused, at the rays where the
/// modes differ only.
pub fn free_of_each_ray(mixed: fn() -> Component, decided: [fn() -> Component; 2], off: fn() -> Component) {
    let mut lib = crate::library();
    lib.components.extend([("planted_mixed", mr_core::component_maker(mixed)), ("planted_first", mr_core::component_maker(decided[0])), ("planted_second", mr_core::component_maker(decided[1])), ("planted_off", mr_core::component_maker(off))]);
    let s = scores(&lib, "planted_mixed");
    for s in &s {
        assert!(s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}")).fraction() == 1.0, "{s}");
    }
    let (equal, total) = made(&s);
    assert!(equal == total && total > 0, "{equal} of {total}");
    let wrong = ["planted_first", "planted_second"].map(|name| {
        let (equal, total) = made(&scores(&lib, name));
        assert!(equal < total, "{name}: {equal} of {total}");
        total - equal
    });
    // At the rays where the modes differ the mixed query is wrong under one of the two.
    let (equal, total) = made(&scores(&lib, "planted_off"));
    assert_eq!(total - equal, wrong[0] + wrong[1], "planted_off: {equal} of {total}");
}
