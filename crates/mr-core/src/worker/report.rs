//! The structure a worker's program built, as the worker reports it: its data as a
//! [`Structure`](crate::Structure) builds it, with the places of its calls. An internal report
//! between the two ends of a connection, no form for writing pipelines. The components the program
//! defines come with it as their declarations ([`Declared`]), their code staying there.
use std::io;

use super::{count, list, option, optional, strings_in, strings_out};
use crate::{
    Component, BuiltStructure, KnobDecl, Library, Machine, Mode, Need, Port, Spacing, UnitSpec,
    structure::{End, EdgeSpec, GateSpec, GroupSpec, InputSpec, NodeSpec},
    source::{Call, Place, Places},
    wire::{In, Out},
};

/// `structure` reported, or why it cannot be: it holds what only the system sets, which no
/// structure builds, each named, as it would be lost.
pub(super) fn built_out(m: Out, structure: &BuiltStructure) -> Result<Out, String> {
    // Every field named: one added is either reported below or the system's.
    let BuiltStructure { topology, inputs, nodes, groups, edges, outputs, without, held, asked, given, opened, stated, gated, refused, checked, unoffered, places } = structure;
    let set = [
        (!without.is_empty(), "the features its nodes are made without"),
        (!held.is_empty(), "the parts its values hold"),
        (!asked.is_empty(), "the parts asked of its outputs"),
        (given.is_some(), "the parts its inputs are given"),
        (!opened.is_empty(), "the open functions entering and leaving it"),
        (!stated.is_empty(), "what its generators state"),
        (!gated.is_empty(), "what its gates stand on"),
        (!refused.is_empty(), "the inputs refused of it"),
        (*checked, "that it is made for a check"),
        (!unoffered.is_empty(), "the functions its inputs are not offered"),
        (edges.iter().flat_map(|e| &e.gates).any(|g| g.holds.is_some()), "the inputs given a value held for them"),
        (inputs.iter().any(|i| !i.knobs.is_empty()), "the knobs its input nodes are handed as members"),
    ];
    let lost: Vec<&str> = set.iter().filter(|s| s.0).map(|s| s.1).collect();
    if !lost.is_empty() {
        return Err(format!("the structure holds what only the system sets, which would be lost: {}", lost.join(", ")));
    }
    let m = count(m, &topology.units, |m, u| {
        let UnitSpec { name, machine, devices, cores, driver, members, places } = u;
        let m = option(m.str(name), &machine.far(), |m, far| m.str(far));
        let m = option(strings_out(m, devices), cores, |m, c| m.u64(*c as u64));
        places_out(strings_out(option(m, driver, |m, d| m.str(d)), members), places)
    });
    let m = option(m, &topology.default, |m, d| m.str(d));
    let m = count(m, &topology.fallbacks, |m, f| places_out(m.str(&f.machine).str(&f.unit), &f.places));
    let m = count(m, inputs, |m, i| places_out(numbers_out(m.str(&i.name).str(&i.ty), &i.fields), &i.places));
    let m = count(m, nodes, |m, n| {
        let m = numbers_out(m.str(&n.id).str(&n.component), &n.knobs);
        let m = option(option(m, &n.unit, |m, u| m.str(u)), &n.api, |m, a| m.str(a));
        let m = option(option(strings_out(m, &n.on), &n.by, |m, b| m.str(b)), &n.of, |m, t| m.str(t));
        places_out(m, &n.places)
    });
    let m = count(m, groups, |m, g| {
        let m = count(m.str(&g.name).str(&g.ty), &g.members, |m, (name, end)| end_out(m.str(name), end));
        places_out(m, &g.places)
    });
    let m = count(m, edges, |m, e| {
        let m = end_out(end_out(m, &e.from), &e.to);
        let m = option(m, &e.fuse, |m, f| m.u32(*f as u32));
        let m = numbers_out(m.u32(e.iterated as u32).u32(e.late as u32).u32(e.asynchronous as u32), &e.knobs);
        let m = count(m, &e.gates, |m, g| places_out(numbers_out(m, &g.knobs), &g.places));
        places_out(option(m, &e.observe, |m, o| m.str(o)), &e.places)
    });
    let m = count(m, outputs, |m, (name, end)| end_out(m.str(name), end));
    Ok(places_out(m, places))
}

