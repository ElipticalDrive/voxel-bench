//! The contract of every kind of thing the library, its worlds and its programs are made of: the
//! table, a [`Kind`] each, and the three tests that hold it (`mr_testing::kinds`). What a kind
//! promises stands here, or in the type declaring one; `scripts/contract.py KIND` prints it, and
//! `scripts/contract.py --unheld` what nothing holds. The planted faults are declarations of one
//! made-up node type, no part of the library.
use std::any::TypeId;

use mr_core::known::{self, Expect, Frame, Known};
use mr_core::{
    Access, ApiDecl, ApiFacts, Case, CheckedBy, Combine, Component, Covers, Departs, Domain, DynNode, EdgeOf, Extent, Feature, FnDecl,
    InputOf, Io, Keeps, KnobDecl, Library, Loss, MakeNodeType, Meaning, MetaField, MetaValue, Mode, Need, NodeType, Options, Out,
    OutputOf, Parts, Port, Program, Rank, Read, Region, Shape, Stored, Takes, TypePart, Value, Write, component_maker, guard,
    known_maker, meta, node_maker, variant,
};
use mr_parts::World;
use mr_testing::{gated, wired};
use mr_testing::kinds::{By::*, Held::*, Kind, Seen, Thing, When::*, astray, blind, broken, homeless, rule, says};

/// The table: every kind of the library, its worlds and its programs.
const KINDS: &[Kind] = &[
    LIBRARY, COMPONENT, REFERENCE, KNOWN_ANSWER, KNOB, EDGE_TYPE, GENERATOR, PROBE, NODE_TYPE, FEATURE, API, WORLD, OPTION, UNIT, PROGRAM,
    STRUCTURE, EDGE, GATE, RECORD,
];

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

