//! The contract of every kind of thing the library, its worlds and its programs are made of: the
//! table, a [`Kind`] each, and the three tests that hold it (`mr_testing::kinds`). What a kind
//! promises stands here, or in the type declaring one; `scripts/contract.py KIND` prints it, and
//! `scripts/contract.py --unheld` what nothing holds. The planted faults are declarations of one
//! made-up node type, no part of the library.
use std::any::TypeId;

use mr_core::known::{self, Expect, Frame, Known};
use mr_core::{
    Access, ApiDecl, ApiFacts, Case, Combine, Component, Departs, Domain, DynNode, EdgeOf, Extent, FnDecl, InputOf, Io, KnobDecl,
    Library, Loss, MakeNodeType, Meaning, MetaField, Mode, Need, NodeType, Out, OutputOf, Port, Rank, Read, Region, Shape, Stored, Takes,
    Value, Write, component_maker, known_maker, meta, node_maker,
};
use mr_testing::kinds::{By::*, Held::*, Kind, Seen, Thing, When::*, astray, blind, broken, rule, says};

/// The table: every kind of the library, its worlds and its programs.
const KINDS: &[Kind] = &[COMPONENT, REFERENCE, KNOWN_ANSWER, KNOB];

#[test]
fn everything_keeps_its_kinds_contract() {
    let broken = broken(KINDS, &Seen::shipped());
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn every_holder_catches_its_planted_fault() {
    let blind = blind(KINDS);
    assert!(blind.is_empty(), "{blind:#?}");
}

#[test]
fn the_table_points_at_what_exists() {
    let astray = astray(KINDS);
    assert!(astray.is_empty(), "{astray:#?}");
}

/// What points at nothing is found: a type, a function, tests not there or not run, a rule, words of
/// the build, a promise said twice over or not at all, and a part named.
#[test]
fn a_table_pointing_at_nothing_is_found() {
    let part: &'static str = mr_parts::PARTS[0].name;
    let refusal = Refusal { when: Listed, by: "mr_core::meta::absent", ask: refused, planted: || passing(|_| {}), said: "" };
    let promises = vec![
        rule("Z999", Author, Review),
        says("a", Author, Type("mr_core::Component::absent")),
        says("b", Author, Test("binding::absent")),
        says("c", Author, Test("binding::wanted")),
        says("d", Author, Build("absent words")),
        says("e", Author, refusal),
        says("e", Author, Review),
        says("", Author, Review),
        says(part, Author, Review),
    ];
    let kind = Kind { name: "planted", ty: "mr_core::Absent", dir: "", made_of: &[], all: |_| vec![], promises: promises.leak() };
    let found = astray(std::slice::from_ref(&kind));
    let part = format!("names the part `{part}`");
    let wanted = [
        "no type `mr_core::Absent`", "no rule `Z999`", "a: no `mr_core::Component::absent`", "b: no test", "c: no test", "d: the build says no",
        "e: no `mr_core::meta::absent`", "e: promised twice", "is said by a rule or in words", &part,
    ];
    let missed: Vec<_> = wanted.iter().filter(|w| !found.iter().any(|f| f.contains(**w))).collect();
    assert!(missed.is_empty() && found.len() == wanted.len(), "{missed:?} of {found:#?}");
    assert_eq!(broken(&[kind], &passing(|_| {})), ["planted: nothing of the kind is found"]);
}

const COMPONENT: Kind = Kind {
    name: "component",
    ty: "mr_core::Component",
    dir: "components",
    made_of: &[],
    all: components,
    promises: &[
        says("its name is its directory's, in lower snake case", Author, Build("a name is lower snake case (it becomes a module)")),
        says("it states a node type the library declares", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "states no node type the library declares",
            planted: || passing(|c| c.is = Some(TypeId::of::<u8>())),
        }),
        rule("Q9e", Author, Refusal {
            when: Listed, by: "mr_core::meta::fit", ask: refused, said: "its metadata does not fit the form of its node type",
            planted: || passing(|c| c.meta = &[]),
        }),
        rule("Q8b", Author, Refusal {
            when: Listed, by: "mr_core::meta::port_misfit", ask: refused, said: "is none its type names",
            planted: || passing(|c| c.inputs[0].name = "other"),
        }),
        rule("Q8f", Author, Type("mr_core::Port::need")),
        rule("Q8g", Author, Refusal {
            when: Listed, by: "mr_core::meta::port_misfit", ask: refused, said: "which its type says every component having it needs",
            planted: || passing(|c| c.inputs[0].need = Need::Optional),
        }),
        rule("Q8c", Core, Test("input_kinds::an_edge_waits_for_a_component_having_its_input_of_either_kind")),
        rule("Q8h", Core, Test("input_kinds::an_output_no_reference_gives_is_compared_with_nothing_and_said")),
        rule("N1", Author, Type("mr_core::DynNode")),
        rule("N2a", Author, Review),
        rule("N3", Core, Type("mr_core::Io")),
        rule("N5a", Core, Test("added_parts::adding_parts_touches_only_their_files")),
        rule("N5b", Author, Test("binding::no_part_named_outside_itself")),
        rule("N6", Author, Type("mr_core::FnDecl")),
        rule("N6b", Author, Test("state_reads::every_component_of_the_library_declares_the_state_it_reads")),
        says("a function changes no state it does not declare it writes", Author, Test("references::a_function_changes_no_state_it_does_not_declare")),
        rule("N6w", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::check_declaration", ask: refused, said: "is written by 2 functions, not one",
            planted: || passing(|c| c.functions.push(FnDecl { name: "again", ..c.functions[0].clone() })),
        }),
        says("a function reads and writes ports there are", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::check_declaration", ask: refused, said: "reads input 5, which does not exist",
            planted: || passing(|c| c.functions[0].reads = vec![Read::Input { input: 5, how: Access::AtAny }]),
        }),
        says("a function over the items of an input reads it", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::check_declaration", ask: refused, said: "runs over the items of input 0 without reading it",
            planted: || passing(|c| (c.functions[0].domain, c.functions[0].reads) = (Domain::Items { input: 0 }, vec![])),
        }),
        rule("N7", Author, Type("mr_core::Out::Scatter")),
        rule("N7c", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::check_declaration", ask: refused, said: "which runs such a function several times per call",
            planted: || {
                const ONE: &Shape = &Shape::new(|_| [1, 1]);
                let scatter = Out::Scatter(Combine::Nearest, Extent { input: 0, shape: ONE });
                let writes = vec![Write::Output { port: 0, how: scatter }, Write::State];
                running(ApiFacts { repeats: &[Combine::Nearest], ..FACTS }, |c| c.functions[0].writes = writes)
            },
        }),
        rule("N7d", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::check_declaration", ask: refused, said: "runs once a run and has no index",
            planted: || passing(|c| c.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtOwn }]),
        }),
        rule("N6g", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::band", ask: refused, said: "which has no order of calls to band",
            planted: || passing(|c| c.functions[0].band = 2),
        }),
        rule("N6h", Author, Refusal {
            when: Listed, by: "mr_core::compile::nodes::band", ask: refused, said: "runs bands of at most",
            planted: || running(ApiFacts { band: 4, ..FACTS }, |c| (c.functions[0].domain, c.functions[0].band) = (Domain::Items { input: 0 }, 8)),
        }),
        says("an API it names is one of the library's", Author, Refusal {
            when: Listed, by: "mr_core::meta::api_misfit", ask: refused, said: "which the library lacks",
            planted: || passing(|c| c.functions[0].apis = vec![API]),
        }),
        says("an API it has code for is one a function of it lists to run in", Author, Refusal {
            when: Listed, by: "mr_core::meta::api_misfit", ask: refused, said: "which none of its functions lists to run in",
            planted: || running(FACTS, |c| (c.code, c.functions[0].apis) = (vec![(API, "")], vec![])),
        }),
        says("a function listing an API that is not native has code for it", Author, Refusal {
            when: Listed, by: "mr_core::meta::api_misfit", ask: refused, said: "it has no code for that API",
            planted: || running(ApiFacts { native: false, ..FACTS }, |_| {}),
        }),
        says("its code for an API that builds functions together states each built one by its name", Author, Refusal {
            when: Listed, by: "mr_core::meta::use_misfit", ask: refused, said: "its code states no element function `give`",
            planted: || running(ApiFacts { fuses: true, ..FACTS }, |c| {
                c.code = vec![(API, "fn other() {}")];
                c.functions[0].domain = Domain::Items { input: 0 };
                c.functions.push(FnDecl { writes: vec![], domain: Domain::Open, ..c.functions[0].clone() });
            }),
        }),
        says("its WGSL passes the lint", Author, Test("component::every_components_wgsl_passes_the_lint")),
        says("every top-level name of its WGSL is its own", Author, Test("component::every_top_level_name_of_a_components_wgsl_is_its_own")),
        says("a line of its code that chooses names what it declares", Author, Test("component::every_directive_of_a_components_code_names_what_it_declares")),
        says("its element function for the CPU takes its arguments in the order of its inputs", Author, Test("scalar_calls::every_scalar_function_takes_its_arguments_in_input_order")),
        rule("C13d", Author, Test("scalar_calls::a_dynamic_form_calls_the_element_functions_its_component_names")),
        says("it reaches for no file, environment, clock, network or device", Author, Test("binding::no_part_reaches_for_files_the_environment_the_clock_or_the_network")),
        rule("O1y", Author, Review),
        rule("A4a", Author, Review),
        rule("F7b", Author, Test("parts::a_part_read_with_a_feature_declares_it")),
        says("each feature it declares can be on", Author, Test("features::every_feature_declared_can_be_on")),
        says("a feature its code for an API lacks is refused there", Core, Test("features::a_feature_the_code_of_an_api_lacks_is_refused_there")),
        says("it stands in the place of any other of its node type, refused only for a reason", Author, Test("swaps::every_component_of_a_nodes_type_stands_in_its_place")),
        rule("Q7", Author, Test("references::every_technique_scores_against_its_reference")),
        rule("Q13", Author, Test("references::a_planted_region_is_respected")),
        says("a region taking a knob's value names a knob it declares", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "takes the value of knob `absent`, which it does not declare",
            planted: || passing(|c| {
                let region = Region { name: "near", ty: TypeId::of::<u32>, takes: Takes::Knob("absent"), test: |_, _| true };
                c.inputs[0] = c.inputs[0].clone().within(region, &[]);
            }),
        }),
        rule("Q11c", Author, Test("guard::rounding_beyond_its_stated_bound_is_said_and_fails_nothing")),
        rule("Q11w", Author, Refusal {
            when: Listed, by: "mr_core::Loss::misfit", ask: refused, said: "it declares no such knob",
            planted: || passing(|c| c.loss = Loss::RoundingAt(&[], &[(Departs::Knob("absent", 1.0), &[])])),
        }),
        rule("L5", Core, Test("failure::a_crash_in_any_node_leaves_the_program_running")),
    ],
};

