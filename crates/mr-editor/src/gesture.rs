//! What the gestures of the canvas change, as edits: wires connected and moved, a component
//! changed, items copied and pasted; whether a wire fits a port. Each is one edit, so one step
//! to undo.
use mr_core::{BuiltStructure, structure::{EdgeSpec, End}};

use crate::{
    boundary::Change,
    command::{Command, Which},
    describe::Described,
    doc::{EdgeId, Edit, Item, Timing},
};

/// The end a wire not yet connected hangs on.
#[derive(Clone, Debug, PartialEq)]
pub enum Loose {
    /// An output, for an input to be found.
    From(End),
    /// An input, for an output to be found.
    Into(End),
}

/// What a drag of a wire holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    New(Loose),
    /// An end of an edge (`target`: that at the input).
    Edge { edge: EdgeId, target: bool },
    /// The end of what an output node shows, at its source.
    Shown { output: String },
}

/// A wire being dragged, to a point of the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub held: Held,
    pub to: [f32; 2],
}

/// Where a wire may be dropped.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Out(End),
    In(End),
    /// An output node's input.
    Shown(String),
}

/// `base`, or with the first number from 2 that makes it none of `taken`.
pub(crate) fn unique(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.into();
    }
    let stem = match base.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "" => base,
        stem => stem,
    };
    (2..).map(|n| format!("{stem}{n}")).find(|n| !taken(n)).expect("numbers do not end")
}

fn taken(graph: &BuiltStructure, name: &str) -> bool {
    let groups = || graph.groups.iter().any(|g| g.name == name);
    graph.nodes.iter().any(|n| n.id == name) || graph.inputs.iter().any(|i| i.name == name) || groups()
}

/// The id of a new node of `component`: its name's last word, a long one cut after the
/// consonants that follow its first vowels, made unique with a number.
pub fn new_id(graph: &BuiltStructure, component: &str) -> String {
    let word = component.rsplit('_').find(|w| !w.is_empty()).unwrap_or(component);
    let vowel = |c: char| "aeiou".contains(c);
    let short = if word.chars().count() > 5 {
        let first = word.find(vowel).unwrap_or(0);
        let after = word[first..].find(|c| !vowel(c)).map_or(word.len(), |k| first + k);
        let end = word[after..].find(vowel).map_or(word.len(), |k| after + k);
        &word[..end]
    } else {
        word
    };
    unique(short, |n| taken(graph, n))
}

/// The name of a new input node of a type: the type's last word in lower case.
pub(crate) fn new_input(graph: &BuiltStructure, ty: &str) -> String {
    let word = ty.split(|c: char| !c.is_alphanumeric() && c != '_').rfind(|w| !w.is_empty()).unwrap_or("input");
    unique(&word.to_lowercase(), |n| taken(graph, n))
}

/// The name of a new output node showing `from`.
pub(crate) fn new_output(graph: &BuiltStructure, from: &End) -> String {
    let base = if graph.inputs.iter().any(|i| i.name == from.node) { &from.node } else { &from.port };
    unique(base, |n| names_values(graph, n))
}

/// Whether an output node or an observed edge has the name.
pub(crate) fn names_values(graph: &BuiltStructure, name: &str) -> bool {
    graph.outputs.iter().any(|o| o.0 == name) || graph.edges.iter().any(|e| e.observe.as_deref() == Some(name))
}

/// Whether node `to` is fed by node `from` within the frame, or is it.
fn feeds(graph: &BuiltStructure, from: &str, to: &str) -> bool {
    let mut seen = vec![from];
    let mut k = 0;
    while k < seen.len() {
        if seen[k] == to {
            return true;
        }
        let next = graph.edges.iter().filter(|e| e.from.node == seen[k] && Timing::of(e) == Timing::InFrame);
        for e in next.map(|e| e.to.node.as_str()).collect::<Vec<_>>() {
            if !seen.contains(&e) {
                seen.push(e);
            }
        }
        k += 1;
    }
    false
}

fn edge<'a>(graph: &'a BuiltStructure, id: &EdgeId) -> Option<&'a EdgeSpec> {
    graph.edges.iter().find(|e| EdgeId::of(e) == *id)
}