/// A structure reported ([`built_out`]).
pub(super) fn built_in(m: &mut In) -> io::Result<BuiltStructure> {
    let mut g = BuiltStructure::default();
    g.topology.units = list(m, |m| {
        let (name, machine) = (m.str()?, optional(m, |m| m.str())?.map_or(Machine::This, Machine::Far));
        let (devices, cores) = (strings_in(m)?, optional(m, |m| m.u64())?);
        let (driver, members) = (optional(m, |m| m.str())?, strings_in(m)?);
        let cores = cores.map(|c| c as usize);
        Ok(UnitSpec { name, machine, devices, cores, driver, members, places: places_in(m)? })
    })?;
    g.topology.default = optional(m, |m| m.str())?;
    g.topology.fallbacks = list(m, |m| Ok(crate::Fallback { machine: m.str()?, unit: m.str()?, places: places_in(m)? }))?;
    g.inputs = list(m, |m| {
        let (name, ty, fields) = (m.str()?, m.str()?, numbers_in(m)?);
        Ok(InputSpec { name, ty, fields, knobs: vec![], places: places_in(m)? })
    })?;
    g.nodes = list(m, |m| {
        let (id, component, knobs) = (m.str()?, m.str()?, numbers_in(m)?);
        let (unit, api) = (optional(m, |m| m.str())?, optional(m, |m| m.str())?);
        let (on, by, of) = (strings_in(m)?, optional(m, |m| m.str())?, optional(m, |m| m.str())?);
        Ok(NodeSpec { id, component, knobs, unit, api, on, by, of, places: places_in(m)? })
    })?;
    g.groups = list(m, |m| {
        let (name, ty) = (m.str()?, m.str()?);
        let members = list(m, |m| Ok((m.str()?, end_in(m)?)))?;
        Ok(GroupSpec { name, ty, members, places: places_in(m)? })
    })?;
    g.edges = list(m, |m| {
        let (from, to, fuse) = (end_in(m)?, end_in(m)?, optional(m, |m| m.u32().map(|f| f != 0))?);
        let (iterated, late, asynchronous) = (m.u32()? != 0, m.u32()? != 0, m.u32()? != 0);
        let knobs = numbers_in(m)?;
        let gates = list(m, |m| Ok(GateSpec { knobs: numbers_in(m)?, holds: None, places: places_in(m)? }))?;
        let observe = optional(m, |m| m.str())?;
        Ok(EdgeSpec { from, to, fuse, iterated, late, asynchronous, knobs, gates, observe, places: places_in(m)? })
    })?;
    g.outputs = list(m, |m| Ok((m.str()?, end_in(m)?)))?;
    g.places = places_in(m)?;
    Ok(g)
}

/// A component a worker's program defines, as the worker reports its declaration: what a caller
/// needs of it to show, feed and check the structure (its ports, knobs and metadata), not its
/// code, which runs in the worker only.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    /// Its name in the program.
    pub name: &'static str,
    /// What it is and does ([`Component::doc`]).
    pub doc: &'static str,
    /// The library's name of its node type ([`Component::is`](field@Component::is)), a type's
    /// identity being one process's own; none where it states none the library declares.
    pub node_type: Option<&'static str>,
    /// Its inputs, in order.
    pub inputs: Vec<DeclaredPort>,
    /// Its outputs, in order.
    pub outputs: Vec<DeclaredPort>,
    /// Its knobs, in order.
    pub knobs: Vec<KnobDecl>,
    /// What it is within its node type ([`Component::meta`]).
    pub meta: &'static [(&'static str, &'static str)],
}

/// A port of a [`Declared`] component: what is its own; what is its type's (how its values are
/// stored, split, and coded) is the caller's library's port of the type of that name.
#[derive(Clone, Debug, PartialEq)]
pub struct DeclaredPort {
    /// Its name on its component.
    pub name: &'static str,
    /// The name of the Rust type it carries ([`Port::ty_name`]).
    pub ty: &'static str,
    /// Whether it must be connected ([`Port::need`]).
    pub need: Need,
    /// Whether it takes an asynchronous edge ([`Port::asynchronous`]).
    pub asynchronous: bool,
    /// The input it starts as over a late edge ([`Port::starts_as`](field@Port::starts_as)).
    pub starts_as: Option<&'static str>,
    /// Whether it is a list ([`Port::list`](field@Port::list)).
    pub list: bool,
    /// The inputs whose features it carries ([`Port::carries`](field@Port::carries)).
    pub carries: Vec<&'static str>,
    /// The parts it gives on demand ([`Port::gives`]).
    pub gives: Vec<&'static str>,
}