const REFERENCE: Kind = Kind {
    name: "reference",
    ty: "mr_core::Meaning::Reference",
    dir: "",
    made_of: &["Cases", "Rank", "Case", "Keeps"],
    all: references,
    promises: &[
        rule("Q9a", Author, Review),
        says("it is written for clarity alone", Author, Review),
        rule("Q10", Core, Test("references::an_untrusted_reference_scores_nothing")),
        says("it passes its known answers", Author, Test("references::every_reference_passes_its_known_answers")),
        rule("Q10a", Author, Refusal {
            when: Checked, by: "mr_core::known::trust_reference", ask: untrusted, said: "1 known answer(s): a reference needs",
            planted: || answering(|_| {}, || vec![answer("one")]),
        }),
        rule("Q10b", Author, Refusal {
            when: Checked, by: "mr_core::known::trust_reference", ask: untrusted, said: "no known answer at it differs",
            planted: || answering(
                |c| {
                    c.knobs = vec![KnobDecl { name: "side", default: Some(0.0), modes: &[Mode { value: 0.0, name: "left" }, Mode { value: 1.0, name: "right" }], ..KnobDecl::NONE }];
                    c.cases.decides = vec![Case { knob: "side", any: None, made: &[] }];
                },
                || vec![answer("one"), answer("two")],
            ),
        }),
        says("a case it decides is a knob of it", Author, Refusal {
            when: Checked, by: "mr_core::known::trust_reference", ask: untrusted, said: "it decides case `side`, which is no knob of it",
            planted: || answering(|c| c.cases.decides = vec![Case { knob: "side", any: None, made: &[] }], || vec![answer("one"), answer("two")]),
        }),
        rule("Q15b", Author, Test("cases::a_case_stated_right_scores_all_and_wrong_lower_on_the_made_inputs_only")),
        says("every case it decides is met by what is made to check it", Author, Test("cases::every_decided_case_the_library_states_is_exercised")),
        rule("Q15c", Core, Test("cases::a_free_case_scores_equal_for_each_allowed_answer_and_is_named")),
        rule("Q15f", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "can be left free, and it declares no rank",
            planted: || passing(|c| c.cases.decides = vec![Case { knob: "side", any: Some(Mode { value: 2.0, name: "any" }), made: &[] }]),
        }),
        says("the knob its rank is given by is one it declares", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "its rank is knob `absent`, which it does not declare",
            planted: || passing(|c| {
                c.cases.decides = vec![Case { knob: "side", any: Some(Mode { value: 2.0, name: "any" }), made: &[] }];
                c.cases.rank = Some(Rank { knob: "absent", most: 2 });
            }),
        }),
        says("no other of its type judges the same components equally", Author, Refusal {
            when: Listed, by: "mr_core::meta::undecided", ask: refused, said: "nothing says which judges it",
            planted: || library(vec![passer(), stating("reference"), stating("reference")], passes, vec![]),
        }),
        says("it states the range of a knob its techniques state one of", Author, Test("knob_ranges::references_state_their_techniques_ranges")),
        rule("Q11d", Author, Test("truth::a_technique_is_held_to_the_contract_and_scored_against_the_truth")),
    ],
};

