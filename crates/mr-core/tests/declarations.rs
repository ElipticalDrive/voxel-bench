//! Declarations state only what differs from their defaults: a component written from
//! `Component::new` with only its required fields equals the one written out in full, as do a
//! function, a knob, a node type and a stored form. A field of a metadata form with a default
//! may go unstated (the component is given the default); one without stays required, refused in
//! plain words when missing.
use std::sync::Arc;

use mr_core::{
    Access, Cases, Component, Domain, DynNode, EdgeOf, FnDecl, InputOf, KnobDecl, Library, Loss, Meaning, MetaField, MetaValue,
    NodeType, Out, OutputOf, Port, Read, Stored, Value, Write, known, known_maker, meta, node_maker,
};
use mr_core::structure::Structure;

fn maker() -> mr_core::MakeNode {
    node_maker(|_| -> Box<dyn DynNode> { panic!("not made in these tests") })
}

fn upload(_: &Value) -> Vec<u32> {
    vec![]
}

fn download(_: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(())
}

/// Every field of two components, the makers by identity, the known answers by what they give.
fn same(a: &Component, b: &Component) -> bool {
    let d = |c: &Component| {
        format!(
            "{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {}",
            c.doc,
            c.inputs,
            c.outputs,
            c.knobs,
            c.functions,
            c.code,
            c.meta,
            c.cases,
            c.loss,
            (c.known)().len()
        )
    };
    d(a) == d(b) && Arc::ptr_eq(&a.new, &b.new)
}

