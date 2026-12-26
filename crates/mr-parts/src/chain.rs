//! The program's chain of post effects: library components run behind the structure, in the order
//! the user chose, each with its knobs and its place. The chain is the program's setting; no
//! structure holds it: [`appended`] gives a copy of the structure to run, the effects its nodes, so
//! what they read stays where it was made. Every effect's input that its output carries (the colour
//! it refines) takes the effect before's output, the first effect's that of the structure output
//! the chain refines: the one it names, or else the only output of that type (a reference's truth
//! of its output is no value of the chain); an input of the type its output gives, other than that
//! one, is its history, its own output of the frame before over a late edge (so the program holds
//! it, one per effect); every other input takes the value of its type among the structure's outputs
//! and the inputs feeding the output it refines (traced by the structure's edges), and where none
//! is of it the chain is refused, naming the type. Nothing depends on which effects these are.
//!
//! What an effect writes is in the form the view asks, as what the structure's nodes write is: it
//! reads what is made of the view, or the view.
//!
//! One step closes every chain, whatever it holds: a post effect like any, bringing the picture to
//! the size of the view the program hands in. The components that can stand there are found by what
//! they declare ([`closing`]): one of a node type stating the value refined to be of the same data as
//! a view, its output over the grid of another view. The first view is the one whose grid the
//! structure wrote the output over, followed back through its edges; every effect before the step
//! reads that one too, and no value over the grid of another. Where it is the view handed in, the
//! picture has its size already, and no node is added.
use mr_core::structure::{EdgeSpec, End, INPUT_PORT, NodeSpec};
use mr_core::{Component, BuiltStructure, Library, Port};

/// One post effect of a chain: a library component by its name, its knobs, and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub component: String,
    pub knobs: Vec<(String, f64)>,
    /// The unit it runs on, one of the structure's by name; `None`: that of the node writing the
    /// output the chain refines, where the effect has code there, else the default unit.
    pub place: Option<String>,
}

impl Effect {
    /// The component `component` at its knobs' defaults but `knobs`, its place not chosen.
    pub fn new(component: &str, knobs: &[(&str, f64)]) -> Effect {
        Effect { component: component.into(), knobs: knobs.iter().map(|(k, v)| (k.to_string(), *v)).collect(), place: None }
    }
}

/// The outputs of `structure`, by name, each with the name of its type (those of nothing `lib`
/// and the structure know left out).
pub fn outputs(structure: &BuiltStructure, lib: &Library) -> Vec<(String, String)> {
    let ty = |end: &End| {
        if let Some(n) = structure.nodes.iter().find(|n| n.id == end.node) {
            return lib.component(&n.component)?.outputs.iter().find(|o| o.name == end.port).map(|o| o.category_name());
        }
        let input = structure.inputs.iter().find(|i| i.name == end.node).map(|i| &i.ty);
        let whole = input.or_else(|| structure.groups.iter().find(|g| g.name == end.node).map(|g| &g.ty));
        whole.filter(|_| end.port == INPUT_PORT).cloned()
    };
    structure.outputs.iter().filter_map(|(name, end)| Some((name.clone(), ty(end)?))).collect()
}

/// What a component closing a chain declares ([`closes`]).
struct Closes {
    /// The type of the value it refines, and of the two views, by name.
    refines: String,
    view: String,
    /// Its input taking the view whose grid its output is over; its other is of the value refined.
    to: &'static str,
}

/// What `c` declares as a component closing a chain: its output carrying an input is over a grid
/// one of its inputs states, and its node type states the value carried to be of the same data as
/// another input of that input's type, not as that one. `None`: it closes none.
fn closes(lib: &Library, c: &Component) -> Option<Closes> {
    let out = carried(c)?;
    let refined = c.inputs.iter().find(|i| i.name == out.carries[0])?;
    let port = c.outputs.iter().position(|o| o.name == out.name)?;
    let to = &c.inputs[c.functions.iter().find_map(|f| f.grid_written(port))?.input()?];
    let (_, ty) = mr_core::meta::type_of(lib, c)?;
    let same = ty.same.iter().find(|g| g.contains(&refined.name) && !g.contains(&to.name))?;
    let viewed = c.inputs.iter().any(|i| i.name != refined.name && i.typed() == to.typed() && same.contains(&i.name));
    viewed.then(|| Closes { refines: refined.category_name(), view: to.category_name(), to: to.name })
}