const KNOWN_ANSWER: Kind = Kind {
    name: "known answer",
    ty: "mr_core::known::Known",
    dir: "",
    made_of: &[],
    all: |seen| {
        let of = |p: &meta::Part| (p.component.known)().into_iter().map(|k| Thing::new(format!("{}: {}", p.name, k.name), k)).collect::<Vec<_>>();
        seen.library.made().parts.iter().flat_map(of).collect()
    },
    promises: &[
        says("it is worked by hand, never taken from what runs", Author, Review),
        says("it states each output's value, or questions its value answers", Author, Type("mr_core::known::Expect")),
        says("its component passes it", Author, Test("references::every_component_passes_the_known_answers_it_gives")),
        says("it expects something of some output", Author, Refusal {
            when: Checked, by: "mr_core::known::passed", ask: untrusted, said: "empty expects nothing of any output",
            planted: || answering(|_| {}, || vec![Known { frames: vec![Frame { inputs: vec![None], expect: vec![None] }], ..answer("empty") }]),
        }),
        says("no other of its component has its name and settings", Author, Refusal {
            when: Checked, by: "mr_core::known::passed", ask: untrusted, said: "two known answers are `one`",
            planted: || answering(|_| {}, || vec![answer("one"), answer("one")]),
        }),
        says("it sets knobs its component declares, to values they take", Author, Refusal {
            when: Checked, by: "mr_core::known::set", ask: untrusted, said: "the component declares no knob `absent`",
            planted: || answering(|_| {}, || vec![Known { at: vec![("absent", "1")], ..answer("one") }]),
        }),
        says("each frame of it gives every input and expects of every output", Author, Refusal {
            when: Checked, by: "mr_core::known::run_as_set", ask: untrusted, said: "0 inputs and 1 outputs given, the node has 1 and 1",
            planted: || answering(|_| {}, || vec![Known { frames: vec![Frame { inputs: vec![], ..frame() }], ..answer("one") }]),
        }),
    ],
};