#[test]
fn a_declaration_of_only_the_required_fields_equals_the_one_written_in_full() {
    let new = maker();
    let short = Component {
        outputs: vec![Port::of::<u32>("out")],
        knobs: vec![KnobDecl { name: "k", default: Some(1.0), ..Default::default() }],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            ..FnDecl::new("give", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new("Gives a number.", new.clone())
    };
    let full = Component {
        doc: "Gives a number.",
        is: None,
        inputs: vec![],
        outputs: vec![Port::of::<u32>("out")],
        knobs: vec![KnobDecl { name: "k", default: Some(1.0), doc: "", ..KnobDecl::NONE }],
        functions: vec![FnDecl {
            name: "give",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: vec![],
            chooses: None,
            band: 1,
        }],
        new,
        code: vec![],
        meta: &[("is", "technique")],
        probes: None,
        known: known_maker(known::none),
        cases: Cases { covers: vec![], rank: None, keeps: vec![], own: vec![] },
        loss: Loss::None,
        settles: None,
    };
    assert!(same(&short, &full));
    let read = Read::Input { input: 0, how: Access::AtOwn };
    let f = FnDecl { reads: vec![read], ..FnDecl::new("f", Domain::Once) };
    let g = FnDecl { name: "f", domain: Domain::Once, reads: vec![read], writes: vec![], pure: true, apis: vec![], chooses: None, band: 1 };
    assert_eq!(format!("{f:?}"), format!("{g:?}"));
    let t = NodeType { doc: "A type.", form: &[MetaField::IS_COMPARED], ..Default::default() };
    let u = NodeType { doc: "A type.", is: None, inputs: vec![], same: vec![], of: vec![], before: vec![], outputs: vec![], checked_by: vec![], cases: vec![], form: &[MetaField::IS_COMPARED] };
    assert_eq!(format!("{t:?}"), format!("{u:?}"));
    let s = Stored { fields: &[], ..Stored::new(2, upload, download) };
    let full = Stored { words: 2, types: &[], shared: None, upload, download, held: 0, measure: None, fields: &[], input_knobs: &[], form: None, combine: None };
    assert_eq!(format!("{s:?}"), format!("{full:?}"));
}

/// The identity of the node type a test's library declares, one to a library.
fn number() -> Option<std::any::TypeId> {
    Some(std::any::TypeId::of::<u32>())
}

/// A type of components giving a number, its form `is` and a field `subtype` defaulting to
/// `plain`.
fn typed() -> NodeType {
    const SUBTYPE: MetaField = MetaField {
        name: "subtype",
        doc: "Which kind of number it gives.",
        values: &[MetaValue { name: "plain", meaning: None }, MetaValue { name: "odd", meaning: None }],
        default: Some("plain"),
        subtype: false,
    };
    NodeType { doc: "Gives a number.", is: number(), outputs: vec![OutputOf::new("out", EdgeOf::of::<u32>())], form: &[MetaField::IS_COMPARED, SUBTYPE], ..Default::default() }
}

fn stating(meta: &'static [(&'static str, &'static str)]) -> Component {
    let give = FnDecl { writes: vec![Write::Output { port: 0, how: Out::One }], ..FnDecl::new("give", Domain::Once) };
    Component { is: number(), outputs: vec![Port::of::<u32>("out")], functions: vec![give], meta, ..Component::new("Gives a number.", maker()) }
}

#[test]
fn a_metadata_field_with_a_default_may_go_unstated() {
    let t = typed();
    assert_eq!(meta::fit(&t, &[("is", "technique")]), Ok(Some(Meaning::Compared)));
    assert_eq!(meta::fit(&t, &[("is", "technique")]), meta::fit(&t, &[("is", "technique"), ("subtype", "plain")]));
    assert_eq!(meta::fit(&t, &[("is", "reference"), ("subtype", "odd")]), Ok(Some(Meaning::Reference)));
    let wrong = NodeType {
        form: &[MetaField { name: "subtype", values: &[MetaValue { name: "plain", meaning: None }], default: Some("odd"), ..MetaField::NONE }],
        ..typed()
    };
    assert_eq!(meta::fit(&wrong, &[]), Err("its type's field `subtype` defaults to `odd`, a value it does not allow (it allows: plain)".into()));
    let lib = Library::new(vec![("number", mr_core::component_maker(|| stating(&[("is", "technique")])))], vec![("number", typed)], vec![]);
    assert!(meta::refused(&lib).is_empty(), "{:?}", meta::refused(&lib));
    assert_eq!(meta::meaning(&lib, &lib.component("number").unwrap()), Some(Meaning::Compared));
}

#[test]
fn a_metadata_field_without_a_default_is_still_required() {
    let t = typed();
    assert_eq!(meta::fit(&t, &[("subtype", "odd")]), Err("it states no value of field `is`".into()));
    let lib = Library::new(vec![("number", mr_core::component_maker(|| stating(&[("subtype", "odd")])))], vec![("number", typed)], vec![]);
    assert_eq!(
        meta::refused(&lib),
        vec!["component `number`: its metadata does not fit the form of its node type `number`: it states no value of field `is`".to_string()]
    );
}

/// A subtype field lists no values and no default: any value a node states fits the form (the
/// values that exist are those its type's references state), and a form listing values or a
/// default of a subtype is refused.
#[test]
fn a_subtype_field_takes_any_value_and_lists_none() {
    const KIND: MetaField = MetaField { name: "kind", doc: "A subtype.", subtype: true, ..MetaField::NONE };
    let t = NodeType { form: &[MetaField::IS_COMPARED, KIND], ..typed() };
    assert_eq!(meta::fit(&t, &[("is", "technique"), ("kind", "anything")]), Ok(Some(Meaning::Compared)));
    assert_eq!(meta::fit(&t, &[("is", "technique")]), Err("it states no value of field `kind`".into()));
    let said = "its type's field `kind` is a subtype, whose values are those its references declare, yet it lists values or a default of its own";
    const LISTING: MetaField = MetaField { values: &[MetaValue { name: "a", meaning: None }], ..KIND };
    const DEFAULTING: MetaField = MetaField { default: Some("a"), ..KIND };
    for f in [LISTING, DEFAULTING] {
        let form: &'static [MetaField] = Box::leak(vec![MetaField::IS_COMPARED, f].into_boxed_slice());
        assert_eq!(meta::fit(&NodeType { form, ..typed() }, &[("is", "technique"), ("kind", "a")]), Err(said.into()));
    }
}

/// A knob's declared range reaches the library's component as declared, and is no clamp: a
/// value past either end is given as written.
#[test]
fn a_declared_range_reaches_the_library_and_clamps_nothing() {
    const RANGED: KnobDecl = KnobDecl { name: "k", default: Some(2.0), range: Some((1.0, 4.0)), ..KnobDecl::NONE };
    let lib = Library::new(
        vec![("number", mr_core::component_maker(|| Component { knobs: vec![RANGED, KnobDecl { name: "j", ..KnobDecl::NONE }], ..stating(&[]) }))],
        vec![("number", typed)],
        vec![],
    );
    let c = lib.component("number").unwrap();
    assert_eq!(c.knobs.iter().map(|k| k.range).collect::<Vec<_>>(), [Some((1.0, 4.0)), None]);
    for v in ["-3", "0.5", "9", "1000"] {
        let s = Structure::default();
        s.node("number").named("n").knob("k", v);
        let g = s.built_in(&lib).unwrap();
        assert_eq!(g.nodes[0].knobs, [("k".to_string(), v.parse().unwrap())]);
    }
}

/// A wrong fact of a function is refused where the component is listed, before anything compiles
/// it: of two functions writing one output, and of one reading an input there is not.
#[test]
fn a_wrong_function_fact_is_refused_when_the_part_is_listed() {
    let refused = |c: Component| {
        let made = c.clone();
        let lib = Library::new(vec![("number", mr_core::component_maker(move || made.clone()))], vec![("number", typed)], vec![]);
        assert_eq!(meta::refusal(&lib, "number", &c).into_iter().collect::<Vec<_>>(), meta::refused(&lib));
        meta::refused(&lib)
    };
    let right = stating(&[("is", "reference")]);
    assert_eq!(refused(right.clone()), Vec::<String>::new());
    let mut twice = right.clone();
    twice.functions.push(FnDecl { name: "again", ..right.functions[0].clone() });
    assert_eq!(refused(twice), ["component `number` declares itself wrongly: output `out` is written by 2 functions, not one"]);
    let mut reading = right;
    reading.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtAny }];
    assert_eq!(refused(reading), ["component `number` declares itself wrongly: `give` reads input 0, which does not exist"]);
}

