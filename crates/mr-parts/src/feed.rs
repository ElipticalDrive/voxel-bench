//! Feeding a program's input nodes from outside, frame by frame, as the program around a graph
//! does: each input node whose type a [`World`] feeds is given that world's values (its changes:
//! the whole world first, then its edits; how it looks). Inputs are found by type; no part is
//! named. One world feeds every input of a type it offers, from one set of settings.
use std::ops::{Deref, DerefMut};

use mr_core::{Failure, InputElement, InputValue, Program, compile::{Output, StoredOutput}};

use crate::World;

/// One input node fed by a world.
struct Fed1 {
    input: String,
    /// What its values are made of: its type, with no parts.
    element: InputElement,
    /// Its world in [`Feeder::worlds`] and that world's feed for the input's type.
    world: usize,
    new: crate::NewFeed,
    /// The feed under way; `None`: started anew at the next value.
    feed: Option<crate::Feed>,
}

/// The worlds fed to a program's input nodes, each with its settings.
pub struct Feeder {
    /// The worlds feeding some input, by name, with their settings' values.
    worlds: Vec<(&'static str, World, Vec<f64>)>,
    fed: Vec<Fed1>,
}

impl Feeder {
    /// For each of `inputs` (name, type as [`mr_core::Port::category_name`] names it) whose type a
    /// world feeds, that world at its default settings; refused, naming the input and the
    /// worlds, where several feed its type: there is no default world (choose one:
    /// [`Feeder::choosing`]).
    pub fn new(inputs: &[(String, String)]) -> Result<Feeder, String> {
        Feeder::choosing(inputs, &[])
    }

    /// [`Feeder::choosing`] world `world` for every input of a type it feeds.
    pub fn of_world(inputs: &[(String, String)], world: &str) -> Result<Feeder, String> {
        let chosen: Vec<(String, String)> = inputs.iter().map(|i| (i.0.clone(), world.to_string())).collect();
        Feeder::choosing(inputs, &chosen)
    }

    /// [`Feeder::new`], an input `chosen` names (input, world) being fed by that world where it
    /// feeds the input's type.
    pub fn choosing(inputs: &[(String, String)], chosen: &[(String, String)]) -> Result<Feeder, String> {
        Feeder::among(&crate::worlds(), inputs, chosen)
    }

    /// [`Feeder::choosing`] among the worlds `all` (name, world) only.
    pub fn among(all: &[(&'static str, World)], inputs: &[(String, String)], chosen: &[(String, String)]) -> Result<Feeder, String> {
        let lib = crate::library();
        // The worlds used, by their place in `all`.
        let (mut used, mut worlds, mut fed) = (vec![], vec![], vec![]);
        for (name, ty) in inputs {
            let Ok(port) = mr_core::input::stored_type(&lib, ty) else { continue };
            let feeding: Vec<(usize, crate::NewFeed)> = all
                .iter()
                .enumerate()
                .filter_map(|(w, (_, world))| world.feeds.iter().find(|f| f.0 == port.ty).map(|f| (w, f.1)))
                .collect();
            let named = chosen.iter().find(|c| c.0 == *name).map(|c| c.1.as_str());
            let (w, new) = match feeding.iter().find(|f| Some(all[f.0].0) == named) {
                Some(&f) => f,
                None => match feeding[..] {
                    [] => continue,
                    [f] => f,
                    _ => {
                        let names: Vec<&str> = feeding.iter().map(|f| all[f.0].0).collect();
                        return Err(format!(
                            "input node `{name}` of type {ty} may be fed by several worlds ({}) and none is chosen",
                            names.join(", ")
                        ));
                    }
                },
            };
            let world = used.iter().position(|&u| u == w).unwrap_or_else(|| {
                used.push(w);
                let (name, world) = &all[w];
                worlds.push((*name, world.clone(), world.settings.iter().map(|s| s.1).collect()));
                worlds.len() - 1
            });
            fed.push(Fed1 { input: name.clone(), element: InputElement::of(ty, &[]), world, new, feed: None });
        }
        Ok(Feeder { worlds, fed })
    }

    /// Whether input `input` is fed by a world.
    pub fn feeds(&self, input: &str) -> bool {
        self.fed.iter().any(|f| f.input == input)
    }

    /// The world feeding input `input`.
    pub fn world(&self, input: &str) -> Option<&'static str> {
        self.fed.iter().find(|f| f.input == input).map(|f| self.worlds[f.world].0)
    }

    /// The settings of the world feeding input `input`: name, default, what it is.
    pub fn settings(&self, input: &str) -> &'static [(&'static str, f64, &'static str)] {
        self.fed.iter().find(|f| f.input == input).map_or(&[], |f| self.worlds[f.world].1.settings)
    }