const KNOB: Kind = Kind {
    name: "knob",
    ty: "mr_core::KnobDecl",
    dir: "",
    made_of: &["Mode", "Knobs", "Tested", "InputKnob"],
    all: |seen| {
        let of_worlds = seen.worlds.iter().map(|(name, w)| (format!("world `{name}`"), w.settings.to_vec()));
        let all = meta::knobs(&seen.library).into_iter().chain(of_worlds);
        all.flat_map(|(of, knobs)| knobs.into_iter().map(move |k| Thing::new(format!("{of}: {}", k.name), k))).collect()
    },
    promises: &[
        says("no other of the same thing has its name", Author, Refusal {
            when: Listed, by: "mr_core::model::declared_twice", ask: refused, said: "declares two knobs named `size`",
            planted: || passing(|c| c.knobs = vec![KnobDecl { name: "size", default: Some(0.0), ..KnobDecl::NONE }; 2]),
        }),
        rule("O1z", Author, Test("knob_ranges::every_knob_states_its_default_and_what_it_does")),
        rule("O1c", Core, Test("declarations::a_knob_stating_no_default_is_0_and_warned_of")),
        says("its default, its modes and the ends of its range stand on its steps", Author, Test("knob_ranges::every_knob_states_values_on_its_steps_and_a_walk_it_can_take")),
        rule("O1w", Core, Type("mr_core::model::as_read")),
        rule("O1x", Author, Review),
        rule("Q13c", Core, Test("declarations::a_declared_range_reaches_the_library_and_clamps_nothing")),
        rule("Q13b", Core, Test("references::every_technique_scores_against_its_reference")),
        rule("Q13g", Core, Test("references::one_feature_more_adds_one_check_and_no_reference")),
        rule("Q13e", Core, Test("guard::a_score_at_a_knobs_end_is_judged_by_its_stated_loss_alone")),
        // The records hold no score at the ends of a knob's range.
        rule("Q13h", Core, Untrue),
        says("set while the program runs, it shows as if compiled so", Core, Test("refed::a_knob_set_live_shows_as_compiled")),
        rule("F6n", Core, Test("recompiling::a_change_of_the_knob_leaves_stale_only_the_nodes_asking_it")),
    ],
};