/// The components of `lib` that can close a chain, references left out, by name; the first closes
/// one naming none.
pub fn closing(lib: &Library) -> Vec<&'static str> {
    let made = lib.made();
    let technique = |m: Option<mr_core::Meaning>| m == Some(mr_core::Meaning::Compared);
    made.parts.iter().filter(|p| technique(p.meaning) && closes(lib, &p.component).is_some()).map(|p| p.name).collect()
}

/// The value the grid of what `end` gives is stated by, and its type's name: that feeding the
/// input the writer states its grid from; of a writer stating none, that of the value its output
/// carries. `None`: no value states it.
fn stated_by(structure: &BuiltStructure, lib: &Library, end: &End) -> Option<(String, End)> {
    let (mut seen, mut todo) = (vec![], structure.sources(end));
    while let Some(end) = todo.pop() {
        if seen.contains(&end) {
            continue;
        }
        if let Some(node) = structure.nodes.iter().find(|n| n.id == end.node)
            && let Some(c) = lib.component(&node.component)
            && let Some(port) = c.outputs.iter().position(|o| o.name == end.port)
        {
            let fed = |input: &str| structure.edges.iter().find(|e| e.to.node == node.id && e.to.port == input).map(|e| structure.sources(&e.from));
            match c.functions.iter().find_map(|f| f.grid_written(port)) {
                Some(grid) => {
                    let input = &c.inputs[grid.input()?];
                    return Some((input.category_name(), fed(input.name)?.into_iter().next()?));
                }
                None => todo.extend(c.outputs[port].carries.iter().filter_map(|i| fed(i)).flatten()),
            }
        }
        seen.push(end);
    }
    None
}

/// The view an output over the grid of `view`, of type `ty`, is brought to: the input node of the
/// type that view is made of; `None` where the view is one handed in itself. Refused where it is
/// made of none, or of several.
fn brought_to(structure: &BuiltStructure, view: &End, ty: &str) -> Result<Option<End>, String> {
    let handed = |name: &String| structure.inputs.iter().any(|i| i.name == *name && i.ty == ty);
    if handed(&view.node) {
        return Ok(None);
    }
    let of: Vec<String> = reaching(structure, view.node.clone()).into_iter().filter(handed).collect();
    match &of[..] {
        [one] => Ok(Some(End { node: one.clone(), port: INPUT_PORT.into() })),
        [] => Err(format!("the view `{view}` is made of no `{ty}` handed in, whose size its picture could be brought to")),
        _ => Err(format!("the view `{view}` is made of several `{ty}` handed in ({}): which one's size its picture is brought to is not known", of.join(", "))),
    }
}

/// Which of `outputs` (name, type) a chain of `effects` refines: the one `named`, or else the only
/// one of the type its first effect refines; refused, saying why, where it holds no effect, the
/// one named is not among them or not of that type, or not one or several are of that type (named).
pub fn refined(effects: &[Effect], lib: &Library, outputs: &[(String, String)], named: Option<&str>) -> Result<usize, String> {
    let first = &effects.first().ok_or("the chain holds no effect")?.component;
    let c = lib.component(first).ok_or(format!("no component `{first}`"))?;
    let ty = carried(&c)
        .and_then(|out| c.inputs.iter().find(|i| i.name == out.carries[0]))
        .map(|i| i.category_name())
        .ok_or(format!("`{first}` gives no one output carrying an input"))?;
    if let Some(name) = named {
        let k = outputs.iter().position(|o| o.0 == name).ok_or(format!("the structure gives no output `{name}`"))?;
        return match &outputs[k].1 {
            t if *t == ty => Ok(k),
            t => Err(format!("its output `{name}` is a `{t}`, not the `{ty}` `{first}` refines")),
        };
    }
    let at: Vec<usize> = (0..outputs.len()).filter(|&k| outputs[k].1 == ty).collect();
    match at[..] {
        [k] => Ok(k),
        [] => Err(format!("no output of the structure is a `{ty}`, which `{first}` refines")),
        _ => {
            let names: Vec<String> = at.iter().map(|&k| format!("`{}`", outputs[k].0)).collect();
            Err(format!("several outputs of the structure are a `{ty}` ({}): name the one it refines", names.join(", ")))
        }
    }
}

/// The name of the output giving what output `name` gave before a chain refined it
/// ([`appended`]).
pub fn bare(name: &str) -> String {
    format!("{name} bare")
}

