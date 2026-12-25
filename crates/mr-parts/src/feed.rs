//! Feeding a program's input nodes from outside, frame by frame, as the program around a structure
//! does: a [`World`]'s one value is split per member the program holds (an input of a type of
//! members stands as its members, `INPUT.PART.PART`), each member given that world's values of
//! it (its changes: the whole world first, then its edits; how it looks). Members are found by
//! their type, among several of one type by their path; no part is named. A member nobody reads is not made.
use std::ops::{Deref, DerefMut};

use mr_core::{Failure, InputElement, InputValue, Program, compile::{Output, StoredOutput}};

use crate::World;

/// Whether the input `fed` is `input` or a member of it (`INPUT.PART`, to any depth): an input
/// of a type of members stands as its members held ([`mr_core::members`]), each fed by the
/// world chosen for the input.
pub fn is(fed: &str, input: &str) -> bool {
    fed.strip_prefix(input).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The feed of the member at `path` (`PART` or `PART.PART`, to any depth) of a value whose type
/// has the members `parts`, by each part's own `members` (in `parts`' order): the members' rule
/// ([`mr_core::members`]), one level at a time; the shared shape of a world's [`World::feed`].
pub fn member(path: &str, parts: &[mr_core::TypePart], members: &[Member]) -> Option<crate::NewFeed> {
    let (head, rest) = path.split_once('.').unwrap_or((path, ""));
    members.get(parts.iter().position(|p| p.name == head)?)?(rest)
}

/// The feed of a member at a path within it ([`member`]).
pub(crate) type Member = fn(&str) -> Option<crate::NewFeed>;

/// A member holding no members: `new` at its own path (the empty rest of [`member`]'s), none
/// below it.
pub(crate) fn leaf(path: &str, new: crate::NewFeed) -> Option<crate::NewFeed> {
    path.is_empty().then_some(new)
}

/// The path within its input of the input node `name` (`INPUT.PART.PART`): the member it is.
fn path(name: &str) -> &str {
    name.split_once('.').map_or("", |s| s.1)
}

/// The feed of `world`'s member of type `ty` (the type input node `name` is given as): the one
/// at the input's path where the world has one there, else the first of that type. The value is
/// of the type given; an input holding another element refuses it, naming the input.
fn fed_by(world: &World, name: &str, ty: std::any::TypeId) -> Option<crate::NewFeed> {
    let of_type = world.members().into_iter().filter(|m| m.1.ty == ty);
    of_type.min_by_key(|m| m.0 != path(name)).map(|m| m.2)
}

/// The input nodes of `inputs` (name, type) some world feeds, each once: their settings are a
/// world's ([`Feeder::set`]), not the structure's.
pub fn fed_inputs(inputs: &[(String, String)]) -> Vec<String> {
    let (lib, all) = (crate::library(), crate::worlds());
    let mut fed: Vec<String> = vec![];
    for (name, ty) in inputs {
        let Ok(port) = mr_core::input::stored_type(&lib, ty) else { continue };
        let input = name.split('.').next().unwrap_or(name).to_string();
        if !fed.contains(&input) && all.iter().any(|w| fed_by(&w.1, name, port.ty).is_some()) {
            fed.push(input);
        }
    }
    fed
}

/// One input node fed by a world.
struct Fed1 {
    input: String,
    /// What its values are made of: its type, with no parts.
    element: InputElement,
    /// Its world in [`Feeder::worlds`] and that world's feed of the member it is.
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
    /// For each of `inputs` (name, type as [`mr_core::Port::category_name`] names it) that is a
    /// member a world feeds (of the input's type, at the input's path where it has several), that
    /// world at its default settings; refused, naming the input and the worlds, where several feed
    /// it: there is no default world (choose one: [`Feeder::choosing`]).
    pub fn new(inputs: &[(String, String)]) -> Result<Feeder, String> {
        Feeder::choosing(inputs, &[])
    }

    /// [`Feeder::choosing`] world `world` for every input it feeds.
    pub fn of_world(inputs: &[(String, String)], world: &str) -> Result<Feeder, String> {
        let chosen: Vec<(String, String)> = inputs.iter().map(|i| (i.0.clone(), world.to_string())).collect();
        Feeder::choosing(inputs, &chosen)
    }

    /// [`Feeder::new`], an input `chosen` names (input, world) being fed by that world where it
    /// feeds the input.
    pub fn choosing(inputs: &[(String, String)], chosen: &[(String, String)]) -> Result<Feeder, String> {
        Feeder::among(&crate::worlds(), inputs, chosen)
    }

    /// [`Feeder::choosing`] among the worlds `all` (name, world) only.
    pub fn among(all: &[(&'static str, World)], inputs: &[(String, String)], chosen: &[(String, String)]) -> Result<Feeder, String> {
        let lib = crate::library();
        // The worlds used, by their place in `all`.
        let (mut used, mut worlds, mut fed) = (vec![], vec![], vec![]);
        // Each input's member types (an input of a type of members stands as its members):
        // the world is chosen once per input, among the worlds feeding any of its members.
        let ports: Vec<Option<std::any::TypeId>> =
            inputs.iter().map(|(_, ty)| mr_core::input::stored_type(&lib, ty).ok().map(|p| p.ty)).collect();
        let feeds = |w: usize, j: usize| fed_by(&all[w].1, &inputs[j].0, ports[j]?);
        let mut choice: Vec<(&str, usize)> = vec![];
        for (k, (name, ty)) in inputs.iter().enumerate() {
            if ports[k].is_none() {
                continue;
            }
            let input = name.split('.').next().unwrap_or(name);
            let w = match choice.iter().find(|c| c.0 == input) {
                Some(c) => c.1,
                None => {
                    let of_input = |j: usize| is(&inputs[j].0, input) && ports[j].is_some();
                    let feeding: Vec<usize> = (0..all.len())
                        .filter(|&w| (0..inputs.len()).any(|j| of_input(j) && feeds(w, j).is_some()))
                        .collect();
                    let named = chosen.iter().find(|c| c.0 == input || is(name, &c.0)).map(|c| c.1.as_str());
                    let w = match feeding.iter().find(|&&w| Some(all[w].0) == named) {
                        Some(&w) => w,
                        None => match feeding[..] {
                            [] => continue,
                            [w] => w,
                            _ => {
                                let names: Vec<&str> = feeding.iter().map(|&w| all[w].0).collect();
                                let ty = if input == name { format!(" of type {ty}") } else { String::new() };
                                return Err(format!(
                                    "input node `{input}`{ty} may be fed by several worlds ({}) and none is chosen",
                                    names.join(", ")
                                ));
                            }
                        },
                    };
                    choice.push((input, w));
                    w
                }
            };
            let Some(new) = feeds(w, k) else { continue };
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
        self.fed.iter().any(|f| is(&f.input, input))
    }

    /// The world feeding input `input`.
    pub fn world(&self, input: &str) -> Option<&'static str> {
        self.fed.iter().find(|f| is(&f.input, input)).map(|f| self.worlds[f.world].0)
    }

    /// The settings of the world feeding input `input`: name, default, what it is.
    pub fn settings(&self, input: &str) -> &'static [(&'static str, f64, &'static str)] {
        self.fed.iter().find(|f| is(&f.input, input)).map_or(&[], |f| self.worlds[f.world].1.settings)
    }

    /// Sets `setting` of the world feeding input `input` to `value`; every input it feeds starts
    /// anew (the next value of its changes is the whole world). Refused, saying why, for an
    /// input fed by none or a setting it has not.
    pub fn set(&mut self, input: &str, setting: &str, value: f64) -> Result<(), String> {
        let w = self.fed.iter().find(|f| is(&f.input, input)).ok_or(format!("no input node `{input}` fed by a world"))?.world;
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

    /// The fed inputs as the program holds them now (`inputs`: name, type): where observing
    /// changed the members an input of a type of members stands as, a member gone is fed no
    /// more, and one come is fed by the world chosen for its input (from its first value: the
    /// whole world); the others go on.
    fn follow(&mut self, inputs: &[(String, String)]) {
        let now = |f: &Fed1| inputs.iter().any(|(n, _)| *n == f.input);
        if self.fed.iter().all(now) && inputs.iter().all(|(n, _)| self.fed.iter().any(|f| f.input == *n)) {
            return;
        }
        self.fed.retain(now);
        let lib = crate::library();
        for (name, ty) in inputs {
            if self.fed.iter().any(|f| f.input == *name) {
                continue;
            }
            let input = name.split('.').next().unwrap_or(name);
            let Some(world) = self.fed.iter().find(|f| is(&f.input, input)).map(|f| f.world) else { continue };
            let Ok(port) = mr_core::input::stored_type(&lib, ty) else { continue };
            let Some(new) = fed_by(&self.worlds[world].1, name, port.ty) else { continue };
            self.fed.push(Fed1 { input: name.clone(), element: InputElement::of(ty, &[]), world, new, feed: None });
        }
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
        self.follow(&program.inputs());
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
    /// `program` fed world `world` (at its default settings) at each input node it feeds, any
    /// other input by the one world feeding it ([`Feeder::of_world`]).
    pub fn with(program: Program, world: &str) -> Result<Fed, String> {
        let feeder = Feeder::of_world(&program.inputs(), world)?;
        Ok(Fed::of(program, feeder))
    }

    /// `program` fed by `feeder`, its first frame to come numbered 1.
    pub fn of(program: Program, feeder: Feeder) -> Fed {
        Fed { program, feeder, frames: 0 }
    }

    /// [`Program::next_values`], the worlds and the frame's number fed first; a value an input
    /// refuses fails the frame.
    pub fn frame(&mut self) -> Result<Vec<Output>, Failure> {
        self.fed()?;
        self.program.next_values()
    }

    /// [`Program::next_stored`], the worlds and the frame's number fed first.
    pub fn frame_stored(&mut self) -> Result<Vec<StoredOutput>, Failure> {
        self.fed()?;
        self.program.next_stored()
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