/// Also that whatever the library's directories and the core's model hold is of one kind.
#[test]
fn the_table_points_at_what_exists() {
    let astray = [astray(KINDS), homeless(KINDS)].concat();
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

const LIBRARY: Kind = Kind {
    name: "library",
    ty: "mr_core::Library",
    dir: "",
    made_of: &[],
    all: |seen| vec![Thing::new("shipped", seen.library.clone())],
    promises: &[
        says("it is refused nothing, and every check of its components can be fed", Author, Walk {
            ask: |seen, _| {
                let all = [refused(seen), unfed(seen), refused_worlds(seen)].concat();
                kept(all.is_empty(), all.join("; "))
            },
            planted: || (passing(|c| c.meta = &[]), Thing::new("planted", ())),
        }),
        says("it warns of nothing", Author, Walk {
            ask: |seen, _| {
                let all = mr_parts::warned(&seen.library, &seen.worlds);
                kept(all.is_empty(), all.join("; "))
            },
            planted: || (passing(|c| c.knobs = vec![KnobDecl { name: "size", ..KnobDecl::NONE }]), Thing::new("planted", ())),
        }),
        rule("T4", Core, Test("binding::no_part_named_outside_itself")),
    ],
};

const COMPONENT: Kind = Kind {
    name: "component",
    ty: "mr_core::Component",
    dir: "components",
    made_of: &[
        "FnDecl", "Shape", "KnobShape", "Samplings", "StatedSteps", "DynNode", "AsAny", "Io", "NodeRef", "Group",
        "Declare", "InPort", "OutPort", "Func", "Choices", "AtRun", "No", "On", "Off",
    ],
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
            planted: || passing(|c| c.functions[0].apis = vec![PLANTED]),
        }),
        says("an API it has code for is one a function of it lists to run in", Author, Refusal {
            when: Listed, by: "mr_core::meta::api_misfit", ask: refused, said: "which none of its functions lists to run in",
            planted: || running(FACTS, |c| (c.code, c.functions[0].apis) = (vec![(PLANTED, "")], vec![])),
        }),
        says("a function listing an API that is not native has code for it", Author, Refusal {
            when: Listed, by: "mr_core::meta::api_misfit", ask: refused, said: "it has no code for that API",
            planted: || running(ApiFacts { native: false, ..FACTS }, |_| {}),
        }),
        says("its code for an API that builds functions together states each built one by its name", Author, Refusal {
            when: Listed, by: "mr_core::meta::use_misfit", ask: refused, said: "its code states no element function `give`",
            planted: || running(ApiFacts { fuses: true, ..FACTS }, |c| {
                c.code = vec![(PLANTED, "fn other() {}")];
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
        says("an input starting as another over a late edge names one of its type", Author, Refusal {
            when: Listed, by: "mr_core::meta::start_misfit", ask: refused, said: "starts as `absent`, which is no other input of its type",
            planted: || passing(|c| c.inputs[0].starts_as = Some("absent")),
        }),
        says("an output made to come nearer to an input's truth names one of its type", Author, Refusal {
            when: Listed, by: "mr_core::meta::towards_misfit", ask: refused, said: "comes nearer to the truth of `absent`, which is no input of its type",
            planted: || passing(|c| c.outputs[0].towards = Some("absent")),
        }),
        rule("Q11m", Author, Test("truth::an_effect_is_measured_against_the_truth_of_what_it_is_fed")),
        rule("L5", Core, Test("failure::a_crash_in_any_node_leaves_the_program_running")),
    ],
};

const REFERENCE: Kind = Kind {
    name: "reference",
    ty: "mr_core::Meaning::Reference",
    dir: "",
    made_of: &["Cases", "Rank", "Covers", "Keeps"],
    all: |seen| meaning(seen, Meaning::Reference),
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
                    c.knobs = vec![SIDE.knob()];
                    c.cases.covers = vec![Covers::of(SIDE)];
                },
                || vec![answer("one"), answer("two")],
            ),
        }),
        says("a case it covers is decided by a knob of it", Author, Refusal {
            when: Checked, by: "mr_core::known::trust_reference", ask: untrusted, said: "it covers case `side` by `side`, which is no knob of it",
            planted: || answering(|c| c.cases.covers = vec![Covers::of(SIDE)], || vec![answer("one"), answer("two")]),
        }),
        rule("Q15b", Author, Test("cases::a_case_stated_right_scores_all_and_wrong_lower_on_the_made_inputs_only")),
        says("every case it covers is met by what is made to check it", Author, Test("cases::every_decided_case_the_library_states_is_exercised")),
        rule("Q15g", Core, Test("references::a_case_answered_otherwise_than_stated_is_said_and_fails_nothing")),
        rule("Q15j", Core, Test("cases::a_case_not_covered_or_not_stated_marks_the_component_and_refuses_nothing")),
        rule("Q15c", Core, Test("cases::a_free_case_scores_equal_for_each_allowed_answer_and_is_named")),
        rule("Q15f", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "can be left free, and it declares no rank",
            planted: || sided(|c| c.cases.covers = vec![Covers::of(SIDE)]),
        }),
        says("the knob its rank is given by is one it declares", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "its rank is knob `absent`, which it does not declare",
            planted: || sided(|c| {
                c.cases.covers = vec![Covers::of(SIDE)];
                c.cases.rank = Some(Rank { knob: "absent", most: 2 });
            }),
        }),
        says("a case it covers is one its type describes, its knob giving that one's answers", Author, Refusal {
            when: Listed, by: "mr_core::meta::case_misfit", ask: refused, said: "it covers the corner case `side`, which its type does not describe",
            planted: || passing(|c| c.cases.covers = vec![Covers::of(SIDE)]),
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
        rule("Q13h", Core, Test("guard::a_score_at_a_knobs_end_is_recorded_with_the_knobs_value")),
        says("set while the program runs, it shows as if compiled so", Core, Test("refed::a_knob_set_live_shows_as_compiled")),
        rule("F6n", Core, Test("recompiling::a_change_of_the_knob_leaves_stale_only_the_nodes_asking_it")),
    ],
};