    /// Sets `setting` of the world feeding input `input` to `value`; every input it feeds starts
    /// anew (the next value of its changes is the whole world). Refused, saying why, for an
    /// input fed by none or a setting it has not.
    pub fn set(&mut self, input: &str, setting: &str, value: f64) -> Result<(), String> {
        let w = self.fed.iter().find(|f| f.input == input).ok_or(format!("no input node `{input}` fed by a world"))?.world;
        let (_, world, values) = &mut self.worlds[w];
        let Some(i) = world.settings.iter().position(|s| s.0 == setting) else {
            let names: Vec<&str> = world.settings.iter().map(|s| s.0).collect();
            return Err(format!("the world feeding `{input}` has no setting `{setting}` (it has: {})", names.join(", ")));
        };
        values[i] = value;
        self.fed.iter_mut().filter(|f| f.world == w).for_each(|f| f.feed = None);
        Ok(())
    }

    /// Starts anew each fed input of `inputs`: its next value is its world's first, the whole
    /// world (for an input whose readers' state started over: [`Program::restarted`]).
    pub fn restart_inputs(&mut self, inputs: &[String]) {
        self.fed.iter_mut().filter(|f| inputs.contains(&f.input)).for_each(|f| f.feed = None);
    }

    /// Each fed input's next value, in its stored form.
    pub fn values(&mut self) -> Vec<InputValue> {
        self.values_where(|_| true)
    }

    /// [`Feeder::restart_inputs`] `inputs`, and their next values (the whole world), in their
    /// stored form: for a frame whose other values are given already.
    pub fn refed(&mut self, inputs: &[String]) -> Vec<InputValue> {
        self.restart_inputs(inputs);
        self.values_where(|input| inputs.iter().any(|i| i == input))
    }

    /// The next value of each fed input `of` takes.
    fn values_where(&mut self, of: impl Fn(&str) -> bool) -> Vec<InputValue> {
        let worlds = &self.worlds;
        self.fed
            .iter_mut()
            .filter(|f| of(&f.input))
            .map(|f| {
                let feed = f.feed.get_or_insert_with(|| (f.new)(&worlds[f.world].2));
                (f.input.clone(), f.element.clone(), feed())
            })
            .collect()
    }

    /// Sets each fed input of `program` to its next value (from the next frame), those whose
    /// readers' state started over ([`Program::restarted`]) started anew first.
    pub fn feed(&mut self, program: &mut Program) -> Result<(), String> {
        self.restart_inputs(&program.restarted());
        for (name, element, words) in self.values() {
            program.set_input(&name, &element, words)?;
        }
        Ok(())
    }
}

/// What setting an input of `program` came to (`set`) as a frame's failure: a value it refused.
/// None of a failed program, which refuses every value: its frame says why.
pub(crate) fn taken(set: Result<(), String>, program: &Program) -> Result<(), Failure> {
    match set {
        Err(reason) if program.failure().is_none() => Err(Failure { at: "the program's inputs".into(), reason }),
        _ => Ok(()),
    }
}

/// A program with the worlds fed to its input nodes: each frame asked of it feeds them first,
/// and the frame's number where an input holds it ([`crate::frames`]). Otherwise it is the
/// program.
pub struct Fed {
    pub program: Program,
    pub feeder: Feeder,
    /// The frames asked of it so far.
    frames: u32,
}

impl Fed {
    /// `program` fed world `world` (at its default settings) at each input node of a type it
    /// feeds, any other input by the one world feeding its type ([`Feeder::of_world`]).
    pub fn with(program: Program, world: &str) -> Result<Fed, String> {
        let feeder = Feeder::of_world(&program.inputs(), world)?;
        Ok(Fed::of(program, feeder))
    }

    /// `program` fed by `feeder`, its first frame to come numbered 1.
    pub fn of(program: Program, feeder: Feeder) -> Fed {
        Fed { program, feeder, frames: 0 }
    }

    /// [`Program::frame`], the worlds and the frame's number fed first; a value an input
    /// refuses fails the frame.
    pub fn frame(&mut self) -> Result<Vec<Output>, Failure> {
        self.fed()?;
        self.program.frame()
    }

    /// [`Program::frame_stored`], the worlds and the frame's number fed first.
    pub fn frame_stored(&mut self) -> Result<Vec<StoredOutput>, Failure> {
        self.fed()?;
        self.program.frame_stored()
    }

    /// The next frame's inputs fed: the worlds, then its number.
    fn fed(&mut self) -> Result<(), Failure> {
        let fed = self.feeder.feed(&mut self.program);
        taken(fed, &self.program)?;
        self.frames = self.frames.wrapping_add(1);
        taken(crate::frames::number(&mut self.program, self.frames), &self.program)
    }
}

impl Deref for Fed {
    type Target = Program;
    fn deref(&self) -> &Program {
        &self.program
    }
}

impl DerefMut for Fed {
    fn deref_mut(&mut self) -> &mut Program {
        &mut self.program
    }
}