/// `from` bound to `to`. An input already bound takes it instead (the edge's marks kept),
/// except a wire that closes a cycle: an iterated edge stands beside the first, so it is bound
/// beside it.
pub fn connect(graph: &BuiltStructure, id: EdgeId) -> Edit {
    let first = graph.edges.iter().find(|e| e.to == id.to && Timing::of(e) != Timing::Iterated);
    match first {
        Some(e) if EdgeId::of(e) != id && !feeds(graph, &id.to.node, &id.from.node) && edge(graph, &id).is_none() => Edit::Rebind { edge: EdgeId::of(e), to: id },
        _ => Edit::Bind(id),
    }
}

/// `id` moved to other ends, in place of what is bound there.
pub fn rewire(graph: &BuiltStructure, id: &EdgeId, to: EdgeId) -> Edit {
    let moved = Edit::Rebind { edge: id.clone(), to: to.clone() };
    let iterated = edge(graph, id).is_some_and(|e| e.iterated);
    let there = graph.edges.iter().find(|e| id.to != to.to && e.to == to.to && e.iterated == iterated);
    match there {
        Some(e) => Edit::Several(vec![Edit::Unbind(EdgeId::of(e)), moved]),
        None => moved,
    }
}

/// Whether what is held may be dropped at `target`, else why not. Where a type is not known
/// the compile decides.
pub fn fits(library: &Described, graph: &BuiltStructure, held: &Held, target: &Target) -> Result<(), String> {
    const OUTPUT: &str = "a wire goes from an output to an input: this is an output";
    const INPUT: &str = "a wire goes from an output to an input: this is an input";
    let bound = match held {
        Held::New(loose) => loose.clone(),
        Held::Edge { edge, target: true } => Loose::From(edge.from.clone()),
        Held::Edge { edge, target: false } => Loose::Into(edge.to.clone()),
        Held::Shown { .. } => {
            return match target {
                Target::Out(from) => handed_out(library, graph, from),
                _ => Err(INPUT.into()),
            };
        }
    };
    let types = |from: &End, to: &End| match (library.carried(graph, from, true), library.carried(graph, to, false)) {
        (Some(a), Some(b)) if a != b => Err(format!("carries {a}, takes {b}")),
        _ => Ok(()),
    };
    match (bound, target) {
        (Loose::From(from), Target::In(to)) => types(&from, to),
        (Loose::Into(to), Target::Out(from)) => types(from, &to),
        (Loose::From(_), Target::Shown(_)) if matches!(held, Held::Edge { .. }) => Err("the edge's end goes to a node's input; an output node takes a wire dragged from an output".into()),
        (Loose::From(from), Target::Shown(_)) => handed_out(library, graph, &from),
        (Loose::From(_), Target::Out(_)) => Err(OUTPUT.into()),
        (Loose::Into(_), _) => Err(INPUT.into()),
    }
}

/// Whether an output node can show `from`, else why not.
pub fn handed_out(library: &Described, graph: &BuiltStructure, from: &End) -> Result<(), String> {
    match library.stored(graph, from) {
        true => Ok(()),
        false => Err(format!("carries {}, open functions with no stored form to hand out", library.carried(graph, from, true).unwrap_or_default())),
    }
}

/// What dropping it there makes (`None`: nothing is changed).
pub fn dropped(graph: &BuiltStructure, held: &Held, target: &Target) -> Option<Edit> {
    let id = |from: &End, to: &End| EdgeId { from: from.clone(), to: to.clone() };
    let edit = match (held, target) {
        (Held::New(Loose::From(from)), Target::In(to)) => connect(graph, id(from, to)),
        (Held::New(Loose::Into(to)), Target::Out(from)) => connect(graph, id(from, to)),
        (Held::New(Loose::From(from)), Target::Shown(name)) => Edit::SetOutputFrom { name: name.clone(), from: from.clone() },
        (Held::Edge { edge, target: true }, Target::In(to)) => rewire(graph, edge, id(&edge.from, to)),
        (Held::Edge { edge, target: false }, Target::Out(from)) => rewire(graph, edge, id(from, &edge.to)),
        (Held::Shown { output }, Target::Out(from)) => Edit::SetOutputFrom { name: output.clone(), from: from.clone() },
        _ => return None,
    };
    let same = match &edit {
        Edit::Rebind { edge, to } => edge == to,
        Edit::Bind(id) => edge(graph, id).is_some(),
        Edit::SetOutputFrom { name, from } => graph.outputs.iter().any(|o| o.0 == *name && o.1 == *from),
        _ => false,
    };
    (!same).then_some(edit)
}