const EDGE_TYPE: Kind = Kind {
    name: "edge type",
    ty: "mr_core::Port",
    dir: "edges",
    made_of: &[
        "Category", "Kind", "Stored", "ApiType", "Element", "Form", "Combining", "Difference", "Field", "Empty",
        "TypeFn", "Region", "Within", "Cursor", "CursorValue", "Parts", "TypePart", "Follows", "Family",
        "ElementPart", "Members", "Set", "Laid", "Nil", "Has", "Not", "Valued", "Chosen",
    ],
    all: |seen| edge_types(seen).into_iter().map(|p| Thing::new(p.category_name(), p)).collect(),
    promises: &[
        rule("T8", Author, Review),
        rule("T9", Author, Review),
        rule("T3", Core, Test("added_parts::adding_parts_touches_only_their_files")),
        says("it has a name of its own, one to a Rust type", Author, Test("categories::every_port_type_declares_one_category_of_its_own")),
        says("it says what it is in one sentence", Author, Test("categories::every_port_type_says_what_it_is_in_a_sentence")),
        says("every port of it says the same of the type", Author, Walk {
            ask: |seen, t| {
                let p = t.of::<Port>();
                let said = |q: &Port| {
                    let splits: Vec<&str> = q.splittings.iter().map(|s| s.name()).collect();
                    let ways: Vec<&str> = q.ways().iter().map(|w| w.name()).collect();
                    let stored = q.stored.as_ref().map(|s| (s.words, s.types));
                    format!("{:?} {:?} {splits:?} {ways:?} {stored:?}", q.category, q.generators)
                };
                let made = seen.library.made();
                let other = made.parts.iter().find(|c| ports(c).any(|q| q.ty == p.ty && q.held == p.held && said(q) != said(p)));
                kept(other.is_none(), format!("a port of `{}` says otherwise", other.map_or("", |c| c.name)))
            },
            planted: || {
                let seen = passing(|c| c.outputs[0].generators = &["other"]);
                let first = edge_types(&seen).remove(0);
                (seen, Thing::new("number", first))
            },
        }),
        says("it lists a generator giving it", Author, Refusal {
            when: Listed, by: "mr_core::meta::unfed", ask: unfed, said: "which lists no generator giving it",
            planted: || passing(|_| {}),
        }),
        says("a name it lists is a generator of the library", Author, Refusal {
            when: Listed, by: "mr_core::meta::unfed", ask: unfed, said: "lists `absent`, which is no generator of the library",
            planted: || passing(|c| c.inputs[0].generators = &["absent"]),
        }),
        says("every word of its element is of a component it names", Author, Test("measures::every_stored_type_names_every_word_of_its_element")),
        says("a name of its WGSL at top level is declared once among all of them", Author, Test("component::every_top_level_wgsl_name_of_the_edge_types_and_the_prelude_is_declared_once")),
        says("the parts it has are 31 at most", Author, Refusal {
            when: Declared, by: "mr_core::Port::parts", ask: refused, said: "31 at most",
            planted: || {
                const MANY: &[TypePart] = &[TypePart { name: "part", doc: "", needs: &[] }; Parts::MOST + 1];
                let parts = Parts { parts: MANY, variant: variant(|_| Port::of::<u32>("")), stated: &[], members: false, input_knobs: &[] };
                passing(|c| c.inputs[0] = c.inputs[0].clone().parts(parts))
            },
        }),
        says("a part or an optional function a port names is one it states", Author, Refusal {
            when: Declared, by: "mr_core::Port::offers", ask: refused, said: "states no optional function",
            planted: || passing(|c| c.outputs[0] = c.outputs[0].clone().offers("absent")),
        }),
        says("a value written by a way it states and read back is that value, or within what the way states it loses", Author, Test("streams::every_way_of_every_type_gives_its_values_back")),
        says("having parts, it states how a value and an element are narrowed to some of them", Author, Test("declarations::a_type_with_parts_without_narrow_or_to_is_refused_with_its_name")),
        says("an optional function of it a component requires is given, or adapted from what is, else refused", Core, Test("optional::a_required_function_without_adapter_is_refused")),
        says("its empty value offers what it says one offers", Author, Test("optional::an_empty_value_offers_what_its_type_says")),
        rule("T11", Core, Test("joints::each_edge_type_travels_each_way_it_can_as_it_does_plainly")),
        rule("Q18d", Core, Test("joints::each_edge_type_travels_each_way_it_can_as_it_does_plainly")),
        rule("T11d", Author, Test("written_form::a_form_an_api_s_extension_lacks_is_refused")),
        says("a split it states gives its values back word for word", Author, Test("split_type::every_type_stating_a_split_gives_its_values_back_word_for_word")),
        rule("T20b", Core, Test("shares::each_algorithm_of_a_type_is_checked")),
        // An optional function in a file of its own is found by the build in the text of that file.
        says("an optional function it states for the CPU is one the build found by its declaration, not its text", Core, Nothing),
        says("some component's port carries it", Author, Nothing),
    ],
};

