//! Knob ranges by the library's metadata: every declared default lies in its knob's range, and
//! a technique and a reference judging it that state a knob of the same name state the same
//! range (one declaration for both, never two copies drifting apart).
use mr_core::{Meaning, check, meta};

#[test]
fn defaults_lie_in_their_ranges_and_references_state_their_techniques_ranges() {
    let lib = mr_parts::library();
    let made: Vec<_> = lib.components().iter().filter_map(|(n, _)| lib.component(n).map(|c| (*n, c))).collect();
    let mut ranged = 0;
    for (name, c) in &made {
        for k in c.knobs.iter() {
            let Some((low, high)) = k.range else { continue };
            ranged += 1;
            assert!(low < high, "{name}: knob {} has the range {low} to {high}", k.name);
            assert!((low..=high).contains(&k.default), "{name}: knob {}'s default {} lies outside {low} to {high}", k.name, k.default);
        }
    }
    let mut compared = 0;
    for (name, c) in made.iter().filter(|(_, c)| meta::meaning(&lib, c) != Some(Meaning::Reference)) {
        for r in check::references_of(&lib, c) {
            let rc = &made.iter().find(|m| m.0 == r).expect("a reference made").1;
            for k in &c.knobs {
                let Some(rk) = rc.knobs.iter().find(|rk| rk.name == k.name) else { continue };
                compared += 1;
                assert_eq!(k.range, rk.range, "{name} and its reference {r} state knob {}'s range apart", k.name);
            }
        }
    }
    assert!(ranged > 0 && compared > 0, "{ranged} ranges, {compared} knobs shared with a reference");
}
