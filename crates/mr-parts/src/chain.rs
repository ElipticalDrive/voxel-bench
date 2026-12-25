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
use mr_core::structure::{self, Input, Structure};
use mr_core::{Component, BuiltStructure, Library, Options, Port, Program};

/// One post effect of a chain: a library component by its name, and its knobs.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub component: String,
    pub knobs: Vec<(String, f64)>,
}

impl Effect {
    /// The component `component` at its knobs' defaults but `knobs`.
    pub fn new(component: &str, knobs: &[(&str, f64)]) -> Effect {
        Effect { component: component.into(), knobs: knobs.iter().map(|(k, v)| (k.to_string(), *v)).collect() }
    }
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

    /// Which of `outputs` the chain refines: the one it names, or else the only one of the type
    /// its first effect refines; refused, saying why, where it holds no effect, the one it names
    /// is not among them or not of that type, or not one or several are of that type (named).
    pub fn refines(&self, outputs: &[Output]) -> Result<usize, String> {
        let first = self.effects.first().ok_or("the chain holds no effect")?;
        let c = self.lib.component(&first.component).ok_or(format!("no component `{}`", first.component))?;
        let ty = carried(&c)
            .and_then(|out| c.inputs.iter().find(|i| i.name == out.carries[0]))
            .map(|i| i.category_name())
            .ok_or(format!("`{}` gives no one output carrying an input", first.component))?;
        if let Some(name) = &self.output {
            let k = outputs.iter().position(|o| o.name == *name).ok_or(format!("the structure gives no output `{name}`"))?;
            return match &outputs[k].ty {
                t if *t == ty => Ok(k),
                t => Err(format!("its output `{name}` is a `{t}`, not the `{ty}` `{}` refines", first.component)),
            };
        }
        let at: Vec<usize> = (0..outputs.len()).filter(|&k| outputs[k].ty == ty).collect();
        match at[..] {
            [k] => Ok(k),
            [] => Err(format!("no output of the structure is a `{ty}`, which `{}` refines", first.component)),
            _ => {
                let names: Vec<String> = at.iter().map(|&k| format!("`{}`", outputs[k].name)).collect();
                Err(format!("several outputs of the structure are a `{ty}` ({}): name the one it refines", names.join(", ")))
            }
        }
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
