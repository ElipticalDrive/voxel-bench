//! That a free case is free of each element, with planted queries: one deciding one ray by one
//! mode of a free case and the next by another, one giving an answer of no mode.
use std::any::Any;

use mr_core::check::{Sampling, Score, check};
use mr_core::{Cases, Component, DynNode, Keeps, Knobs, Ray};

use super::{CONTACTS, Hit, Members, WRONG_CELL};

/// How a planted query decides a free case, a ray at a time.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Resolve {
    /// One mode for one ray, the other for the next (by the ray's numbers).
    Mixed,
    /// Every ray by the case's first mode; where the modes' answers differ, the answer of neither.
    Off,
}

/// The answer by `resolve` of the two a free case's modes give for `ray`.
pub(crate) fn resolved<O: Members>(resolve: Resolve, ray: &Ray, modes: impl Fn(usize) -> Option<Hit<O>>) -> Option<Hit<O>> {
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
pub(crate) fn like(reference: Component, new: fn(&Knobs) -> Box<dyn DynNode>, case: &'static str, mode: &'static str) -> Component {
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

/// One variant's words ([`Score::variant`]) and its equal, compared and wrong-cell elements.
type Made = (Vec<String>, (usize, usize, usize));

/// Per variant of the code run ([`Score::variant`]), of `scores` on the made inputs of every
/// placement together: equal, compared, and of the others those differing by a wrong cell.
fn made(scores: &[Score]) -> Vec<Made> {
    let mut by: Vec<Made> = vec![];
    for s in scores.iter().filter(|s| s.regions.iter().any(|(_, r)| *r == CONTACTS.name)) {
        let i = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
        let cells: usize = i.outputs.iter().filter_map(|c| c.kind(WRONG_CELL)).map(|k| k.count).sum();
        let at = match by.iter().position(|(v, _)| *v == s.variant) {
            Some(at) => at,
            None => {
                by.push((s.variant.clone(), (0, 0, 0)));
                by.len() - 1
            }
        };
        let (e, t, w) = &mut by[at].1;
        (*e, *t, *w) = (*e + i.equal, *t + i.total, *w + cells);
    }
    by
}

/// Checks planted techniques of one case, in each variant of their code run: one mixing its two
/// modes scores equal where the case is left free (`mixed`), though not where either mode is
/// decided (`decided`, so both occur among the rays asked); one giving an answer of neither
/// (`off`) is refused, at the rays where the modes differ only. Those rays are bounded, not
/// counted: each is a wrong cell under one decided mode or differs from it there in the parts
/// held only, so off's wrong elements are at least the decided ones' wrong cells together and at
/// most their wrong elements together. Not equal to the latter: a decided query may differ from
/// its reference at a ray where its two modes give one answer of the parts held (by a rounding
/// step of t, as a reference deciding each mode may round otherwise), where off is right; and
/// which rays its modes differ at depends on the parts held (a part such as the orientation may
/// differ alone), so the variants differ in it. `T` is the struct of the techniques' node type.
pub(crate) fn free_of_each_ray<T: Any>(mixed: fn() -> Component, decided: [fn() -> Component; 2], off: fn() -> Component) {
    let mut lib = crate::library();
    lib.components_mut().extend([("planted_mixed", mr_core::component_of::<T>(mixed)), ("planted_first", mr_core::component_of::<T>(decided[0])), ("planted_second", mr_core::component_of::<T>(decided[1])), ("planted_off", mr_core::component_of::<T>(off))]);
    let s = scores(&lib, "planted_mixed");
    for s in &s {
        assert!(s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}")).fraction() == 1.0, "{s}");
    }
    let mixed = made(&s);
    assert!(!mixed.is_empty() && mixed.iter().all(|(_, (e, t, _))| e == t && *t > 0), "{mixed:?}");
    let [first, second] = ["planted_first", "planted_second"].map(|name| made(&scores(&lib, name)));
    let off = made(&scores(&lib, "planted_off"));
    let of = |by: &[Made], v: &Vec<String>, name: &str| {
        by.iter().find(|(w, _)| w == v).unwrap_or_else(|| panic!("{name}: no variant {v:?}")).1
    };
    for (v, _) in &mixed {
        let ((e1, t1, c1), (e2, t2, c2), (e, t, _)) = (of(&first, v, "planted_first"), of(&second, v, "planted_second"), of(&off, v, "planted_off"));
        assert!(e1 < t1 && e2 < t2, "{v:?}: planted_first {e1} of {t1}, planted_second {e2} of {t2}");
        let wrong = t - e;
        assert!(wrong > 0 && c1 + c2 <= wrong && wrong <= (t1 - e1) + (t2 - e2), "{v:?}: planted_off {e} of {t}, wrong {wrong}; the decided ones' wrong cells {c1} + {c2}, wrong elements {} + {}", t1 - e1, t2 - e2);
    }
}