const GENERATOR: Kind = Kind {
    name: "generator",
    ty: "mr_core::Meaning::Generator",
    dir: "",
    made_of: &[],
    all: |seen| meaning(seen, Meaning::Generator),
    promises: &[
        rule("T11e", Author, Walk {
            ask: |seen, g| {
                let made = seen.library.made();
                let ports = made.parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs));
                let listed = ports.flat_map(|p| p.generators).any(|n| *n == g.name);
                let said = g.of::<Component>().doc.contains("for tests that");
                kept(listed != said, if listed { "a type lists it, and it says it is for tests alone" } else { "no type lists it, so no check is fed by it, and it does not say it is for tests alone" })
            },
            planted: || {
                let unlisted = Component { meta: &[("is", "generator")], ..passer() };
                (library(vec![unlisted.clone()], passes, vec![]), Thing::new("one", unlisted))
            },
        }),
        rule("Q11s", Author, Test("references::the_first_generator_of_each_type_gives_picked_cases_alone")),
        rule("L4c", Program, Refusal {
            when: Compiled, by: "mr_core::compile::program::no_generator", ask: uncompiled, said: "belongs outside the structure",
            planted: || {
                let mut seen = library(vec![Component { meta: &[("is", "generator")], ..passer() }], passes, vec![]);
                seen.structures = vec![("planted".into(), wired(&[("n", "one")], &[], |_| {}))];
                seen
            },
        }),
        says("what it gives in its stored form is the same on a GPU", Author, Test("references::a_generators_stored_output_is_the_same_on_the_gpu")),
    ],
};

const PROBE: Kind = Kind {
    name: "probe",
    ty: "mr_core::Meaning::Probe",
    dir: "",
    made_of: &[],
    all: |seen| meaning(seen, Meaning::Probe),
    promises: &[
        says("it states which input it probes", Author, Refusal {
            when: Listed, by: "mr_core::meta::misfit_in_type", ask: refused, said: "a probe stating no input it probes",
            planted: || library(vec![Component { meta: &[("is", "probe")], ..passer() }], || NodeType { form: &[MetaField::IS_PROBE], ..passes() }, vec![]),
        }),
        says("no other probes its edge type", Author, Refusal {
            when: Listed, by: "mr_core::meta::undecided", ask: refused, said: "both probe edge type",
            planted: || {
                let probe = || Component { meta: &[("is", "probe")], probes: Some(0), ..passer() };
                library(vec![probe(), probe()], || NodeType { form: &[MetaField::IS_PROBE], ..passes() }, vec![])
            },
        }),
    ],
};