/// A type no port of a caller's library carries: a port of a declared component carrying such a
/// type matches no port but one of the same name of type.
struct Unknown;

impl Declared {
    /// The declaration of the component `c` of `lib` named `name`.
    pub fn of(name: &str, c: &Component, lib: &Library) -> Declared {
        let port = |p: &Port| DeclaredPort {
            name: p.name,
            ty: p.ty_name,
            need: p.need,
            asynchronous: p.asynchronous,
            starts_as: p.starts_as,
            list: p.list,
            carries: p.carries.clone(),
            gives: p.gives.clone(),
        };
        Declared {
            name: crate::wire::kept(name),
            doc: c.doc,
            node_type: crate::meta::type_of(lib, c).map(|t| t.0),
            inputs: c.inputs.iter().map(port).collect(),
            outputs: c.outputs.iter().map(port).collect(),
            knobs: c.knobs.clone(),
            meta: c.meta,
        }
    }

    /// The component as `lib` can hold it: its ports those of `lib` of the same types (named
    /// and needed as declared), its nodes refused, for its code runs in the worker only.
    pub fn component(&self, lib: &Library) -> Component {
        let made = lib.made();
        let ports = made.parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs));
        let ports: Vec<&Port> = ports.collect();
        let port = |d: &DeclaredPort| {
            let like = ports.iter().find(|p| p.ty_name == d.ty).map(|p| (*p).clone());
            let like = like.unwrap_or_else(|| Port { ty_name: d.ty, ..Port::of::<Unknown>(d.name) });
            let (need, asynchronous) = (d.need, d.asynchronous);
            Port { name: d.name, need, asynchronous, starts_as: d.starts_as, list: d.list, carries: d.carries.clone(), gives: d.gives.clone(), within: vec![], only_with: vec![], reads: vec![], ..like }
        };
        let name = self.name;
        Component {
            is: made.types.iter().find(|(n, _)| Some(*n) == self.node_type).and_then(|(_, t)| t.is),
            inputs: self.inputs.iter().map(port).collect(),
            outputs: self.outputs.iter().map(port).collect(),
            knobs: self.knobs.clone(),
            meta: self.meta,
            ..Component::new(self.doc, crate::node_maker(move |_| panic!("component `{name}` runs in its program's worker only")))
        }
    }

    /// `lib` with `declared` added as [`Declared::component`]s.
    pub fn added(mut lib: Library, declared: &[Declared]) -> Library {
        let made: Vec<(&'static str, Component)> = declared.iter().map(|d| (d.name, d.component(&lib))).collect();
        let makers = made.into_iter().map(|(n, c)| (n, crate::component_maker(move || c.clone())));
        lib.components_mut().extend(makers);
        lib
    }
}

/// `items` kept as long as the process lives.
fn kept_slice<T>(items: Vec<T>) -> &'static [T] {
    Box::leak(items.into_boxed_slice())
}

fn need_out(m: Out, n: &Need) -> Out {
    match n {
        Need::Always => m.u32(0),
        Need::Optional => m.u32(1),
        Need::OneOf(group) => m.u32(2).str(group),
    }
}

fn need_in(m: &mut In) -> io::Result<Need> {
    Ok(match m.u32()? {
        0 => Need::Always,
        1 => Need::Optional,
        _ => Need::OneOf(m.name()?),
    })
}

fn names_out(m: Out, v: &[&'static str]) -> Out {
    count(m, v, |m, n| m.str(n))
}

fn names_in(m: &mut In) -> io::Result<Vec<&'static str>> {
    list(m, In::name)
}

