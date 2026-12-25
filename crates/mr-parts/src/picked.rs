//! Cases picked by hand, given one a frame by a generator of an edge type: values that exercise
//! what a random draw seldom meets, each with the reason it is there in a few words. A fault
//! found in a mix of values is met from then on by adding its case to the type's list, and
//! nothing else.
//!
//! Which case a frame gives follows from the generator's seed and the frame alone ([`which`]):
//! the seeds of a check follow one another through the list, so a list no longer than what a
//! check draws ([`mr_core::check::Sampling`]) is met whole, whatever feeds beside it.
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Port, Read, Region, Write, check::Sampling};

/// Cases in the order given, each with why it is there.
pub(crate) type Cases<V> = Vec<(&'static str, V)>;

/// The place in a list of `n` cases of the one that frame `frame` (0 the first) of a generator
/// of seed `seed` gives: seed 1 starts at the first, each seed after where the frames of a check
/// of the one before it end, round and round.
pub(crate) fn which(seed: u32, frame: u32, n: usize) -> usize {
    let before = u64::from(seed.wrapping_sub(1)) * Sampling::default().frames as u64;
    ((before + u64::from(frame)) % n as u64) as usize
}

/// The cases of `all` whose values lie in `region` (its number given): a case added is in every
/// region it lies in.
pub(crate) fn inside<V: Clone + Send + Sync + 'static>(mut all: Cases<V>, region: &Region) -> Cases<V> {
    all.retain(|(_, v)| region.contains(&(Box::new(v.clone()) as mr_core::Value)));
    all
}

/// The knob `seed` of a generator of picked cases.
pub(crate) fn seed() -> KnobDecl {
    KnobDecl { name: "seed", default: Some(1.0), doc: "where in the list of cases it starts", step: 1.0, ..Default::default() }
}

struct Node<V> {
    cases: Cases<V>,
    seed: u32,
    frame: u32,
}

impl<V: Clone + Send + Sync + 'static> DynNode for Node<V> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (_, value) = &self.cases[which(self.seed, self.frame, self.cases.len())];
        io.put::<V>(0, value.clone());
        self.frame += 1;
    }
}

/// The one function of a generator of picked cases, called once a frame, writing its output as
/// `how` says; the generator adds the API its values are made in.
pub(crate) fn give(how: Out) -> FnDecl {
    FnDecl { reads: vec![Read::State], writes: vec![Write::State, Write::Output { port: 0, how }], ..FnDecl::new("give", Domain::Once) }
}

/// The generator of the cases `cases` gives of its knobs (`seed`, then `knobs`), one a frame,
/// written to `output` by `function` ([`give`]).
pub(crate) fn component<V: Clone + Send + Sync + 'static>(doc: &'static str, output: Port, function: FnDecl, knobs: Vec<KnobDecl>, cases: fn(&Knobs) -> Cases<V>) -> Component {
    Component {
        outputs: vec![output],
        knobs: std::iter::once(seed()).chain(knobs).collect(),
        functions: vec![function],
        meta: &[("is", "generator")],
        ..Component::new(doc, mr_core::node_maker(move |k: &Knobs| Box::new(Node { cases: cases(k), seed: k.get("seed") as u32, frame: 0 })))
    }
}

/// What every list of picked cases keeps: each says why it is there, no two the same; a check's
/// seeds and frames meet them all; and two inputs of one type, fed by seeds the check sets
/// apart, start at different cases.
#[cfg(test)]
pub(crate) fn holds<V>(cases: &Cases<V>) {
    let (n, s) = (cases.len(), Sampling::default());
    let whys: std::collections::BTreeSet<_> = cases.iter().map(|(why, _)| *why).collect();
    assert!(n > 0 && whys.len() == n && !whys.contains(""), "{n} cases, the reasons {whys:?}");
    let met: std::collections::BTreeSet<_> = s.seeds.iter().flat_map(|&seed| (0..s.frames as u32).map(move |f| which(seed, f, n))).collect();
    let missed: Vec<_> = (0..n).filter(|k| !met.contains(k)).map(|k| cases[k].0).collect();
    assert!(missed.is_empty(), "never met by a check: {missed:?}");
    for &seed in &s.seeds {
        assert_ne!(which(seed, 0, n), which(seed.wrapping_add(0x1_0001), 0, n), "{n} cases: two inputs of seed {seed} start alike");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Known answers: the cases in order, seed after seed, round and round.
    #[test]
    fn the_seeds_follow_one_another_through_the_list() {
        let of = |seed| [0, 1, 2, 3].map(|f| which(seed, f, 10));
        assert_eq!([of(1), of(2), of(3)], [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 0, 1]]);
    }
}