const NODE_TYPE: Kind = Kind {
    name: "node type",
    ty: "mr_core::NodeType",
    dir: "nodes",
    made_of: &["MetaValue", "MetaField", "EdgeOf", "InputOf", "OutputOf", "CheckedBy", "Case"],
    all: |seen| seen.library.made().types.iter().map(|(n, t)| Thing::new(n, t.clone())).collect(),
    promises: &[
        says("it has an identity its components state it by", Author, Refusal {
            when: Listed, by: "mr_core::meta::refused", ask: refused, said: "has no identity",
            planted: || library(vec![], || NodeType { is: None, ..passes() }, vec![]),
        }),
        rule("Q9h", Author, Refusal {
            when: Listed, by: "mr_core::meta::refused", ask: refused, said: "are one type: a node type is declared in one place",
            planted: || {
                let mut seen = passing(|_| {});
                seen.library.types_mut().push(("again", passes));
                seen
            },
        }),
        says("only its components name it", Core, Test("binding::a_node_type_is_named_by_its_components_alone")),
        says("some component is of it", Author, Walk {
            ask: |seen, t| kept(!of_type(seen, t).is_empty(), "no component states it"),
            planted: || (library(vec![], passes, vec![]), Thing::new("passing", passes())),
        }),
        says("each input and output it names is one some component of it has", Author, Walk {
            ask: |seen, t| {
                let (all, ty) = (of_type(seen, t), t.of::<NodeType>());
                let had = |name: &str, side: fn(&Component) -> &Vec<Port>| all.iter().any(|c| side(c).iter().any(|p| p.name == name));
                let inputs = ty.inputs.iter().map(|i| i.name).filter(|n| !had(n, |c| &c.inputs));
                let lacking: Vec<&str> = inputs.chain(ty.outputs.iter().map(|o| o.name).filter(|n| !had(n, |c| &c.outputs))).collect();
                kept(lacking.is_empty(), format!("no component of it has {lacking:?}"))
            },
            planted: || (passing(|_| {}), Thing::new("passing", NodeType { outputs: vec![OutputOf::new("other", EdgeOf::of::<u32>())], ..passes() })),
        }),
        rule("Q9", Author, Test("references::a_technique_no_reference_covers_is_found_unless_stated_unchecked")),
        rule("Q9i", Author, Refusal {
            when: Listed, by: "mr_core::meta::offers_meaning", ask: refused, said: "offers no value carrying a meaning to the checks",
            planted: || library(vec![Component { meta: &[], ..passer() }], || NodeType { form: &[], ..passes() }, vec![]),
        }),
        rule("Q9j", Author, Refusal {
            when: Listed, by: "mr_core::meta::fit", ask: refused, said: "is a subtype, whose values are those its references declare",
            planted: || {
                const SUBTYPE: MetaField = MetaField { name: "sort", values: &[MetaValue { name: "odd", meaning: None }], subtype: true, ..MetaField::NONE };
                library(vec![passer()], || NodeType { form: &[MetaField::IS_COMPARED, SUBTYPE], ..passes() }, vec![])
            },
        }),
        says("a component of it is compared only with references of its subtype", Core, Test("references::a_technique_is_compared_only_with_references_of_its_subtype")),
        says("inputs it states to be of the same data are two or more it has", Author, Refusal {
            when: Listed, by: "mr_core::meta::same_misfit", ask: refused, said: "that takes two inputs at least",
            planted: || library(vec![], || NodeType { same: vec![vec!["a"]], ..passes() }, vec![]),
        }),
        says("what it states an output's data to come from are inputs it has", Core, Refusal {
            when: Listed, by: "mr_core::meta::of_misfit", ask: refused, said: "but it has no input `b`",
            planted: || library(vec![], || NodeType { of: vec![("out", vec!["b"])], ..passes() }, vec![]),
        }),
        says("one with several inputs states which an output's data comes from, where inputs of the same data ask", Core, Refusal {
            when: Listed, by: "mr_core::meta::of_unstated", ask: refused, said: "states not which of them the data of its output `out` comes from",
            planted: || {
                const TWO: fn() -> Vec<InputOf> = || ["a", "b"].map(|i| InputOf::new(i, EdgeOf::of::<u32>())).to_vec();
                library(vec![], || NodeType { inputs: TWO(), same: vec![vec!["a", "b"]], ..passes() }, vec![])
            },
        }),
        rule("Q15h", Author, Type("mr_core::NodeType::cases")),
        rule("Q15i", Author, Refusal {
            when: Listed, by: "mr_core::meta::case_misfit", ask: refused, said: "whose answers are `left`, `right`, `any`",
            planted: || sided(|c| c.cases.keeps = vec![Keeps { case: "side", mode: "up", apis: &[] }]),
        }),
        rule("Q14a", Author, Test("references::the_declared_checks_of_every_source_are_the_contracts_of_its_outputs")),
        rule("Q14b", Author, Refusal {
            when: Listed, by: "mr_core::meta::checks", ask: refused, said: "the library has no reference taking and giving that",
            planted: || {
                let source = || NodeType { inputs: vec![], checked_by: vec![CheckedBy { inputs: vec![EdgeOf::of::<u32>()], outputs: vec![] }], ..passes() };
                library(vec![], source, vec![])
            },
        }),
        says("a kind of thing added to it touches it and its components alone", Core, Test("cases::a_kind_added_to_one_type_touches_that_type_and_its_nodes_only")),
        rule("Q9k", Author, Review),
    ],
};

const FEATURE: Kind = Kind {
    name: "feature",
    ty: "mr_core::Feature",
    dir: "",
    made_of: &[],
    all: |seen| features(seen).into_iter().map(|f| Thing::new(f.name, f)).collect(),
    promises: &[
        says("it says what it is", Author, Walk {
            ask: |_, t| kept(!t.of::<Feature>().doc.trim().is_empty(), "it says nothing"),
            planted: || (passing(|_| {}), Thing::new("shine", feature(""))),
        }),
        says("whatever has it declares the same one", Author, Walk {
            ask: |seen, t| kept(features(seen).iter().filter(|f| f.name == t.name).count() < 2, "two are declared under its name"),
            planted: || {
                let seen = passing(|c| {
                    c.inputs[0].only_with = vec![feature("it shines")];
                    c.outputs[0].only_with = vec![feature("it glows")];
                });
                (seen, Thing::new("shine", feature("it shines")))
            },
        }),
        // All of them stand in one file of the library's crate.
        says("it is declared in a file of its own", Author, Untrue),
        rule("F8a", Core, Type("mr_core::of_system::OF_SYSTEM")),
    ],
};

