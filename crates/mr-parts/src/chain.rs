//! The program's chain of post effects: library components run after the graph, in the order
//! the user chose, each with its knobs. The chain is the program's setting; no graph file holds
//! it. It is run as a program of its own, compiled from a graph made of the chain and of the
//! types it is given: every effect's input that its output carries (the colour it refines)
//! takes the effect before's output, the first effect's that of the graph output of its type (a
//! reference's truth of its output is no value of the chain);
//! an input of the type its output gives, other than that one, is its history, its own output of
//! the frame before over a late edge (so the chain's program holds it, one per effect); every
//! other input takes the value of its type among the graph's outputs and the view, and where
//! none is of it the chain is refused, naming the type. Nothing depends on which effects these
//! are.
//!
//! Resampling to the display's resolution comes last in every chain: [`RESAMPLING`] is its place.
//! The library holds no resampling component yet, so nothing stands there.
use mr_core::compile::Output;
use mr_core::input::InputElement;
use mr_core::{Component, Graph, Library, Options, Port, Program};

/// The place of the step bringing the chain's output to the display's resolution, the last of
/// every chain: none while the library holds no resampling component.
pub const RESAMPLING: Option<&str> = None;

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

/// A value the chain is given: an input node's name in the chain's graph, its element and words.
type Given = (String, InputElement, Vec<u32>);

/// A chain of post effects and the program running it, made at its first frame and kept between
/// frames (holding every effect's history) until [`Chain::restart`], or until the types it is
/// given change.
pub struct Chain {
    lib: Library,
    effects: Vec<Effect>,
    run: Option<(Vec<InputElement>, Program)>,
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
        Chain { lib, effects, run: None }
    }

    /// The effects, in order.
    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    /// Drops every effect's history: the next frame runs as the first (the view or the world
    /// jumped).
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

    /// Which of `outputs` the chain refines: the one of the type its first effect refines; `None`
    /// where it holds no effect or not one of `outputs` is of that type.
    pub fn refines(&self, outputs: &[Output]) -> Option<usize> {
        let c = self.lib.component(&self.effects.first()?.component)?;
        let refined = carried(&c)?.carries[0];
        let input = c.inputs.iter().find(|i| i.name == refined)?;
        let ty = input.category_name();
        let at: Vec<usize> = (0..outputs.len()).filter(|&k| outputs[k].ty == ty).collect();
        match at[..] {
            [k] => Some(k),
            _ => None,
        }
    }

    /// The graph running the chain on values of the types `given` (in this order, the input
    /// nodes [`given_name`]), its output [`OUTPUT`]; refused when an effect is not in the library,
    /// carries no input to its output, or needs a type nothing given is of (named).
    pub fn graph(&self, given: &[InputElement]) -> Result<Graph, String> {
        if self.effects.is_empty() {
            return Err("the chain holds no effect".into());
        }
        let mut text = String::new();
        for (k, g) in given.iter().enumerate() {
            text += &format!("input {} : {}\n", given_name(k), g.ty);
        }
        // The end giving the colour the next effect refines, and its type's name.
        let mut previous: Option<(String, String)> = None;
        for (k, effect) in self.effects.iter().enumerate() {
            let c = self.lib.component(&effect.component).ok_or(format!("no component `{}`", effect.component))?;
            let id = effect_id(k);
            let knobs: String = effect.knobs.iter().map(|(n, v)| format!(" {n}={v}")).collect();
            text += &format!("node {id} = {}{knobs}\n", effect.component);
            let Some(out) = carried(&c) else {
                return Err(format!("`{}` gives no one output carrying an input", effect.component));
            };
            let refined = out.carries[0];
            let of_type = |ty: &str| {
                let at: Vec<usize> = (0..given.len()).filter(|&j| given[j].ty == ty).collect();
                match at[..] {
                    [j] => Ok(given_name(j)),
                    [] => Err(format!("`{}` needs a `{ty}`, which nothing given is", effect.component)),
                    _ => Err(format!("`{}` needs a `{ty}`, which several given values are", effect.component)),
                }
            };
            for input in &c.inputs {
                let ty = input.category_name();
                let from = if input.name == refined {
                    match &previous {
                        Some((end, was)) if *was == ty => end.clone(),
                        Some((_, was)) => {
                            return Err(format!("`{}` refines a `{ty}`, given a `{was}`", effect.component));
                        }
                        None => of_type(&ty)?,
                    }
                } else if input.ty == out.ty {
                    text += &format!("edge {id}.{} -> {id}.{} late\n", out.name, input.name);
                    continue;
                } else {
                    of_type(&ty)?
                };
                text += &format!("edge {from} -> {id}.{}\n", input.name);
            }
            previous = Some((format!("{id}.{}", out.name), out.category_name()));
        }
        let (end, _) = previous.expect("an effect");
        text += &format!("output {OUTPUT} = {end}\n");
        Graph::parse_in(&text, &self.lib)
    }

    /// The chain run once on `outputs` (a graph's after a frame) and `views` (the values of the
    /// inputs the program drives, each holding every part of its type: the whole view): the
    /// last effect's output. Each is taken as the parts its
    /// effects read, those besides dropped where it enters ([`mr_core::input::narrowed`]). The program is made at the
    /// first frame and anew when the types given change (its histories then start again).
    pub fn frame(&mut self, outputs: &[Output], views: &[Given]) -> Result<Output, String> {
        let mut given: Vec<Given> = outputs
            .iter()
            .map(|o| (o.name.clone(), InputElement { ty: o.ty.clone(), parts: o.parts.clone() }, o.words.to_vec()))
            .collect();
        given.extend(views.iter().cloned());
        let elements: Vec<InputElement> = given.iter().map(|g| g.1.clone()).collect();
        if self.run.as_ref().is_none_or(|(was, _)| *was != elements) {
            let graph = self.graph(&elements)?;
            let program = Program::compile_with(&graph, &self.lib, Options::default())
                .map_err(|e| e.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("; "))?;
            self.run = Some((elements.clone(), program));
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
