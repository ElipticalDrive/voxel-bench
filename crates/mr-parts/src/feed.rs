//! Feeding a program's input nodes from outside, frame by frame, as the program around a graph
//! does: each input node whose type a [`World`] feeds is given that world's values (its changes:
//! the whole world first, then its edits; how it looks). Inputs are found by type; no part is
//! named. One world feeds every input of a type it offers, from one set of settings.
use std::ops::{Deref, DerefMut};

use mr_core::{Failure, Program, Stored, compile::Output};

use crate::World;

/// One input node fed by a world.
struct Fed1 {
    input: String,
    /// Its world in [`Feeder::worlds`] and that world's feed for the input's type.
    world: usize,
    new: crate::NewFeed,
    /// The feed under way; `None`: started anew at the next value.
    feed: Option<crate::Feed>,
}

/// The worlds fed to a program's input nodes, each with its settings.
pub struct Feeder {
    /// The worlds feeding some input, with their settings' values.
    worlds: Vec<(World, Vec<f64>)>,
    fed: Vec<Fed1>,
}

impl Feeder {
    /// For each of `inputs` (name, type as [`mr_core::input::type_name`] names it) whose type a
    /// world feeds, the first such world, at its default settings.
    pub fn new(inputs: &[(String, String)]) -> Feeder {
        let lib = crate::library();
        let all = crate::worlds();
        // The worlds used, by their place in `all`.
        let (mut used, mut worlds, mut fed) = (vec![], vec![], vec![]);
        for (name, ty) in inputs {
            let Ok(port) = mr_core::input::stored_type(&lib, ty) else { continue };
            let Some((w, new)) = all.iter().enumerate().find_map(|(w, world)| world.feeds.iter().find(|f| f.0 == port.ty).map(|f| (w, f.1))) else {
                continue;
            };
            let world = used.iter().position(|&u| u == w).unwrap_or_else(|| {
                used.push(w);
                worlds.push((all[w].clone(), all[w].settings.iter().map(|s| s.1).collect()));
                worlds.len() - 1
            });
            fed.push(Fed1 { input: name.clone(), world, new, feed: None });
        }
        Feeder { worlds, fed }
    }

    /// For the input nodes of `program`.
    pub fn of(program: &Program) -> Feeder {
        Feeder::new(&program.inputs())
    }

    /// Whether input `input` is fed by a world.
    pub fn feeds(&self, input: &str) -> bool {
        self.fed.iter().any(|f| f.input == input)
    }

    /// The settings of the world feeding input `input`: name, default, what it is.
    pub fn settings(&self, input: &str) -> &'static [(&'static str, f64, &'static str)] {
        self.fed.iter().find(|f| f.input == input).map_or(&[], |f| self.worlds[f.world].0.settings)
    }

    /// Sets `setting` of the world feeding input `input` to `value`; every input it feeds starts
    /// anew (the next value of its changes is the whole world). Refused, saying why, for an
    /// input fed by none or a setting it has not.
    pub fn set(&mut self, input: &str, setting: &str, value: f64) -> Result<(), String> {
        let w = self.fed.iter().find(|f| f.input == input).ok_or(format!("no input node `{input}` fed by a world"))?.world;
        let (world, values) = &mut self.worlds[w];
        let Some(i) = world.settings.iter().position(|s| s.0 == setting) else {
            let names: Vec<&str> = world.settings.iter().map(|s| s.0).collect();
            return Err(format!("the world feeding `{input}` has no setting `{setting}` (it has: {})", names.join(", ")));
        };
        values[i] = value;
        self.fed.iter_mut().filter(|f| f.world == w).for_each(|f| f.feed = None);
        Ok(())
    }

    /// Starts every world anew: its next value is the whole world (for a program compiled anew).
    pub fn restart(&mut self) {
        self.fed.iter_mut().for_each(|f| f.feed = None);
    }

    /// Each fed input's next value, in its stored form.
    pub fn values(&mut self) -> Vec<(String, Vec<u32>)> {
        let worlds = &self.worlds;
        self.fed
            .iter_mut()
            .map(|f| {
                let feed = f.feed.get_or_insert_with(|| (f.new)(&worlds[f.world].1));
                (f.input.clone(), feed())
            })
            .collect()
    }

    /// Sets each fed input of `program` to its next value (from the next frame).
    pub fn feed(&mut self, program: &mut Program) -> Result<(), String> {
        for (name, words) in self.values() {
            program.set_input(&name, words)?;
        }
        Ok(())
    }
}

/// A program with the worlds fed to its input nodes: each frame asked of it feeds them first.
/// Otherwise it is the program.
pub struct Fed {
    pub program: Program,
    pub feeder: Feeder,
}

impl Fed {
    /// `program` fed the worlds of its input nodes at their default settings.
    pub fn new(program: Program) -> Fed {
        Fed { feeder: Feeder::of(&program), program }
    }

    /// [`Program::frame`], the worlds fed first (a failed program refuses them; its frame says
    /// why).
    pub fn frame(&mut self) -> Result<Vec<Output>, Failure> {
        let _ = self.feeder.feed(&mut self.program);
        self.program.frame()
    }

    /// [`Program::frame_stored`], the worlds fed first.
    pub fn frame_stored(&mut self) -> Result<Vec<(String, Vec<u32>, Stored)>, Failure> {
        let _ = self.feeder.feed(&mut self.program);
        self.program.frame_stored()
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