/// A known answer expecting nothing of any output, or standing twice, is refused by its name:
/// either would count as an answer and prove nothing.
#[test]
fn a_known_answer_that_expects_nothing_or_stands_twice_is_refused() {
    let trust = |answers: &'static [(&'static str, Option<u32>)]| {
        let known = |&(name, out): &(&'static str, Option<u32>)| {
            let expect = vec![out.map(|v| known::Expect::Stored(Box::new(v)))];
            known::Known { name, at: vec![], frames: vec![known::Frame { inputs: vec![], expect }] }
        };
        let known = known_maker(move || answers.iter().map(known).collect());
        known::trust(&Component { known, ..stating(&[]) }).expect_err("refused")
    };
    let said = trust(&[("asks", Some(1)), ("empty", None)]);
    assert!(said == "empty expects nothing of any output", "{said}");
    let said = trust(&[("asks", Some(1)), ("asks", Some(1))]);
    assert!(said.starts_with("two known answers are `asks`"), "{said}");
}

/// A knob stating no default is 0 and warned of by its name and its component's, never refused;
/// one stating 0 is not; nor is a knob without a doc, warned of too.
#[test]
fn a_knob_stating_no_default_is_0_and_warned_of() {
    const STATED: KnobDecl = KnobDecl { name: "stated", default: Some(0.0), doc: "a number", ..KnobDecl::NONE };
    const UNSTATED: KnobDecl = KnobDecl { name: "unstated", default: None, ..STATED };
    const WORDLESS: KnobDecl = KnobDecl { name: "wordless", doc: "", ..STATED };
    let warned = |knobs: &'static [KnobDecl]| {
        let make = mr_core::component_maker(|| Component { knobs: knobs.to_vec(), ..stating(&[("is", "reference")]) });
        let lib = Library::new(vec![("number", make)], vec![("number", typed)], vec![]);
        assert_eq!(meta::refused(&lib), Vec::<String>::new());
        meta::warned(&lib)
    };
    assert_eq!((UNSTATED.default_value(), STATED.default_value()), (0.0, 0.0));
    assert_eq!(warned(&[STATED]), Vec::<String>::new());
    let said = ["component `number`: its knob `unstated` states no default, so it is 0", "component `number`: its knob `wordless` does not say what it does (`doc`)"];
    assert_eq!(warned(&[STATED, UNSTATED, WORDLESS]), said);
}

struct Idle;
impl mr_core::Backend for Idle {}

/// An API that fuses, as the scalar one does.
fn fusing() -> Vec<(&'static str, mr_core::ApiDecl)> {
    let facts = mr_core::ApiFacts { native: true, shader: false, allocates: true, fuses: true, ties: &[], repeats: &[], band: u32::MAX };
    let decl = mr_core::ApiDecl {
        facts,
        reaches: || vec![mr_core::Reach { device: "host", host: true }],
        open: mr_core::opener(|_| Ok(Box::new(Idle))),
        cache: mr_core::Cache::None("a test's"),
        forms: &[],
        combines: &[],
    };
    vec![("host", decl)]
}

