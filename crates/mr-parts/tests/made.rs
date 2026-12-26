//! The library's declarations are made once and kept: what the checker asks of every component
//! (its node type, meaning, references, the library's refusals) makes no component again, so
//! its cost grows with the number of components, not with its square. Counted by
//! [`mr_core::Library::components_made`].
use mr_core::{check, meta};

#[test]
fn the_checker_makes_each_component_once() {
    let lib = mr_parts::library();
    let n = lib.components().len();
    let before = lib.components_made();
    let made = lib.made();
    assert_eq!(lib.components_made() - before, n, "made once each");
    let before = lib.components_made();
    for p in &made.parts {
        let c = &p.component;
        assert_eq!(meta::type_of(&lib, c).map(|t| t.0), made.type_name(p), "{}", p.name);
        assert_eq!(meta::meaning(&lib, c), p.meaning, "{}", p.name);
        let _ = check::references_of(&lib, c);
        let _ = check::has_reference(&lib, c);
        let _ = meta::refusal(&lib, p.name, c);
    }
    assert!(meta::refused(&lib).is_empty());
    assert_eq!(meta::meanings(&lib).len(), n);
    let again = lib.components_made() - before;
    println!("{n} components: made {n} times, then {again} more while every one was asked about");
    assert_eq!(again, 0, "asking about every component made components again");
    // A copy holds them, also once its list changed: only what the list no longer has is gone.
    let mut copy = lib.clone();
    copy.components_mut().pop();
    let before = copy.components_made();
    assert_eq!(copy.made().parts.len(), n - 1);
    assert_eq!(copy.components_made() - before, 0);
}

/// A library of more components than a fixed table could hold, each that judges none copied twice
/// under its own name (a copy: a closure giving the original's declaration; a reference or a
/// probe copied would tie with its original, which the library refuses), is made and checked as
/// the small one: each declaration made once, every copy of the type and meaning of its original,
/// nothing refused, and a copied technique scored as its original is in the library itself.
#[test]
fn a_library_of_copies_is_checked_like_the_library() {
    let small = mr_parts::library();
    let mut lib = mr_parts::library();
    let judges = |c: &mr_core::Component| c.probes.is_some() || meta::meaning(&small, c) == Some(mr_core::Meaning::Reference);
    let copied: Vec<_> = small.components().iter().filter(|(_, make)| !judges(&make())).collect();
    for copy in 1..=2 {
        for (name, make) in &copied {
            let make = make.clone();
            let name: &'static str = format!("{name}_copy{copy}").leak();
            lib.components_mut().push((name, mr_core::component_maker(move || make())));
        }
    }
    let n = lib.components().len();
    assert!(copied.len() > 64 && n == small.components().len() + 2 * copied.len(), "{n} components, {} copied", copied.len());
    let before = lib.components_made();
    let made = lib.made();
    assert_eq!(lib.components_made() - before, n, "made once each");
    let original = |name: &str| name.split_once("_copy").map_or(name.to_string(), |(o, _)| o.to_string());
    for p in &made.parts {
        let o = made.parts.iter().find(|q| q.name == original(p.name)).unwrap();
        assert_eq!((made.type_name(p), p.meaning), (made.type_name(o), o.meaning), "{}", p.name);
    }
    assert_eq!(meta::refused(&lib), Vec::<String>::new());
    assert_eq!(meta::meanings(&lib).len(), n);
    let technique = small
        .components()
        .iter()
        .map(|(name, make)| (*name, make()))
        .find(|(_, c)| meta::meaning(&small, c) == Some(mr_core::Meaning::Compared) && check::has_reference(&small, c))
        .expect("a technique with a reference")
        .0;
    let sampling = check::Sampling { seeds: vec![1], frames: 2, ways: check::Sampling::WAYS };
    // Per placement the elements equal and their total, or why it was not scored.
    type Scored = Vec<(String, Result<(usize, usize), check::Unscored>)>;
    let scored = |lib: &mr_core::Library, name: &str| -> Scored {
        let scores = check::check(lib, name, &sampling);
        scores.into_iter().map(|s| (s.placement, s.outcome.map(|i| (i.equal, i.total)))).collect()
    };
    let own = scored(&small, technique);
    println!("{n} components; {technique}: {own:?}");
    assert!(own.iter().any(|(_, o)| o.is_ok()), "{technique} was scored nowhere");
    assert_eq!(scored(&lib, &format!("{technique}_copy2")), own);
}
