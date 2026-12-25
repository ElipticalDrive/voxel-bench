//! The program's chain of post effects: library components run after the structure, in the order
//! the user chose, each with its knobs. The chain is the program's setting; no structure holds
//! it. It is run as a program of its own, compiled from a structure made of the chain and of the
//! types it is given: every effect's input that its output carries (the colour it refines)
//! takes the effect before's output, the first effect's that of the structure output the chain
//! refines: the one it names, or else the only output of that type (a reference's truth of its
//! output is no value of the chain);
//! an input of the type its output gives, other than that one, is its history, its own output of
//! the frame before over a late edge (so the chain's program holds it, one per effect); every
//! other input takes the value of its type among the structure's outputs and the views feeding the
//! output it refines (traced by the structure's edges), and where none is of it the chain is
//! refused, naming the type. Nothing depends on which effects these are.
//!
//! A value given from an input node of the structure is given as that node states it: with every
//! knob of its type needing recompilation ([`mr_core::InputKnob::recompiles`]) at the value it has
//! there, so what an effect writes is in the form the view asks, as what the structure's nodes
//! write is.
//!
//! Resampling to the display's resolution comes last in every chain; the library holds no resampling component yet, so nothing stands there.
use mr_core::compile::Output;
use mr_core::input::InputElement;
use mr_core::structure::{self, EdgeSpec, End, INPUT_PORT, Input, NodeSpec, Structure};
use mr_core::{Component, BuiltStructure, Library, Options, Port, Program};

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

/// A value the chain is given: an input node's name in the chain's structure, its element and
/// words.
type Given = (String, InputElement, Vec<u32>);

/// The knobs needing recompilation an input node states, by name, with their values.
type Stated = Vec<(String, f64)>;

/// What a chain's program is made for: the types given, what each states, and the place of the one
/// refined.
type MadeFor = (Vec<(InputElement, Stated)>, usize);

/// A chain of post effects and the program running it, made at its first frame and kept between
/// frames (holding every effect's history) until [`Chain::restart`], or until the types it is
/// given change.
pub struct Chain {
    lib: Library,
    effects: Vec<Effect>,
    /// The structure output it refines, by name; `None`: the only one of the type it refines.
    output: Option<String>,
    /// The program running it, and what it was made for.
    run: Option<(MadeFor, Program)>,
    /// The types of the input nodes met, by name: looked up in the library once.
    types: Vec<(String, Port)>,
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

/// The name of the chain's input node of the `k`th value it is given.
fn given_name(k: usize) -> String {
    format!("given{k}")
}

/// The name of the node of the `k`th effect.
fn effect_id(k: usize) -> String {
    format!("effect{k}")
}

/// The chain's output node.
pub const OUTPUT: &str = "refined";

impl Chain {
    /// The chain of `effects` in this order, their components taken from `lib`.
    pub fn new(lib: Library, effects: Vec<Effect>) -> Chain {
        Chain { lib, effects, output: None, run: None, types: vec![] }
    }

    /// The chain refining the structure output named `output`; `None`: the only one of the type its
    /// first effect refines.
    pub fn refining(self, output: Option<&str>) -> Chain {
        Chain { output: output.map(Into::into), run: None, ..self }
    }

    /// The structure output it refines, by name, where it names one.
    pub fn output(&self) -> Option<&str> {
        self.output.as_deref()
    }

    /// The effects, in order.
    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    /// Drops every effect's history: the next frame runs as the first (the view or the world
    /// jumped, or a feature was switched).
    pub fn restart(&mut self) {
        self.run = None;
    }

    /// Sets knob `knob` of the `at`th effect, kept from the next frame on; a history stays.
    pub fn set_knob(&mut self, at: usize, knob: &str, value: f64) -> Result<(), String> {
        let effect = self.effects.get_mut(at).ok_or(format!("the chain has no effect {at}"))?;
        if let Some((_, program)) = &mut self.run {
            program.set_knob(&effect_id(at), knob, value)?;
        }
        effect.knobs.retain(|(k, _)| k != knob);
        effect.knobs.push((knob.into(), value));
        Ok(())
    }

    /// Which of `outputs` the chain refines ([`refined`]).
    pub fn refines(&self, outputs: &[Output]) -> Result<usize, String> {
        let given: Vec<(String, String)> = outputs.iter().map(|o| (o.name.clone(), o.ty.clone())).collect();
        refined(&self.effects, &self.lib, &given, self.output.as_deref())
    }