/// A port of a type with parts, its scalar code `code`.
fn parted(code: &'static str) -> Port {
    fn variant(_: u32) -> Port {
        Port::of::<u32>("").category(mr_core::Category::new("tinted numbers", "A number, tinted where asked."))
    }
    let parts = mr_core::Parts {
        parts: &[mr_core::TypePart { name: "tint", doc: "a tint", needs: &[] }],
        variant: mr_core::variant(variant),
        stated: &[],
        members: false,
        input_knobs: &[],
    };
    Port { name: "out", ..variant(0) }.code("host", code).parts(parts)
}

fn tinted() -> NodeType {
    NodeType { doc: "Gives a tinted number.", is: number(), outputs: vec![OutputOf::new("out", EdgeOf::of::<u32>())], form: &[MetaField::IS_COMPARED], ..Default::default() }
}

/// A type with parts is refused, by name, where its scalar code states no `narrow` or no `to`: a
/// build narrows a value, or an element computed in place, to the parts its reader takes, and
/// without them the node would run unfused. An open type, having no element computed in place,
/// is asked for `narrow` alone.
#[test]
fn a_type_with_parts_without_narrow_or_to_is_refused_with_its_name() {
    let giving = |code: &'static str| Component { outputs: vec![parted(code)], ..stating(&[("is", "technique")]) };
    let lib = |code: &'static str| Library::new(vec![("tinted", mr_core::component_maker(move || giving(code)))], vec![("tinted", tinted)], fusing());
    let refused = meta::refused(&lib("m::{at}"));
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("`tinted numbers`") && refused[0].contains("`narrow`"), "{refused:?}");
    let element = meta::refused(&lib("m::{at, narrow}"));
    assert_eq!(element.len(), 1, "{element:?}");
    assert!(element[0].contains("`tinted numbers`") && element[0].contains("`to`"), "{element:?}");
    let open = meta::refused(&lib("m::{open}"));
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(open[0].contains("`tinted numbers`") && open[0].contains("`narrow`"), "{open:?}");
    for whole in ["m::{at, narrow, to}", "m::{open, narrow}"] {
        let none = meta::refused(&lib(whole));
        assert!(none.is_empty(), "{whole}: {none:?}");
    }
}

fn passing() -> NodeType {
    let of = EdgeOf::of::<u32>();
    NodeType { doc: "Passes a number.", is: number(), inputs: vec![InputOf::new("a", of)], outputs: vec![OutputOf::new("out", of)], form: &[MetaField::IS_COMPARED], ..Default::default() }
}

/// A component whose function `f` (`domain`, writing `out` as `how`) reads its input at its own
/// index, listing the fusing API; its code `code`, its ports' type's code `port`.
fn user(domain: Domain, how: Out, code: &'static str, port: &'static str) -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how }],
        apis: vec!["host"],
        ..FnDecl::new("f", domain)
    };
    Component {
        is: number(),
        inputs: vec![Port::of::<u32>("a").code("host", port).stored(Stored::new(1, upload, download))],
        outputs: vec![Port::of::<u32>("out").code("host", port)],
        functions: vec![f],
        code: vec![("host", code)],
        meta: &[("is", "technique")],
        ..Component::new("Passes a number.", maker())
    }
}

/// What a build of a fusing API needs of a function's code and of its ports' types is refused
/// where the declaration lacks it, naming the function and what is lacking: its element item
/// under some choice of its code, an open function reading at its own index, a function not
/// open writing open functions, an item of a port's type a use takes (`collect` here).
#[test]
fn a_function_whose_build_lacks_an_item_is_refused_naming_it() {
    static ONE: mr_core::Shape = mr_core::Shape::new(|_| [1, 1]);
    let grid = Domain::Grid(mr_core::Extent { input: 0, shape: &ONE });
    let lib = |c: Component| {
        let c = Arc::new(c);
        Library::new(vec![("user", mr_core::component_maker(move || (*c).clone()))], vec![("passing", passing)], fusing())
    };
    let fine = meta::refused(&lib(user(grid, Out::One, "m::{f}", "t::{at, collect}")));
    assert!(fine.is_empty(), "{fine:?}");
    let cases = [
        (user(grid, Out::One, "$if a.x\nm::{f}\n$end", "t::{at, collect}"), "element function `f`"),
        (user(Domain::Open, Out::Callable, "m::{f}", "t::{at, collect}"), "at its own index though open"),
        (user(grid, Out::Callable, "m::{f}", "t::{at, collect}"), "writes open functions to its output `out`"),
        (user(grid, Out::One, "m::{f}", "t::{at}"), "states no `collect`"),
    ];
    for (c, why) in cases {
        let refused = meta::refused(&lib(c));
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("function `f`") && refused[0].contains(why), "{why}: {refused:?}");
    }
}