fn components(seen: &Seen) -> Vec<Thing> {
    seen.library.made().parts.iter().map(|p| Thing::new(p.name, p.component.clone())).collect()
}

fn references(seen: &Seen) -> Vec<Thing> {
    let made = seen.library.made();
    let references = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Reference));
    references.map(|p| Thing::new(p.name, p.component.clone())).collect()
}

// How what is seen is refused: each as whoever calls the function refusing it hears it.

fn refused(seen: &Seen) -> Vec<String> {
    meta::refused(&seen.library)
}

fn untrusted(seen: &Seen) -> Vec<String> {
    seen.library.made().parts.iter().filter_map(|p| known::trust_reference(&p.component).err()).collect()
}

// The planted: components of a node type `passing` (a number in, a number out), sound but for the
// fault put in, in a library of their own.

/// The API the planted name, which only a library of [`running`] has.
const API: &str = "planted";
const FACTS: ApiFacts = ApiFacts { native: true, shader: false, allocates: true, fuses: false, ties: &[], repeats: &[], band: u32::MAX };

fn passes() -> NodeType {
    let number = EdgeOf::of::<u32>();
    NodeType {
        doc: "Passes a number.",
        is: Some(TypeId::of::<u32>()),
        inputs: vec![InputOf::new("a", number)],
        outputs: vec![OutputOf::new("out", number)],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// Its node gives 1, whatever it reads.
struct Gives;

impl DynNode for Gives {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, 1u32);
    }
}

fn passer() -> Component {
    let stored = Stored::new(1, |v: &Value| vec![*v.downcast_ref::<u32>().expect("a number")], |w: &[u32], _, _| Box::new(w[0]));
    let reads = vec![Read::Input { input: 0, how: Access::AtAny }];
    let give = FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], ..FnDecl::new("give", Domain::Once) };
    Component {
        is: passes().is,
        inputs: vec![Port::of::<u32>("a").stored(stored)],
        outputs: vec![Port::of::<u32>("out").stored(stored)],
        functions: vec![give],
        meta: &[("is", "technique")],
        ..Component::new("Passes a number.", node_maker(|_| Box::new(Gives)))
    }
}

fn stating(is: &'static str) -> Component {
    Component { meta: if is == "reference" { &[("is", "reference")] } else { &[("is", "technique")] }, ..passer() }
}

/// What is seen of `parts`, their node type `ty` and the APIs `apis` alone.
fn library(parts: Vec<Component>, ty: MakeNodeType, apis: Vec<(&'static str, ApiDecl)>) -> Seen {
    let parts = ["one", "two", "three"].into_iter().zip(parts).map(|(n, c)| (n, component_maker(move || c.clone()))).collect();
    Seen { library: Library::new(parts, vec![("passing", ty)], apis), worlds: vec![], structures: vec![] }
}

/// A component with `fault` put in.
fn passing(fault: impl FnOnce(&mut Component)) -> Seen {
    let mut c = passer();
    fault(&mut c);
    library(vec![c], passes, vec![])
}

/// One whose function runs in an API of `facts`, with `fault` put in.
fn running(facts: ApiFacts, fault: impl FnOnce(&mut Component)) -> Seen {
    let mut c = passer();
    c.functions[0].apis = vec![API];
    fault(&mut c);
    let open = mr_core::opener(|_| Err("never opened".into()));
    let api = ApiDecl { facts, reaches: Vec::new, open, cache: mr_core::Cache::None("never run"), forms: &[], combines: &[] };
    library(vec![c], passes, vec![(API, api)])
}

/// A reference with `fault` put in, giving the known answers `known`.
fn answering(fault: impl FnOnce(&mut Component), known: fn() -> Vec<Known>) -> Seen {
    let mut c = Component { known: known_maker(known), ..stating("reference") };
    fault(&mut c);
    library(vec![c], passes, vec![])
}

/// A known answer of [`passer`], which it passes.
fn answer(name: &'static str) -> Known {
    Known { name, at: vec![], frames: vec![frame()] }
}

fn frame() -> Frame {
    Frame { inputs: vec![known::given(1u32)], expect: vec![Some(Expect::stored(1u32))] }
}
