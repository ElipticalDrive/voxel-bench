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
//! Resampling to the display's resolution comes last in every chain; the library holds no resampling component yet, so nothing stands there.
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

/// `structure` with the chain of `effects` behind the output it refines ([`refined`]): a copy to
/// run, the structure itself as it is. Each effect is a node ([`names`]) on the unit it is given;
/// the input its output carries reads the effect before's output, the first effect's the output
/// refined; an input of the type its output gives, other than that one, is its history, its own
/// output of the run before; every other input reads the value of its type among the structure's
/// outputs and the input nodes feeding the output refined. The last effect's output takes the
/// name of the output refined, whose own value follows as [`bare`]. No effects: the structure.
/// Refused where a component is not in `lib` or carries no input to its output, where nothing or
/// more than one value is of a type an effect needs, and where an effect has no code for its unit,
/// each named.
pub fn appended(structure: &BuiltStructure, lib: &Library, effects: &[Effect], refines: Option<&str>) -> Result<BuiltStructure, String> {
    let mut made = structure.clone();
    if effects.is_empty() {
        return Ok(made);
    }
    let given = outputs(structure, lib);
    let (name, mut ty) = given[refined(effects, lib, &given, refines)?].clone();
    let end_of = |name: &str| structure.outputs.iter().find(|o| o.0 == name).expect("one of its outputs").1.clone();
    let (shown, kept) = (end_of(&name), bare(&name));
    if given.iter().any(|g| g.0 == kept) {
        return Err(format!("the structure gives an output `{kept}`, which is what `{name}` gives before the chain"));
    }
    // What its effects may read besides the value refined, by type, each once.
    let mut values: Vec<(String, End)> = vec![];
    let of_inputs = feeding(structure, &name).into_iter().filter_map(|n| {
        let i = structure.inputs.iter().find(|i| i.name == n)?;
        Some((i.ty.clone(), End { node: n, port: INPUT_PORT.into() }))
    });
    for value in given.iter().map(|(name, ty)| (ty.clone(), end_of(name))).chain(of_inputs) {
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
    let mut end = shown.clone();
    for (effect, id) in effects.iter().zip(names(structure, effects)) {
        let c = lib.component(&effect.component).ok_or(format!("no component `{}`", effect.component))?;
        let out = carried(&c).ok_or(format!("`{}` gives no one output carrying an input", effect.component))?;
        for input in &c.inputs {
            let wanted = input.category_name();
            let own = input.name != out.carries[0] && input.ty == out.ty;
            let from = match input.name == out.carries[0] {
                true if wanted == ty => end.clone(),
                true => return Err(format!("`{}` refines a `{wanted}`, given a `{ty}`", effect.component)),
                false if own => End { node: id.clone(), port: out.name.into() },
                false => of_type(effect, &wanted)?,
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
    Ok(NodeSpec { id, component: effect.component.clone(), knobs: effect.knobs.clone(), unit: unit.map(Into::into), api, on, by: None, places: Default::default() })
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
    let mut seen: Vec<String> = structure.outputs.iter().filter(|(n, _)| n == output).map(|(_, e)| e.node.clone()).collect();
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