/// Every function a build makes is held to what its build takes, over any domain: one calling
/// open functions once a frame lacking a use's item, one over items lacking the `len` of the
/// input it runs over, are refused naming the function and the item, as is one writing a whole
/// grid, which no build does; each stating them is not, nor one once a frame calling none (never built).
#[test]
fn every_domain_built_is_refused_lacking_what_its_build_takes() {
    let lib = |c: Component| {
        let c = Arc::new(c);
        Library::new(vec![("user", mr_core::component_maker(move || (*c).clone()))], vec![("passing", passing)], fusing())
    };
    let calling = |domain: Domain, port: &'static str| {
        let mut c = user(domain, Out::One, "m::{f}", port);
        c.functions[0].reads = vec![Read::Input { input: 0, how: Access::Calls }];
        c
    };
    let items = Domain::Items { input: 0 };
    static ONE: mr_core::Shape = mr_core::Shape::new(|_| [1, 1]);
    let mut whole = calling(Domain::Once, "t::{open, collect}");
    whole.functions[0].writes = vec![Write::Output { port: 0, how: Out::Whole(mr_core::Extent { input: 0, shape: &ONE }) }];
    let mut once = user(Domain::Once, Out::One, "m::{f}", "t::{at}");
    once.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtAny }];
    let cases = [
        (calling(Domain::Once, "t::{open}"), Some("states no `collect`")),
        (calling(Domain::Once, "t::{open, collect}"), None),
        (whole, Some("writes the whole grid of its output `out` by one call")),
        (calling(items, "t::{open, collect}"), Some("states no `len`")),
        (calling(items, "t::{open, len, collect}"), None),
        (once, None),
    ];
    for (c, why) in cases {
        let refused = meta::refused(&lib(c));
        match why {
            Some(why) => {
                assert_eq!(refused.len(), 1, "{why}: {refused:?}");
                assert!(refused[0].contains("function `f`") && refused[0].contains(why), "{why}: {refused:?}");
            }
            None => assert!(refused.is_empty(), "{refused:?}"),
        }
    }
}

/// Inputs a node type states to be of the same data are inputs of it, two at least, each in one
/// group: anything else is refused, naming the type and the input.
#[test]
fn inputs_of_the_same_data_are_two_or_more_the_type_has() {
    fn refused(same: &'static [&'static [&'static str]]) -> Vec<String> {
        static SAME: std::sync::Mutex<&'static [&'static [&'static str]]> = std::sync::Mutex::new(&[]);
        *SAME.lock().unwrap() = same;
        fn taking() -> NodeType {
            let same = SAME.lock().unwrap().iter().map(|g| g.to_vec()).collect();
            NodeType { inputs: vec![InputOf::new("a", EdgeOf::of::<u32>()), InputOf::new("b", EdgeOf::of::<u32>()).had_by_some()], same, of: vec![("out", vec!["a"])], ..typed() }
        }
        meta::refused(&Library::new(vec![], vec![("number", taking)], vec![]))
    }
    let said = |inputs: &str, why: &str| vec![format!("node type `number` states its inputs {inputs} to be of the same data{why}")];
    assert_eq!(refused(&[&["a", "b"]]), Vec::<String>::new());
    assert_eq!(refused(&[&["a"]]), said("`a`", ": that takes two inputs at least"));
    assert_eq!(refused(&[&["a", "c"]]), said("`a`, `c`", ", but it has no input `c`"));
    assert_eq!(refused(&[&["a", "a"]]), said("`a`, `a`", ", but names `a` twice: an input stands in one group, once"));
}

/// What an output's data comes from is stated of outputs and inputs the type has, each once, and
/// where a group of inputs of the same data asks it, at once or through another type, of every
/// type with several inputs: anything else is refused, naming the type and the output.
#[test]
fn what_an_outputs_data_comes_from_is_stated_where_it_is_asked() {
    type Stated = &'static [(&'static str, &'static [&'static str])];
    static OF: std::sync::Mutex<Stated> = std::sync::Mutex::new(&[]);
    fn port<T: 'static>(name: &'static str) -> InputOf {
        InputOf::new(name, EdgeOf::of::<T>())
    }
    // Two numbers into a wide one; the wide one, with a view, into what a group asks for.
    fn first() -> NodeType {
        let of = OF.lock().unwrap().iter().map(|(o, i)| (*o, i.to_vec())).collect();
        NodeType { inputs: vec![port::<u32>("a"), port::<u32>("b")], outputs: vec![OutputOf::new("wide", EdgeOf::of::<u64>())], of, ..typed() }
    }
    fn second() -> NodeType {
        let of = vec![("hit", vec!["wide"])];
        NodeType { is: Some(std::any::TypeId::of::<u8>()), inputs: vec![port::<u64>("wide"), port::<f32>("view")], outputs: vec![OutputOf::new("hit", EdgeOf::of::<i64>())], of, ..typed() }
    }
    fn asking() -> NodeType {
        NodeType { is: Some(std::any::TypeId::of::<u16>()), inputs: vec![port::<i64>("x"), port::<i64>("y")], outputs: vec![OutputOf::new("shown", EdgeOf::of::<f64>())], same: vec![vec!["x", "y"]], ..typed() }
    }
    let refused = |of: Stated, asked: bool| {
        *OF.lock().unwrap() = of;
        let mut types: Vec<(&'static str, mr_core::MakeNodeType)> = vec![("first", first), ("second", second)];
        types.extend(asked.then_some(("asking", asking as mr_core::MakeNodeType)));
        meta::refused(&Library::new(vec![], types, vec![]))
    };
    let unsaid = "node type `first` has several inputs and states not which of them the data of its output `wide` comes from, which inputs expected to be of the same data ask";
    assert_eq!(refused(&[], true), [unsaid]);
    assert_eq!(refused(&[], false), Vec::<String>::new(), "asked by nothing");
    assert_eq!(refused(&[("wide", &["a", "b"])], true), Vec::<String>::new());
    let said = |output: &str, why: &str| format!("node type `first` states what the data of its output `{output}` comes from{why}");
    assert_eq!(refused(&[("wide", &["a", "c"])], false), [said("wide", ", but it has no input `c`")]);
    assert_eq!(refused(&[("wide", &["a", "a"])], false), [said("wide", ", but names `a` twice")]);
    assert_eq!(refused(&[("narrow", &["a"])], false), [said("narrow", ", but it has no output `narrow`")]);
    assert_eq!(refused(&[("wide", &["a"]), ("wide", &["b"])], false), [said("wide", " twice")]);
}