/// The nodes `effects` are in `structure` ([`appended`]), in order: the component's name and which
/// of its component it is in the chain, from 1, so one keeps its name as others come and go; none
/// a name the structure has.
pub fn names(structure: &BuiltStructure, effects: &[Effect]) -> Vec<String> {
    let of_it = structure.nodes.iter().map(|n| &n.id).chain(structure.inputs.iter().map(|i| &i.name));
    let taken: Vec<&String> = of_it.chain(structure.groups.iter().map(|g| &g.name)).collect();
    let occurrence = |k: usize| effects[..=k].iter().filter(|e| e.component == effects[k].component).count();
    (0..effects.len())
        .map(|k| {
            let mut name = format!("{}_{}", effects[k].component, occurrence(k));
            while taken.contains(&&name) {
                name.push('_');
            }
            name
        })
        .collect()
}

/// Whether component `c` has code for unit `unit` of `structure` (`None`: the default one, the
/// whole CPU where none is stated): of a work group, for each of its units.
fn has_code_on(structure: &BuiltStructure, lib: &Library, c: &Component, unit: Option<&str>) -> bool {
    let unit = unit.or(structure.topology.default.as_deref());
    let reached = |on: &dyn Fn(&mr_core::Reach) -> bool| lib.apis().iter().any(|(api, a)| (a.reaches)().iter().any(on) && lib.has_code(c, api));
    let Some(name) = unit else { return reached(&|r| r.host) };
    match structure.topology.unit(name) {
        Some(u) if u.is_group() => u.members.iter().all(|m| has_code_on(structure, lib, c, Some(m))),
        Some(u) => reached(&|r| u.devices.iter().any(|d| d == r.device)),
        None => false,
    }
}

/// The units of `structure` component `c` has code for, by name: those an effect of it may be
/// given.
pub fn places<'a>(structure: &'a BuiltStructure, lib: &Library, c: &Component) -> Vec<&'a str> {
    let units = structure.topology.units.iter().map(|u| u.name.as_str());
    units.filter(|u| has_code_on(structure, lib, c, Some(u))).collect()
}

/// The output a chain of no effects is for: of those of `closes`' type over a grid of another size
/// than the view's, the one `named`, or else the only one; `None` where there is none. Refused where
/// several are and none of them is named.
fn unsized_output(structure: &BuiltStructure, lib: &Library, given: &[(String, String)], closes: &Closes, named: Option<&str>) -> Result<Option<usize>, String> {
    let mut at = vec![];
    for (k, (name, _)) in given.iter().enumerate().filter(|(_, g)| g.1 == closes.refines) {
        let view = stated_by(structure, lib, end_of(structure, name)).filter(|v| v.0 == closes.view);
        if let Some((ty, view)) = view
            && brought_to(structure, &view, &ty)?.is_some()
        {
            at.push(k);
        }
    }
    let of_name = at.iter().copied().find(|&k| Some(given[k].0.as_str()) == named);
    match (of_name, &at[..]) {
        (None, [_, _, ..]) => {
            let names: Vec<String> = at.iter().map(|&k| format!("`{}`", given[k].0)).collect();
            Err(format!("several outputs of the structure are of another size than the view ({}): name the one brought to it", names.join(", ")))
        }
        (of_name, _) => Ok(of_name.or(at.first().copied())),
    }
}

/// Where output `name` of `structure`, which it has, comes from.
fn end_of<'a>(structure: &'a BuiltStructure, name: &str) -> &'a End {
    &structure.outputs.iter().find(|o| o.0 == name).expect("one of its outputs").1
}

