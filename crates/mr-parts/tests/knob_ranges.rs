//! Knob ranges by what declares them (components, the types' input nodes, an edge's timing, gates,
//! the options, worlds): no declaration has two knobs of one name; every declared default lies in its knob's range; a
//! stepped knob states values on its steps (its default, its range's ends, its modes); a range
//! walked in ratio has both ends above 0; and a technique and a reference judging it that state a
//! knob of the same name state the same range, step and spacing (one declaration for both, never
//! two copies drifting apart). A camera of a view states no knob: what it shows is the view's to say.
use mr_core::{Component, InputKnob, KnobDecl, Meaning, Options, Parts, Port, Spacing, Stored, check, meta, model::declared_twice};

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
    assert!(faults(&KnobDecl { step: 0.25, ..log }).is_empty());
    assert_eq!(faults(&KnobDecl { range: Some((0.0, 64.0)), ..log }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: Some((-1.0, 64.0)), ..log }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: None, ..log }).len(), 1);
    let stepped = KnobDecl { step: 1.0, range: Some((1.0, 64.0)), spacing: Spacing::Linear, ..log };
    assert_eq!(faults(&KnobDecl { default: 2.5, ..stepped }).len(), 1);
    assert_eq!(faults(&KnobDecl { range: Some((0.5, 64.0)), ..stepped }).len(), 1);
}

/// Every knob declared by whatever declares one, with what: the components, the types' input
/// nodes (a type of members' and its members'), an asynchronous edge, a gate, the options, the worlds.
fn declared() -> Vec<(String, KnobDecl)> {
    fn of_type(port: &Port, out: &mut Vec<(String, KnobDecl)>) {
        out.extend(mr_core::input::declared(port).map(|k| (format!("edge type {}", port.category_name()), k.knob)));
        if let Some(parts) = port.parts.as_ref().filter(|p| p.members) {
            (0..parts.parts.len()).for_each(|k| of_type(&port.member(k), out));
        }
    }
    let lib = mr_parts::library();
    let mut out = vec![];
    for (name, c) in lib.components().iter().filter_map(|(n, _)| lib.component(n).map(|c| (*n, c))) {
        out.extend(c.knobs.iter().map(|k| (name.to_string(), *k)));
    }
    mr_core::input::stored_types(&lib).iter().for_each(|(_, port)| of_type(port, &mut out));
    of_type(&(mr_parts::worlds()[0].1.port)("world"), &mut out);
    let edge = mr_testing::structure("spine-async").edges.into_iter().find(|e| e.asynchronous).expect("an asynchronous edge");
    out.extend(edge.declared_knobs().iter().map(|k| ("an asynchronous edge".into(), *k)));
    out.extend(mr_core::gate::KNOBS.iter().map(|k| ("a gate".into(), *k)));
    out.extend(Options::KNOBS.iter().map(|o| ("the options".into(), o.knob)));
    out.extend(mr_parts::worlds().iter().flat_map(|(n, w)| w.settings.iter().map(move |k| (format!("world {n}"), *k))));
    out
}

/// No knob has a fault ([`faults`]), whoever declares it, and a range holds its default; the
/// numbers a world states for a small run lie on its settings' steps.
#[test]
fn every_knob_states_values_on_its_steps_and_a_walk_it_can_take() {
    let all = declared();
    for of in ["edge type camera data", "edge type world", "an asynchronous edge", "a gate", "the options", "world "] {
        assert!(all.iter().any(|(o, k)| o.starts_with(of) && k.range.is_some()), "{of}: no range declared");
    }
    let mut found: Vec<String> = all.iter().flat_map(|(of, k)| faults(k).into_iter().map(move |f| format!("{of}: {f}"))).collect();
    let outside = |k: &KnobDecl| k.range.is_some_and(|(low, high)| !(low < high && (low..=high).contains(&k.default)));
    found.extend(all.iter().filter(|(_, k)| outside(k)).map(|(of, k)| format!("{of}: knob {}: {} in {:?}", k.name, k.default, k.range)));
    for (name, w) in mr_parts::worlds() {
        let off = |(n, v): &&(&str, f64)| w.settings.iter().find(|k| k.name == *n).is_none_or(|k| k.rounded(*v) != *v);
        found.extend(w.small.iter().filter(off).map(|(n, v)| format!("world {name}: small at {n} {v}")));
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Two knobs of one name in one declaration are refused, naming it, whoever declares them; the
/// library and its worlds as they are have none.
#[test]
fn two_knobs_of_one_name_in_one_declaration_are_refused() {
    let k = |default| KnobDecl { name: "k", default, ..KnobDecl::NONE };
    let twice = |of: &str| format!("{of} declares two knobs named `k`: the second could never be set");
    assert_eq!(meta::refused(&mr_parts::library()), Vec::<String>::new());
    assert_eq!(mr_parts::refused_worlds(&mr_parts::worlds()), Vec::<String>::new());
    // The planted component first, so that its ports are the ones their types are read from.
    let refused = |change: &dyn Fn(&mut Component)| {
        let mut lib = mr_parts::library();
        let mut c = lib.component("pinhole_camera").expect("a camera");
        change(&mut c);
        lib.components_mut().insert(0, ("planted", mr_core::component_maker(move || c.clone())));
        meta::refused(&lib)
    };
    let said = refused(&|c| c.knobs = vec![k(0.0), k(1.0)]);
    assert!(said.contains(&twice("component `planted`")), "{said:#?}");
    // A stored type's own, and those a type of members states.
    const K: InputKnob = InputKnob {
        knob: KnobDecl { name: "k", ..KnobDecl::NONE },
        apply: |_, _, _| {},
        member: "",
        recompiles: false,
        widens: false,
    };
    let said = refused(&|c| {
        let p = c.inputs.iter_mut().find(|p| p.stored.is_some_and(|s| !s.input_knobs.is_empty())).expect("a view");
        p.stored = p.stored.map(|s| Stored { input_knobs: &[K, K], ..s });
    });
    assert!(said.contains(&twice("edge type `camera data`")), "{said:#?}");
    let said = refused(&|c| {
        let mut world = (mr_parts::worlds()[0].1.port)("world");
        world.parts = world.parts.map(|p| Parts { input_knobs: &[K, K], ..p });
        c.inputs.push(world);
    });
    assert!(said.contains(&twice("edge type `world`")), "{said:#?}");
    let (_, one) = mr_parts::worlds().swap_remove(0);
    let settings: &'static [KnobDecl] = Box::leak(Box::new([k(0.0), k(1.0)]));
    assert_eq!(mr_parts::refused_worlds(&[("planted", mr_parts::World { settings, ..one })]), [twice("world `planted`")]);
    // A gate's, an edge timing's and the options' lists are the core's own, held by the same rule.
    let options: Vec<KnobDecl> = Options::KNOBS.iter().map(|o| o.knob).collect();
    for (of, list) in [("a gate", mr_core::gate::KNOBS), ("the options", &options)] {
        assert_eq!(declared_twice(of, list), None);
        assert!(declared_twice(of, list.iter().chain(&list[..1])).is_some_and(|s| s.contains(list[0].name)), "{of}");
    }
}

#[test]
fn references_state_their_techniques_ranges() {
    let lib = mr_parts::library();
    let made: Vec<_> = lib.components().iter().filter_map(|(n, _)| lib.component(n).map(|c| (*n, c))).collect();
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
    assert!(compared > 0, "no knob shared with a reference");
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