const API: Kind = Kind {
    name: "API",
    ty: "mr_core::ApiDecl",
    dir: "apis",
    made_of: &[],
    all: |seen| seen.library.apis().iter().map(|(n, d)| Thing::new(n, d.clone())).collect(),
    promises: &[
        rule("D5a", Author, Type("mr_core::ApiFacts")),
        rule("D5b", Core, Test("binding::no_part_named_outside_itself")),
        says("its code is a shader only where it is text", Author, Walk {
            ask: |_, t| {
                let f = t.of::<ApiDecl>().facts;
                kept(!(f.shader && f.native), "it is native and states a shader")
            },
            planted: || {
                let seen = running(ApiFacts { shader: true, ..FACTS }, |_| {});
                let decl = seen.library.apis()[0].1.clone();
                (seen, Thing::new(PLANTED, decl))
            },
        }),
    ],
};

const WORLD: Kind = Kind {
    name: "world",
    ty: "mr_parts::World",
    dir: "worlds",
    made_of: &[],
    all: |seen| seen.worlds.iter().map(|(n, w)| Thing::new(n, w.clone())).collect(),
    promises: &[
        says("no two of its settings have one name", Author, Refusal {
            when: Listed, by: "mr_parts::refused_worlds", ask: refused_worlds, said: "declares two knobs named `size`",
            planted: || {
                const SIZE: KnobDecl = KnobDecl { name: "size", default: Some(0.0), ..KnobDecl::NONE };
                let mut seen = passing(|_| {});
                seen.worlds = mr_parts::worlds().into_iter().take(1).map(|(n, w)| (n, World { settings: &[SIZE, SIZE], ..w })).collect();
                seen
            },
        }),
        says("it feeds the same values each time, and something first", Author, Test("worlds::every_world_feeds_the_same_values_twice_and_something_first")),
        says("a program runs in it", Author, Test("worlds::every_world_runs_through_the_general_program")),
        rule("G8e", Program, Test("worlds::an_input_several_worlds_feed_is_refused_unless_one_is_chosen")),
    ],
};

const OPTION: Kind = Kind {
    name: "compile option",
    ty: "mr_core::compile::OptionDecl",
    dir: "",
    made_of: &[],
    all: |_| Options::KNOBS.iter().map(|o| Thing::new(o.knob.name, (o.get, o.put, o.knob))).collect(),
    promises: &[
        rule("C3a", Author, Type("mr_core::Options::KNOBS")),
        says("set to its default, or to an end of its range, it has that value", Author, Walk {
            ask: |_, t| {
                let (get, put, knob) = *t.of::<Setting>();
                let ends = knob.range.map(|(a, b)| [a, b]);
                std::iter::once(knob.default_value()).chain(ends.into_iter().flatten()).try_for_each(|v| {
                    let mut o = Options::default();
                    put(&mut o, v)?;
                    kept(get(&o) == v, format!("set to {v}, it is {}", get(&o)))
                })
            },
            planted: || {
                let deaf: Setting = (|_| 1.0, |_, _| Ok(()), KnobDecl::NONE);
                (passing(|_| {}), Thing::new("deaf", deaf))
            },
        }),
        rule("I6b", Core, Test("failure::a_time_limit_set_live_is_given_to_the_node_s_calls_alone")),
    ],
};

/// How an option is read and set, and its knob.
type Setting = (fn(&Options) -> f64, fn(&mut Options, f64) -> Result<(), String>, KnobDecl);

const UNIT: Kind = Kind {
    name: "unit",
    ty: "mr_core::UnitSpec",
    dir: "",
    made_of: &[],
    all: |seen| seen.structures.iter().flat_map(|(n, g)| g.topology.units.iter().map(move |u| Thing::new(format!("{n}: {}", u.name), u.clone()))).collect(),
    promises: &[
        rule("D21", Program, Test("topology::what_is_no_topology_is_refused_saying_why")),
        rule("D21a", Core, Test("topology::units_owning_more_cores_than_the_machine_has_are_said_so")),
        says("one on another GPU gives the same", Core, Test("topology::nodes_run_on_several_gpus")),
    ],
};