/// Node `id` of another component, and what it does not keep: the knobs the new one does not
/// declare, the edges at ports it has not by that name and edge type, but those into an optional
/// input of its node type it does without, which stand unread. They go first, so that a
/// source takes the component with nothing left that it lacks. An output node at such a port
/// stays, and says so.
pub fn change_component(library: &Described, graph: &BuiltStructure, id: &str, component: &str) -> (Edit, Vec<String>) {
    let mut edits = vec![];
    let mut said = vec![];
    if let (Some(about), Some(node)) = (library.component(component), graph.nodes.iter().find(|n| n.id == id)) {
        let was = library.component(&node.component);
        let ty = |list: &[crate::describe::PortAbout], port: &str| list.iter().find(|p| p.name == port).map(|p| p.ty.clone());
        let same = |of: fn(&crate::describe::About) -> &[crate::describe::PortAbout], e: &End| {
            let is = ty(of(about), &e.port);
            // Of a port not described, the name alone tells.
            let known = was.and_then(|w| ty(of(w), &e.port)).flatten();
            e.node != id || is.is_some_and(|is| known.is_none() || is.is_none() || is == known)
        };
        // Of another type a component does without nothing of what the one there takes.
        let of_type = was.is_some_and(|w| w.node_type.is_some() && w.node_type.map(|t| t.0) == about.node_type.map(|t| t.0));
        let unread = |e: &End| of_type && e.node == id && library.unread(component, &e.port).is_some();
        for e in graph.edges.iter().filter(|e| !(same(|a| &a.inputs, &e.to) || unread(&e.to)) || !same(|a| &a.outputs, &e.from)) {
            edits.push(Edit::Unbind(EdgeId::of(e)));
            said.push(format!("{id}: the edge `{}` was not kept: `{component}` has no port of that name and edge type", EdgeId::of(e)));
        }
        for (knob, value) in node.knobs.iter().filter(|k| !about.knobs.iter().any(|d| d.name == k.0)) {
            edits.push(Edit::SetKnob { id: id.into(), knob: knob.clone(), value: None });
            said.push(format!("{id}: its knob `{knob}={value}` was not kept: `{component}` declares none of that name"));
        }
    }
    edits.push(Edit::SetComponent { id: id.into(), component: component.into() });
    (Edit::Several(edits), said)
}

/// The nodes among `items`, the units they are in, the groups they alone give, the edges among them and the output nodes
/// among `items` showing one of them.
pub fn fragment(graph: &BuiltStructure, items: &[Item]) -> BuiltStructure {
    let has = |i: Item| items.contains(&i);
    let mut out = BuiltStructure {
        inputs: graph.inputs.iter().filter(|i| has(Item::Input(i.name.clone()))).cloned().collect(),
        nodes: graph.nodes.iter().filter(|n| has(Item::Node(n.id.clone()))).cloned().collect(),
        ..BuiltStructure::default()
    };
    // A group may be given another: until no more are.
    while let Some(g) = graph.groups.iter().find(|g| !taken(&out, &g.name) && g.members.iter().all(|(_, from)| taken(&out, &from.node))) {
        out.groups.push(g.clone());
    }
    let inside = |e: &End| taken(&out, &e.node);
    let edges = graph.edges.iter().filter(|e| inside(&e.from) && inside(&e.to)).cloned().collect();
    let outputs: Vec<_> = graph.outputs.iter().filter(|(n, e)| has(Item::Output(n.clone())) && inside(e)).cloned().collect();
    out.topology.units = graph.topology.units.iter().filter(|u| out.nodes.iter().any(|n| n.unit.as_ref() == Some(&u.name))).cloned().collect();
    (out.edges, out.outputs) = (edges, outputs);
    out
}