/// An input a node type states to be another's value of the run before names another input of the
/// type, of its edge type and itself fed: anything else is refused, naming the type and both.
#[test]
fn a_value_of_the_run_before_is_of_another_input_of_its_type() {
    type Stated = &'static [(&'static str, &'static str)];
    fn refused(before: Stated) -> Vec<String> {
        static BEFORE: std::sync::Mutex<Stated> = std::sync::Mutex::new(&[]);
        *BEFORE.lock().unwrap() = before;
        fn taking() -> NodeType {
            let words = |name| InputOf::new(name, EdgeOf::of::<u32>());
            NodeType {
                inputs: vec![words("a"), words("b"), words("c"), words("d"), InputOf::new("x", EdgeOf::of::<f32>()), words("l").list()],
                same: vec![vec!["a", "d"]],
                of: vec![("out", vec!["a"])],
                before: BEFORE.lock().unwrap().to_vec(),
                ..typed()
            }
        }
        meta::refused(&Library::new(vec![], vec![("number", taking)], vec![]))
    }
    let said = |then: &str, now: &str, why: &str| format!("node type `number` states its input `{then}` to be the value of `{now}` of the run before{why}");
    assert_eq!(refused(&[("b", "a"), ("c", "a")]), Vec::<String>::new());
    assert_eq!(refused(&[("b", "e")]), [said("b", "e", ", but it has no input `e`")]);
    assert_eq!(refused(&[("e", "a")]), [said("e", "a", ", but it has no input `e`")]);
    assert_eq!(refused(&[("x", "a")]), [said("x", "a", ", but they are of edge types `f32` and `u32`")]);
    assert_eq!(refused(&[("l", "a")]), [said("l", "a", ", but `l` is a list, whose members have no values of before one by one")]);
    assert_eq!(refused(&[("b", "b")]), [said("b", "b", ": that is itself")]);
    assert_eq!(refused(&[("b", "a"), ("c", "b")]), [said("c", "b", ", but `b` is a value of the run before itself")]);
    assert_eq!(refused(&[("b", "a"), ("b", "c")]), [said("b", "c", ", but states what `b` is twice")]);
    assert_eq!(refused(&[("d", "b")]), [said("d", "b", ", and to be of the same data as others: it is of the data `b` is")]);
}