    /// The structure running the chain on values of the types `given` (in this order, the input
    /// nodes [`given_name`], each stating the knobs beside its type), the first effect refining
    /// the `first`th, its output [`OUTPUT`];
    /// refused when an effect is not in the library, carries no input to its output, or needs a
    /// type nothing given is of (named).
    pub fn built(&self, given: &[(InputElement, Vec<(String, f64)>)], first: usize) -> Result<BuiltStructure, String> {
        if self.effects.is_empty() {
            return Err("the chain holds no effect".into());
        }
        let s = Structure::default();
        let inputs: Vec<Input> = given.iter().enumerate().map(|(k, (g, stated))| {
            stated.iter().fold(s.input(&g.ty).named(&given_name(k)), |i, (knob, v)| i.field(knob, *v))
        }).collect();
        // The output giving the colour the next effect refines, and its type's name.
        let mut previous: Option<(structure::Output, String)> = None;
        for (k, effect) in self.effects.iter().enumerate() {
            let c = self.lib.component(&effect.component).ok_or(format!("no component `{}`", effect.component))?;
            let node = s.node(&effect.component).named(&effect_id(k));
            effect.knobs.iter().for_each(|(n, v)| { node.knob(n, *v); });
            let Some(out) = carried(&c) else {
                return Err(format!("`{}` gives no one output carrying an input", effect.component));
            };
            let refined = out.carries[0];
            let of_type = |ty: &str| {
                let at: Vec<usize> = (0..given.len()).filter(|&j| given[j].0.ty == ty).collect();
                match at[..] {
                    [j] => Ok(inputs[j].into()),
                    [] => Err(format!("`{}` needs a `{ty}`, which nothing given is", effect.component)),
                    _ => Err(format!("`{}` needs a `{ty}`, which several given values are", effect.component)),
                }
            };
            for input in &c.inputs {
                let ty = input.category_name();
                let from: structure::Output = if input.name == refined {
                    match &previous {
                        Some((end, was)) if *was == ty => end.clone(),
                        Some((_, was)) => {
                            return Err(format!("`{}` refines a `{ty}`, given a `{was}`", effect.component));
                        }
                        None if given.get(first).is_some_and(|g| g.0.ty == ty) => inputs[first].into(),
                        None => return Err(format!("`{}` refines a `{ty}`, given no such value", effect.component)),
                    }
                } else if input.ty == out.ty {
                    node.read(input.name, node.out(out.name)).late();
                    continue;
                } else {
                    of_type(&ty)?
                };
                node.read(input.name, from);
            }
            previous = Some((node.out(out.name), out.category_name()));
        }
        let (end, _) = previous.expect("an effect");
        s.output(end).named(OUTPUT);
        s.built_in(&self.lib)
    }

    /// The knobs needing recompilation input node `input` of `structure` states, with their values.
    fn stated(&mut self, structure: &BuiltStructure, input: &str) -> Result<Stated, String> {
        let spec = structure.inputs.iter().find(|i| i.name == input).ok_or(format!("the structure has no input node `{input}`"))?;
        if !self.types.iter().any(|t| t.0 == spec.ty) {
            self.types.push((spec.ty.clone(), mr_core::input::stored_type(&self.lib, &spec.ty)?));
        }
        let port = &self.types.iter().find(|t| t.0 == spec.ty).expect("just looked up").1;
        let all = mr_core::input::knobs(port, &spec.fields).into_iter();
        Ok(all.filter(|(k, _)| k.recompiles).map(|(k, v)| (k.knob.name.to_string(), v)).collect())
    }

    /// The chain run once on `outputs` (`structure`'s after a frame) and `views` (the values of the
    /// inputs the program drives, each holding every part of its type: the whole view), of
    /// which those [`feeding`] the output it refines ([`Chain::refines`]) are given: the last
    /// effect's output. Each is taken as the parts its effects read, those besides dropped where
    /// it enters ([`mr_core::input::narrowed`]). The program is made at the first frame and anew
    /// when the types given change or a knob needing recompilation of an input node of `structure`
    /// giving one (its histories then start again).
    pub fn frame(&mut self, structure: &BuiltStructure, outputs: &[Output], views: &[Given]) -> Result<Output, String> {
        let refined = self.refines(outputs)?;
        let fed = feeding(structure, &outputs[refined].name);
        let mut given: Vec<Given> = outputs
            .iter()
            .map(|o| (o.name.clone(), InputElement { ty: o.ty.clone(), parts: o.parts.clone() }, o.words.to_vec()))
            .collect();
        given.extend(views.iter().filter(|v| fed.contains(&v.0)).cloned());
        let mut types = vec![];
        for (k, g) in given.iter().enumerate() {
            // An output states nothing: only what an input node gives is given with its knobs.
            let stated = match k < outputs.len() {
                true => vec![],
                false => self.stated(structure, &g.0)?,
            };
            types.push((g.1.clone(), stated));
        }
        let made_for = (types, refined);
        if self.run.as_ref().is_none_or(|(was, _)| *was != made_for) {
            let structure = self.built(&made_for.0, refined)?;
            let program = Program::compile_with(&structure, &self.lib, Options::default())
                .map_err(|e| mr_core::compile::said(&e))?;
            self.run = Some((made_for, program));
        }
        let (_, program) = self.run.as_mut().expect("made above");
        let read: Vec<String> = program.inputs().into_iter().map(|(name, _)| name).collect();
        for (k, (_, element, words)) in given.into_iter().enumerate() {
            // An input no effect reads is dropped by compilation.
            if read.contains(&given_name(k)) {
                program.set_input(&given_name(k), &element, words)?;
            }
        }
        let made = program.next_values().map_err(|f| f.to_string())?;
        made.into_iter().find(|o| o.name == OUTPUT).ok_or(format!("the chain gave no `{OUTPUT}`"))
    }
}