/// `more` put beside what `graph` has, what is named alike renamed with a number; the items it
/// then has there. A unit there already is used as it is.
pub fn paste(graph: &BuiltStructure, more: &BuiltStructure) -> (Edit, Vec<Item>) {
    let mut out = more.clone();
    out.topology.units.retain(|u| graph.topology.unit(&u.name).is_none());
    let mut renamed: Vec<(String, String)> = vec![];
    for name in more.inputs.iter().map(|i| &i.name).chain(more.nodes.iter().map(|n| &n.id)).chain(more.groups.iter().map(|g| &g.name)) {
        // Not one pasted beside it, renamed already or to come.
        let there = |n: &str| taken(graph, n) || renamed.iter().any(|r| r.1 == n) || n != name && taken(more, n);
        let to = unique(name, there);
        renamed.push((name.clone(), to));
    }
    let new = |name: &mut String| {
        if let Some((_, to)) = renamed.iter().find(|r| r.0 == *name) {
            name.clone_from(to);
        }
    };
    out.inputs.iter_mut().for_each(|i| new(&mut i.name));
    out.nodes.iter_mut().for_each(|n| new(&mut n.id));
    for g in &mut out.groups {
        new(&mut g.name);
        g.members.iter_mut().for_each(|(_, from)| new(&mut from.node));
    }
    let mut values: Vec<String> = vec![];
    let mut value = |name: &mut String| {
        *name = unique(name, |n| names_values(graph, n) || values.iter().any(|v| v == n));
        values.push(name.clone());
    };
    for e in &mut out.edges {
        new(&mut e.from.node);
        new(&mut e.to.node);
        e.observe.iter_mut().for_each(&mut value);
    }
    for (name, from) in &mut out.outputs {
        new(&mut from.node);
        value(name);
    }
    let items = out.inputs.iter().map(|i| Item::Input(i.name.clone()));
    let items = items.chain(out.nodes.iter().map(|n| Item::Node(n.id.clone())));
    let items = items.chain(out.outputs.iter().map(|o| Item::Output(o.0.clone()))).collect();
    (Edit::Insert(Box::new(out)), items)
}

/// An edge seen while it runs: the name it is observed under (one derived from its ends, where
/// it is not yet), and the command that takes (the editor's: observing is beyond the boundary).
pub fn observe(graph: &BuiltStructure, id: &EdgeId) -> Option<(String, Option<Command>)> {
    let e = edge(graph, id)?;
    if let Some(name) = &e.observe {
        return Some((name.clone(), None));
    }
    let from = match graph.inputs.iter().any(|i| i.name == e.from.node) {
        true => e.from.node.clone(),
        false => format!("{}_{}", e.from.node, e.from.port),
    };
    let name = unique(&format!("{from}_{}", e.to.node), |n| names_values(graph, n));
    let observe = Change::Observe { edge: id.clone(), name: Some(name.clone()) };
    Some((name, Some(Command::Around(Which::Shown, observe))))
}

/// What output `from` hands on, seen: by an output node it has, an edge of it, or a new output
/// node where it has neither; as [`observe`].
pub fn show(graph: &BuiltStructure, from: &End) -> (String, Option<Command>) {
    if let Some((name, _)) = graph.outputs.iter().find(|o| o.1 == *from) {
        return (name.clone(), None);
    }
    let mine = || graph.edges.iter().filter(|e| e.from == *from);
    let first = mine().find(|e| e.observe.is_some()).or_else(|| mine().next());
    first.and_then(|e| observe(graph, &EdgeId::of(e))).unwrap_or_else(|| {
        let name = new_output(graph, from);
        (name.clone(), Some(Command::Edit(Which::Shown, Edit::AddOutput { name, from: from.clone() })))
    })
}

/// The other ports of the edge's node (`target`: at its input) that it fits, as it would be there.
pub fn elsewhere(library: &Described, graph: &BuiltStructure, id: &EdgeId, target: bool) -> Vec<(String, EdgeId)> {
    let end = if target { &id.to } else { &id.from };
    let Some(about) = graph.nodes.iter().find(|n| n.id == end.node).and_then(|n| library.component(&n.component)) else { return vec![] };
    let Some(ty) = library.carried(graph, if target { &id.from } else { &id.to }, target) else { return vec![] };
    let ports = if target { &about.inputs } else { &about.outputs };
    let others = ports.iter().filter(|p| p.name != end.port && p.ty.as_ref() == Some(&ty));
    others
        .map(|p| {
            let to = End { node: end.node.clone(), port: p.name.clone() };
            let moved = if target { EdgeId { from: id.from.clone(), to } } else { EdgeId { from: to, to: id.to.clone() } };
            (p.name.clone(), moved)
        })
        .collect()
}
