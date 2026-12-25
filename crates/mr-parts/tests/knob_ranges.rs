//! Knob ranges by the library's metadata: every declared default lies in its knob's range; a
//! stepped knob states values on its steps (its default, its range's ends, its modes); a range
//! walked in ratio has both ends above 0; and a technique and a reference judging it that state a
//! knob of the same name state the same range, step and spacing (one declaration for both, never
//! two copies drifting apart). A camera of a view states no knob: what it shows is the view's to say.
use mr_core::{KnobDecl, Meaning, Spacing, check, meta};

/// What is wrong with the declaration `k`: a default, an end or a mode off its steps, a step
/// below 0, a range walked in ratio with an end at or below 0 (or none to walk).
fn faults(k: &KnobDecl) -> Vec<String> {
    let mut out = vec![];
    let ends = k.range.map_or(vec![], |(low, high)| vec![low, high]);
    for v in [k.default].into_iter().chain(ends).chain(k.modes.iter().map(|m| m.value)) {
        if k.rounded(v) != v {
            out.push(format!("knob {}: {v} lies between its steps of {}", k.name, k.step));
        }
    }
    if k.step.is_nan() || k.step < 0.0 {
        out.push(format!("knob {}: a step of {}", k.name, k.step));
    }
    if k.spacing == Spacing::Logarithmic && !k.range.is_some_and(|(low, _)| low > 0.0) {
        out.push(format!("knob {} is walked in ratio over {:?}: both ends above 0 (else state it in stops)", k.name, k.range));
    }
    out
}

/// The faults are found in planted declarations: an end at or below 0 of a range walked in
/// ratio, none at all, a default or an end between steps; a knob of quarters walked in ratio
/// from 1/4 has none.
#[test]
fn a_planted_knob_off_its_steps_or_spacing_is_refused() {
    let log = KnobDecl { name: "k", default: 2.0, range: Some((0.25, 64.0)), spacing: Spacing::Logarithmic, ..KnobDecl::NONE };
    assert!(faults(&KnobDecl { step: 0.25, ..log.clone() }).is_empty());
    assert_eq!(faults(&KnobDecl { range: Some((0.0, 64.0)), ..log.clone() }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: Some((-1.0, 64.0)), ..log.clone() }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: None, ..log.clone() }).len(), 1);
    let stepped = KnobDecl { step: 1.0, range: Some((1.0, 64.0)), spacing: Spacing::Linear, ..log };
    assert_eq!(faults(&KnobDecl { default: 2.5, ..stepped.clone() }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: Some((0.5, 64.0)), ..stepped }).len(), 1);
}

/// No knob of the library has a fault ([`faults`]).
#[test]
fn every_knob_states_values_on_its_steps_and_a_walk_it_can_take() {
    let lib = mr_parts::library();
    let mut found = vec![];
    for (name, c) in lib.components().iter().filter_map(|(n, _)| lib.component(n).map(|c| (*n, c))) {
        found.extend(c.knobs.iter().flat_map(faults).map(|f| format!("{name}: {f}")));
    }
    assert!(found.is_empty(), "{found:#?}");
}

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
                assert_eq!((k.range, k.step, k.spacing), (rk.range, rk.step, rk.spacing), "{name} and its reference {r} state knob {}'s range apart", k.name);
            }
        }
    }
    assert!(ranged > 0 && compared > 0, "{ranged} ranges, {compared} knobs shared with a reference");
}

/// What a view shows is said by the view alone, so that it holds whatever camera reads it: no
/// component making a camera of its inputs (technique or reference) declares a knob.
#[test]
fn no_camera_of_a_view_declares_a_knob() {
    let lib = mr_parts::library();
    let camera = lib.component("pinhole_camera").expect("a camera").outputs[0].ty;
    let given = meta::meanings(&lib).into_iter().filter(|(_, c, m)| {
        matches!(m, Some(Meaning::Compared | Meaning::Reference)) && c.outputs.iter().any(|o| o.ty == camera)
    });
    let cameras: Vec<_> = given.map(|(n, c, _)| (n, c.knobs.iter().map(|k| k.name).collect::<Vec<_>>())).collect();
    assert!(cameras.len() > 1, "{cameras:?}");
    let stating: Vec<_> = cameras.iter().filter(|(_, knobs)| !knobs.is_empty()).collect();
    assert!(stating.is_empty(), "cameras stating knobs, the view's to say: {stating:?}");
}