const PROGRAM: Kind = Kind {
    name: "program",
    ty: "mr_parts::Written",
    dir: "",
    made_of: &[],
    all: |_| mr_parts::programs().iter().map(|p| Thing::new(p.name, *p)).collect(),
    promises: &[
        rule("Q18f", Program, Test("programs::every_shipped_program_runs")),
        rule("R7c", Program, Test("programs::no_two_shipped_programs_stand_for_one_structure")),
        rule("R9a", Program, Type("mr_core::structure::RENDERER")),
        rule("R9b", Program, Type("mr_core::structure::Build")),
        says("it names a component only as a string, as its structure does", Program, Test("binding::a_program_names_components_only_as_a_structure_file_does")),
        says("every node of it is known by the place in its file that made it", Core, Test("programs::every_node_of_a_shipped_program_was_made_in_its_file")),
        says("a component of its own is defined once, under a name the library lacks", Program, Test("host::a_component_of_the_program_is_defined_once_under_a_name_the_library_lacks")),
    ],
};

const STRUCTURE: Kind = Kind {
    name: "structure",
    ty: "mr_core::BuiltStructure",
    dir: "",
    made_of: &[],
    all: |seen| seen.structures.iter().map(|(n, g)| Thing::new(n, g.clone())).collect(),
    promises: &[
        says("what no structure is is refused, saying why", Program, Test("programs::what_no_structure_is_is_refused")),
        says("a refusal says by a flag whether it is of what this machine lacks, never by its words", Core, Test("swaps::a_refusal_is_unreachable_or_unfit_by_its_flag_not_its_words")),
        says("each output of it supports what its view asks", Program, Test("features::every_shipped_structure_supports_per_output_what_its_views_request")),
    ],
};

const EDGE: Kind = Kind {
    name: "edge",
    ty: "mr_core::structure::EdgeSpec",
    dir: "",
    made_of: &[],
    all: |seen| seen.structures.iter().flat_map(|(n, g)| g.edges.iter().map(move |e| Thing::new(format!("{n}: {:?}", e.to), e.clone()))).collect(),
    promises: &[
        // Three flags, of which the first set counts.
        says("it is of one timing", Program, Nothing),
    ],
};

const GATE: Kind = Kind {
    name: "gate",
    ty: "mr_core::structure::GateSpec",
    dir: "",
    made_of: &[],
    all: |_| vec![Thing::new("a gate", gated(&[]))],
    promises: &[
        says("without latency or loss it changes nothing", Core, Test("gates::every_edge_gated_without_latency_gives_the_plain_frames")),
        rule("I2c", Core, Test("gates::a_lossy_gate_leaves_zeros_where_pieces_were_lost")),
        says("an edge of any type at any loss runs, or fails alone", Core, Test("gates::every_edge_at_loss_runs_or_fails_contained")),
        rule("I4a", Core, Test("gates::latency_is_added_to_every_frame_and_gates_add_up")),
        rule("I4b", Core, Test("gates::a_gated_asynchronous_edge_never_holds_the_frame")),
    ],
};

const RECORD: Kind = Kind {
    name: "record",
    ty: "mr_core::guard::Records",
    dir: "",
    made_of: &[],
    all: recorded,
    promises: &[
        says("it is of a component the library has", Author, Walk {
            ask: |seen, t| kept(seen.library.made().part(&t.name).is_some(), "the library has no such component"),
            planted: || (passing(|_| {}), Thing::new("absent", ())),
        }),
        says("it is a file per component", Core, Test("guard::a_record_is_a_file_per_component")),
        says("written and read, it is the same", Core, Test("guard::a_record_reads_back")),
        rule("Q3", Core, Type("mr_core::check::Ideal")),
        rule("Q4e", Core, Test("guard::a_planted_wrong_component_is_said_worse")),
        rule("Q4f", Core, Test("guard::a_recorded_key_no_longer_given_fails_until_recorded_anew")),
        says("a recorded component giving no score fails", Core, Test("guard::a_recorded_component_giving_no_score_fails")),
        rule("Q13u", Core, Test("guard::only_a_reference_against_itself_may_give_its_input_back")),
        says("an output of a type without a measure is compared by equality alone, and missing elements are counted", Core, Test("measures::unmeasured_is_equality_only_and_missing_is_counted")),
    ],
};

fn components(seen: &Seen) -> Vec<Thing> {
    seen.library.made().parts.iter().map(|p| Thing::new(p.name, p.component.clone())).collect()
}