/// `structure` with the chain of `effects` behind the output it refines ([`refined`]), closed by the
/// step `last` (`None`: the first [`closing`] component of `lib`, its knobs at their defaults): a
/// copy to run, the structure itself as it is. Each effect is a node ([`names`]) on the unit it is
/// given; the input its output carries reads the effect before's output, the first effect's the
/// output refined; an input of the type its output gives, other than that one, is its history, its
/// own output of the run before; an input of a view's type reads the view whose grid the output
/// refined is over; every other input reads the value of its type among the structure's outputs over
/// that grid (or over none) and the input nodes feeding the output refined. The closing step brings
/// the last effect's output from that view's size to that of the view handed in; it is no node where
/// the two are one view. The last output takes the name of the output refined, whose own value
/// follows as [`bare`]. No effects: the step alone, behind the output of another size than the view's;
/// the structure, where there is none. Refused where a component is not in `lib` or carries no input
/// to its output, where nothing or more than one value is of a type an effect needs, where an effect
/// has no code for its unit, and where no step can close it, each named.
pub fn appended(structure: &BuiltStructure, lib: &Library, effects: &[Effect], last: Option<&Effect>, refines: Option<&str>) -> Result<BuiltStructure, String> {
    let last = last.cloned().or_else(|| closing(lib).first().map(|n| Effect::new(n, &[])));
    let step = match &last {
        Some(e) => {
            let c = lib.component(&e.component).ok_or(format!("no component `{}`", e.component))?;
            Some(closes(lib, &c).ok_or(format!("`{}` brings no picture from one view's size to another's", e.component))?)
        }
        None => None,
    };
    let mut made = structure.clone();
    let given = outputs(structure, lib);
    let which = match (effects, &step) {
        ([], None) => None,
        ([], Some(step)) => unsized_output(structure, lib, &given, step, refines)?,
        _ => Some(refined(effects, lib, &given, refines)?),
    };
    let Some(which) = which else { return Ok(made) };
    let (name, mut ty) = given[which].clone();
    let (shown, kept) = (end_of(structure, &name).clone(), bare(&name));
    if given.iter().any(|g| g.0 == kept) {
        return Err(format!("the structure gives an output `{kept}`, which is what `{name}` gives before the chain"));
    }
    // The view whose grid an output is over, and the one the output refined is brought to.
    let view_of = |end: &End| stated_by(structure, lib, end).filter(|v| step.as_ref().is_some_and(|s| s.view == v.0));
    let view = view_of(&shown);
    let to = match &view {
        Some((ty, view)) => brought_to(structure, view, ty)?,
        None => None,
    };
    // What its effects may read besides the value refined, by type, each once.
    let mut values: Vec<(String, End)> = vec![];
    let over_it = |end: &End| view.is_none() || view_of(end).is_none_or(|v| Some(v) == view);
    let of_outputs = given.iter().map(|(name, ty)| (ty.clone(), end_of(structure, name).clone())).filter(|v| over_it(&v.1));
    let of_inputs = feeding(structure, &name).into_iter().filter_map(|n| {
        let i = structure.inputs.iter().find(|i| i.name == n)?;
        Some((i.ty.clone(), End { node: n, port: INPUT_PORT.into() }))
    });
    let is_view = |v: &(String, End)| view.as_ref().is_some_and(|w| w.0 == v.0);
    for value in of_outputs.chain(of_inputs).filter(|v| !is_view(v)).chain(view.clone()) {
        if !values.contains(&value) {
            values.push(value);
        }
    }
    let of_type = |effect: &Effect, ty: &str| {
        let at: Vec<&End> = values.iter().filter(|v| v.0 == ty).map(|v| &v.1).collect();
        match at[..] {
            [end] => Ok(end.clone()),
            [] => Err(format!("`{}` needs a `{ty}`, which nothing given is", effect.component)),
            _ => Err(format!("`{}` needs a `{ty}`, which several given values are", effect.component)),
        }
    };
    let writer = structure.sources(&shown).into_iter().find_map(|e| structure.nodes.iter().find(|n| n.id == e.node));
    let mut all = effects.to_vec();
    all.extend(last.filter(|_| to.is_some()));
    let mut end = shown.clone();
    for (k, (effect, id)) in all.iter().zip(names(structure, &all)).enumerate() {
        let c = lib.component(&effect.component).ok_or(format!("no component `{}`", effect.component))?;
        let out = carried(&c).ok_or(format!("`{}` gives no one output carrying an input", effect.component))?;
        // The view the closing step brings the picture to.
        let brought = |input: &str| to.as_ref().filter(|_| k == effects.len() && step.as_ref().is_some_and(|s| s.to == input));
        for input in &c.inputs {
            let wanted = input.category_name();
            let own = input.name != out.carries[0] && input.ty == out.ty;
            let from = match input.name == out.carries[0] {
                true if wanted == ty => end.clone(),
                true => return Err(format!("`{}` refines a `{wanted}`, given a `{ty}`", effect.component)),
                false if own => End { node: id.clone(), port: out.name.into() },
                false => match brought(input.name) {
                    Some(to) => to.clone(),
                    None => of_type(effect, &wanted)?,
                },
            };
            let to = End { node: id.clone(), port: input.name.into() };
            let (fuse, observe, knobs, gates, places) = Default::default();
            made.edges.push(EdgeSpec { from, to, fuse, iterated: false, late: own, asynchronous: false, knobs, gates, observe, places });
        }
        made.nodes.push(placed(structure, lib, effect, &c, id.clone(), writer)?);
        (end, ty) = (End { node: id, port: out.name.into() }, out.category_name());
    }
    made.outputs.iter_mut().filter(|o| o.0 == name).for_each(|o| o.1 = end.clone());
    made.outputs.push((kept, shown));
    Ok(made)
}

