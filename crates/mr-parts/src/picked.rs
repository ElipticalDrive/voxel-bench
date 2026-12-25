//! The lists of picked cases of the library's edge types ([`mr_core::picked`]): what every one
//! keeps, and the cases of one inside a region.
pub(crate) use mr_core::picked::{Cases, component, give, places, seed, which};
use mr_core::Region;
#[cfg(test)]
use mr_core::check::Sampling;

/// The cases of `all` whose values lie in `region` (its number given): a case added is in every
/// region it lies in.
pub(crate) fn inside<V: Clone + Send + Sync + 'static>(mut all: Cases<V>, region: &Region) -> Cases<V> {
    all.retain(|(_, v)| region.contains(&(Box::new(v.clone()) as mr_core::Value)));
    all
}

/// What every list of picked cases keeps: each says why it is there, no two the same, and they
/// are no more than a check meets ([`mr_core::picked::misfit`]); and two inputs of one type, fed by
/// seeds the check sets apart, start at different cases, but in a list no longer than a run
/// (the few of a region): every run gives all of it, from the first.
#[cfg(test)]
pub(crate) fn holds<V>(cases: &Cases<V>) {
    assert_eq!(mr_core::picked::misfit(cases.iter().map(|(why, _)| *why)), None);
    let (n, s) = (cases.len(), Sampling::default());
    for &seed in s.seeds.iter().filter(|_| n > s.frames) {
        assert_ne!(which(seed, 0, n), which(seed.wrapping_add(0x1_0001), 0, n), "{n} cases: two inputs of seed {seed} start alike");
    }
}