/// The declaration `d` reported.
pub(super) fn declared_out(m: Out, d: &Declared) -> Out {
    let port = |m: Out, p: &DeclaredPort| {
        let m = need_out(m.str(p.name).str(p.ty), &p.need).u32(p.asynchronous as u32).u32(p.list as u32);
        let m = option(m, &p.starts_as, |m, s| m.str(s));
        names_out(names_out(m, &p.carries), &p.gives)
    };
    let m = count(count(option(m.str(d.name).str(d.doc), &d.node_type, |m, t| m.str(t)), &d.inputs, port), &d.outputs, port);
    let m = count(m, &d.knobs, |m, k| {
        let m = count(option(m.str(k.name), &k.default, |m, v| m.f64(*v)).str(k.doc), k.modes, |m, mode| m.f64(mode.value).str(mode.name));
        let m = option(m, &k.range, |m, (lo, hi)| m.f64(*lo).f64(*hi));
        m.f64(k.step).u32(u32::from(k.spacing == Spacing::Logarithmic))
    });
    count(m, d.meta, |m, (field, value)| m.str(field).str(value))
}

/// A declaration reported ([`declared_out`]).
pub(super) fn declared_in(m: &mut In) -> io::Result<Declared> {
    let port = |m: &mut In| {
        let (name, ty, need, asynchronous, list) = (m.name()?, m.name()?, need_in(m)?, m.u32()? != 0, m.u32()? != 0);
        let starts_as = optional(m, In::name)?;
        Ok(DeclaredPort { name, ty, need, asynchronous, starts_as, list, carries: names_in(m)?, gives: names_in(m)? })
    };
    let (name, doc, node_type) = (m.name()?, m.name()?, optional(m, In::name)?);
    let (inputs, outputs) = (list(m, port)?, list(m, port)?);
    let knobs = list(m, |m| {
        let (name, default, doc) = (m.name()?, optional(m, In::f64)?, m.name()?);
        let modes = kept_slice(list(m, |m| Ok(Mode { value: m.f64()?, name: m.name()? }))?);
        let range = optional(m, |m| Ok((m.f64()?, m.f64()?)))?;
        let step = m.f64()?;
        let spacing = if m.u32()? == 1 { Spacing::Logarithmic } else { Spacing::Linear };
        Ok(KnobDecl { name, default, doc, modes, range, step, spacing })
    })?;
    let meta = kept_slice(list(m, |m| Ok((m.name()?, m.name()?)))?);
    Ok(Declared { name, doc, node_type, inputs, outputs, knobs, meta })
}

fn numbers_out(m: Out, v: &[(String, f64)]) -> Out {
    count(m, v, |m, (n, x)| m.str(n).f64(*x))
}

fn numbers_in(m: &mut In) -> io::Result<Vec<(String, f64)>> {
    list(m, |m| Ok((m.str()?, m.f64()?)))
}

fn end_out(m: Out, e: &End) -> Out {
    m.str(&e.node).str(&e.port)
}

fn end_in(m: &mut In) -> io::Result<End> {
    Ok(End { node: m.str()?, port: m.str()? })
}

fn place_out(m: Out, p: &Place) -> Out {
    m.str(p.file).u32(p.line).u32(p.column)
}

fn place_in(m: &mut In) -> io::Result<Place> {
    Ok(Place { file: m.name()?, line: m.u32()?, column: m.u32()? })
}

fn places_out(m: Out, p: &Places) -> Out {
    let calls: Vec<_> = p.calls().collect();
    let number = |c: Call| Call::ALL.iter().position(|&a| a == c).expect("every call is numbered") as u32;
    count(option(m, &p.made, place_out), &calls, |m, (call, of, at)| place_out(m.u32(number(*call)).str(of), at))
}