/// The node `id` running `effect`, of component `c`, on the unit it is given, or on that of
/// `writer`, the node writing what the chain refines, where it has code there; on that unit, in
/// the API and on the device the writer states, where it has code in it. Refused, the unit named,
/// where it has no code for it.
fn placed(structure: &BuiltStructure, lib: &Library, effect: &Effect, c: &Component, id: String, writer: Option<&NodeSpec>) -> Result<NodeSpec, String> {
    let fits = |unit: Option<&str>| has_code_on(structure, lib, c, unit);
    let beside = writer.and_then(|w| w.unit.as_deref()).filter(|u| fits(Some(u)));
    let unit = effect.place.as_deref().or(beside);
    if let Some(u) = unit.filter(|u| structure.topology.unit(u).is_none()) {
        return Err(format!("`{}` is given unit `{u}`, which the structure has not", effect.component));
    }
    if !fits(unit) {
        let named = unit.or(structure.topology.default.as_deref()).map_or("the whole CPU".into(), |u| format!("unit `{u}`"));
        return Err(format!("`{}` has no code for {named}", effect.component));
    }
    let like = writer.filter(|w| w.unit.as_deref() == unit);
    let api = like.and_then(|w| w.api.clone()).filter(|a| lib.has_code(c, a));
    let on = like.map(|w| w.on.clone()).filter(|on| on.len() == 1).unwrap_or_default();
    Ok(NodeSpec { id, component: effect.component.clone(), knobs: effect.knobs.clone(), unit: unit.map(Into::into), api, on, by: None, of: None, places: Default::default() })
}

/// The output of `c` a chain takes as the effect's: its one output carrying an input, a
/// reference's truth of an output left out; `None` where it has none or several.
pub fn carried(c: &Component) -> Option<&Port> {
    let carrying: Vec<_> = c.outputs.iter().filter(|o| !o.carries.is_empty() && o.truth_of.is_none()).collect();
    match carrying[..] {
        [out] => Some(out),
        _ => None,
    }
}

/// The input nodes of `structure` whose values reach its output `output`, traced back by its edges
/// (through groups to their members); none where it has no such output.
pub fn feeding(structure: &BuiltStructure, output: &str) -> Vec<String> {
    structure.outputs.iter().find(|(n, _)| n == output).map_or(vec![], |(_, e)| reaching(structure, e.node.clone()))
}

/// The input nodes that make the view whose grid output `output` of `structure` is over
/// ([`stated_by`]); all those feeding it where no value states its grid.
pub(crate) fn viewed(structure: &BuiltStructure, lib: &Library, output: &str) -> Vec<String> {
    let Some((_, end)) = structure.outputs.iter().find(|o| o.0 == output) else { return vec![] };
    let node = stated_by(structure, lib, end).map_or_else(|| end.node.clone(), |v| v.1.node);
    reaching(structure, node)
}

/// The input nodes whose values reach node `node` of `structure` (itself, where it is one).
fn reaching(structure: &BuiltStructure, node: String) -> Vec<String> {
    let mut seen = vec![node];
    let mut at = 0;
    while let Some(name) = seen.get(at).cloned() {
        at += 1;
        let from_edges = structure.edges.iter().filter(|e| e.to.node == name).map(|e| &e.from.node);
        let members = structure.groups.iter().filter(|g| g.name == name).flat_map(|g| g.members.iter().map(|(_, e)| &e.node));
        for n in from_edges.chain(members) {
            if !seen.contains(n) {
                seen.push(n.clone());
            }
        }
    }
    seen.retain(|n| structure.inputs.iter().any(|i| i.name == *n));
    seen
}
