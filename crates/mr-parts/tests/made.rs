//! The library's declarations are made once and kept: what the checker asks of every component
//! (its node type, meaning, references, the library's refusals) makes no component again, so
//! its cost grows with the number of components, not with its square. Counted by
//! [`mr_core::components_made`] (on this thread).
use mr_core::{check, components_made, meta};

#[test]
fn the_checker_makes_each_component_once() {
    let lib = mr_parts::library();
    let n = lib.components.len();
    let before = components_made();
    let made = lib.made();
    assert_eq!(components_made() - before, n, "made once each");
    let before = components_made();
    for p in &made.parts {
        let c = &p.component;
        assert_eq!(meta::type_of(&lib, c).map(|t| t.0), made.type_name(p), "{}", p.name);
        assert_eq!(meta::meaning(&lib, c), p.meaning, "{}", p.name);
        let _ = check::references_of(&lib, c);
        let _ = check::reference_of(&lib, c);
        let _ = meta::refusal(&lib, p.name, c);
    }
    assert!(meta::refused(&lib).is_empty());
    assert_eq!(meta::meanings(&lib).len(), n);
    let again = components_made() - before;
    println!("{n} components: made {n} times, then {again} more while every one was asked about");
    assert_eq!(again, 0, "asking about every component made components again");
    // A copy, or the list changed, makes them anew.
    let mut copy = lib.clone();
    copy.components.pop();
    let before = components_made();
    assert_eq!(copy.made().parts.len(), n - 1);
    assert_eq!(components_made() - before, n - 1);
}