fn places_in(m: &mut In) -> io::Result<Places> {
    let mut places = optional(m, place_in)?.map_or_else(Places::default, Places::made_at);
    for _ in 0..m.u64()? {
        let call = Call::ALL.get(m.u32()? as usize).copied();
        let call = call.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a call of no number"))?;
        let of = m.str()?;
        places.say(call, &of, place_in(m)?);
    }
    Ok(places)
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use super::*;
    use crate::{NodeType, Structure};

    /// A structure stating units, one of another machine and its fallback, a group of units, the default unit, an input node, a node of
    /// every call, a group, an edge of every mark and gate, and an output comes back equal,
    /// with the place of every call.
    #[test]
    fn a_structure_comes_back_with_its_places() {
        let s = Structure::default();
        let k = s.unit(&["dev"]).named("k").cores(2);
        let both = s.unit(&["dev", "dev1"]);
        s.unit(&["dev"]).named("away").on_machine("elsewhere");
        s.fallback("elsewhere", k);
        k.driven_by(both);
        let all = s.work_group(&[k, both]);
        s.default_unit(k);
        let view = s.input("some category").named("view").field("x", 1);
        let cam = s.node("some_camera").knob("tilt", 0.5).within(all).api("some_api").on(&["dev"]).by("some way").of("some category");
        let g = s.group("some members").member("a", view);
        cam.read("view", view).asynchronous().knob("latency", 2).observe("seen");
        cam.read("more", g).fuse().gate(crate::structure::Gate::default().knob("latency", 3));
        s.output(cam.out("out")).named("shown");
        let structure = s.built().unwrap();
        let sent = built_out(Out::new(), &structure).unwrap();
        let mut bytes = vec![];
        sent.send(&mut bytes).unwrap();
        let back = built_in(&mut In::receive(&mut bytes.as_slice()).unwrap()).unwrap();
        assert_eq!(back, structure);
        let all_places = |g: &BuiltStructure| {
            let mut p: Vec<&Places> = g.topology.units.iter().map(|u| &u.places).collect();
            p.extend(g.inputs.iter().map(|i| &i.places).chain(g.nodes.iter().map(|n| &n.places)));
            p.extend(g.groups.iter().map(|x| &x.places).chain(g.edges.iter().map(|e| &e.places)));
            p.extend(g.edges.iter().flat_map(|e| &e.gates).map(|x| &x.places));
            p.push(&g.places);
            p.extend(g.topology.fallbacks.iter().map(|f| &f.places));
            p.into_iter().map(|p| (p.made, p.calls().map(|(c, o, at)| (c, o.to_string(), at)).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        assert_eq!(all_places(&back), all_places(&structure));
        assert!(structure.nodes.iter().all(|n| n.places.made.is_some_and(|m| m.file.ends_with("report.rs"))));
    }

    /// A component's declaration comes back equal, and as a component of another library its
    /// ports are named, needed and typed as declared, and it is of the node type of that name
    /// there, whatever its identity.
    #[test]
    fn a_declaration_comes_back_and_is_held_by_another_library() {
        static MODES: [Mode; 2] = [Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }];
        let knob = KnobDecl {
            name: "k",
            default: Some(1.0),
            doc: "a knob",
            modes: &MODES,
            range: Some((1.0, 2.0)),
            step: 0.25,
            spacing: Spacing::Logarithmic,
        };
        let types = |make: crate::MakeNodeType| Library::new(vec![], vec![("numbers", make)], vec![]);
        let c = Component {
            is: Some(TypeId::of::<u32>()),
            inputs: vec![Port { need: Need::OneOf("either"), asynchronous: true, starts_as: Some("c"), ..Port::of::<u32>("a") }],
            outputs: vec![Port { carries: vec!["a"], ..Port::of::<f32>("b") }],
            // One stating no default is told from one stating 0.
            knobs: vec![knob, KnobDecl { name: "unstated", default: None, ..knob }, KnobDecl { name: "zero", default: Some(0.0), ..knob }],
            meta: &[("is", "technique")],
            ..Component::new("Gives b.", crate::node_maker(|_| unimplemented!()))
        };
        let declared = Declared::of("mine", &c, &types(|| NodeType { is: Some(TypeId::of::<u32>()), ..Default::default() }));
        let mut bytes = vec![];
        declared_out(Out::new(), &declared).send(&mut bytes).unwrap();
        let back = declared_in(&mut In::receive(&mut bytes.as_slice()).unwrap()).unwrap();
        assert_eq!(back, declared);
        let lib = Declared::added(types(|| NodeType { is: Some(TypeId::of::<f32>()), ..Default::default() }), &[back]);
        let held = lib.component("mine").unwrap();
        let ports = |c: &Component| c.inputs.iter().chain(&c.outputs).map(|p| (p.name, p.ty_name, p.need, p.asynchronous, p.starts_as, p.carries.clone())).collect::<Vec<_>>();
        assert_eq!(ports(&held), ports(&c));
        assert_eq!((declared.node_type, held.is), (Some("numbers"), Some(TypeId::of::<f32>())));
        assert_eq!((held.doc, held.knobs, held.meta), (c.doc, c.knobs, c.meta));
    }
}