/// A port of each edge type the components' ports carry, and of each its members are of.
fn edge_types(seen: &Seen) -> Vec<Port> {
    fn with_members(p: &Port, out: &mut Vec<Port>) {
        if out.iter().any(|q| q.ty == p.ty) {
            return;
        }
        out.push(p.clone());
        if let Some(parts) = p.parts.as_ref().filter(|q| q.members) {
            (0..parts.parts.len()).for_each(|k| with_members(&p.member(k), out));
        }
    }
    let mut out = vec![];
    seen.library.made().parts.iter().flat_map(ports).for_each(|p| with_members(p, &mut out));
    out
}

fn ports(p: &meta::Part) -> impl Iterator<Item = &Port> {
    p.component.inputs.iter().chain(&p.component.outputs)
}

/// Every feature a port declares, once for each way it is declared.
fn features(seen: &Seen) -> Vec<Feature> {
    let mut out: Vec<Feature> = vec![];
    for f in seen.library.made().parts.iter().flat_map(ports).flat_map(Port::features) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

fn meaning(seen: &Seen, what: Meaning) -> Vec<Thing> {
    let made = seen.library.made();
    made.parts.iter().filter(|p| p.meaning == Some(what)).map(|p| Thing::new(p.name, p.component.clone())).collect()
}

/// The node type `t` names, and the components of it.
fn of_type(seen: &Seen, t: &Thing) -> Vec<Component> {
    seen.library.made().of_type(&t.name).map(|p| p.component.clone()).collect()
}

/// `Ok` where `kept`, else `why`.
fn kept(kept: bool, why: impl ToString) -> Result<(), String> {
    kept.then_some(()).ok_or_else(|| why.to_string())
}

/// The components a record is kept of, by its file's name.
fn recorded(_: &Seen) -> Vec<Thing> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(guard::NODE_SCORES);
    let files = guard::files(&dir).expect("the records");
    files.iter().filter_map(|f| f.file_stem()?.to_str()).map(|n| Thing::new(n, ())).collect()
}

// How what is seen is refused: each as whoever calls the function refusing it hears it.

fn refused(seen: &Seen) -> Vec<String> {
    meta::refused(&seen.library)
}

fn unfed(seen: &Seen) -> Vec<String> {
    meta::unfed(&seen.library)
}

fn refused_worlds(seen: &Seen) -> Vec<String> {
    mr_parts::refused_worlds(&seen.worlds)
}

fn uncompiled(seen: &Seen) -> Vec<String> {
    let refused = seen.structures.iter().flat_map(|(_, g)| Program::refused(g, &seen.library, Options::default()));
    refused.map(|i| i.reason).collect()
}

fn untrusted(seen: &Seen) -> Vec<String> {
    seen.library.made().parts.iter().filter_map(|p| known::trust_reference(&p.component).err()).collect()
}

// The planted: components of a node type `passing` (a number in, a number out), sound but for the
// fault put in, in a library of their own.

/// The API the planted name, which only a library of [`running`] has.
const PLANTED: &str = "planted";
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

/// A feature of the planted, said to be `doc`.
const fn feature(doc: &'static str) -> Feature {
    Feature { name: "shine", doc, concerns: &[] }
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

/// A corner case of the planted.
const SIDE: Case = Case {
    name: "side",
    doc: "Which side.",
    answers: &[Mode { value: 0.0, name: "left" }, Mode { value: 1.0, name: "right" }],
    any: Some(Mode { value: 2.0, name: "any" }),
    made: &[],
};

/// A component of a type describing [`SIDE`], with `fault` put in.
fn sided(fault: impl FnOnce(&mut Component)) -> Seen {
    let mut c = passer();
    fault(&mut c);
    library(vec![c], || NodeType { cases: vec![SIDE], ..passes() }, vec![])
}

/// One whose function runs in an API of `facts`, with `fault` put in.
fn running(facts: ApiFacts, fault: impl FnOnce(&mut Component)) -> Seen {
    let mut c = passer();
    c.functions[0].apis = vec![PLANTED];
    fault(&mut c);
    let open = mr_core::opener(|_| Err("never opened".into()));
    let api = ApiDecl { facts, reaches: Vec::new, open, cache: mr_core::Cache::None("never run"), forms: &[], combines: &[] };
    library(vec![c], passes, vec![(PLANTED, api)])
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
