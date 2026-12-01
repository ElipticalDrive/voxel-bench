//! Feeding a program's input nodes from outside, frame by frame, as the program around a graph
//! does: each input node whose type an edge type offers a [`World`] of is given that world's
//! values, the whole world first, then its edits. Inputs are found by type; no part is named.
use std::ops::{Deref, DerefMut};

use mr_core::{Failure, Program, Stored, compile::Output};

use crate::World;

/// One input node fed a world.
struct Fed1 {
    input: String,
    world: World,
    values: Vec<f64>,
    /// The feed under way; `None`: started anew at the next value.
    feed: Option<crate::Feed>,
}

/// The worlds fed to a program's input nodes, each with its settings.
pub struct Feeder {
    fed: Vec<Fed1>,
}

impl Feeder {
    /// A world for each of `inputs` (name, type as [`mr_core::input::type_name`] names it) whose
    /// type an edge type offers one of, at its default settings.
    pub fn new(inputs: &[(String, String)]) -> Feeder {
        let lib = crate::library();
        let worlds = crate::worlds();
        let fed = inputs
            .iter()
            .filter_map(|(name, ty)| {
                let port = mr_core::input::stored_type(&lib, ty).ok()?;
                let world = *worlds.iter().find(|w| w.ty == port.ty)?;
                Some(Fed1 { input: name.clone(), world, values: world.settings.iter().map(|s| s.1).collect(), feed: None })
            })
            .collect();
        Feeder { fed }
    }

    /// For the input nodes of `program`.
    pub fn of(program: &Program) -> Feeder {
        Feeder::new(&program.inputs())
    }

    /// Whether input `input` is fed a world.
    pub fn feeds(&self, input: &str) -> bool {
        self.fed.iter().any(|f| f.input == input)
    }

    /// The settings of input `input`'s world: name, default, what it is.
    pub fn settings(&self, input: &str) -> &'static [(&'static str, f64, &'static str)] {
        self.fed.iter().find(|f| f.input == input).map_or(&[], |f| f.world.settings)
    }

    /// Sets `setting` of input `input`'s world to `value`; its next value is the whole world
    /// anew. Refused, saying why, for an input fed none or a setting it has not.
    pub fn set(&mut self, input: &str, setting: &str, value: f64) -> Result<(), String> {
        let f = self.fed.iter_mut().find(|f| f.input == input).ok_or(format!("no input node `{input}` fed a world"))?;
        let Some(i) = f.world.settings.iter().position(|s| s.0 == setting) else {
            let names: Vec<&str> = f.world.settings.iter().map(|s| s.0).collect();
            return Err(format!("the world fed to `{input}` has no setting `{setting}` (it has: {})", names.join(", ")));
        };
        f.values[i] = value;
        f.feed = None;
        Ok(())
    }

    /// Starts every world anew: its next value is the whole world (for a program compiled anew).
    pub fn restart(&mut self) {
        self.fed.iter_mut().for_each(|f| f.feed = None);
    }

    /// Each fed input's next value, in its stored form.
    pub fn values(&mut self) -> Vec<(String, Vec<u32>)> {
        self.fed
            .iter_mut()
            .map(|f| {
                let feed = f.feed.get_or_insert_with(|| (f.world.new)(&f.values));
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
