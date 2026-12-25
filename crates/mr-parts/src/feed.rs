//! Feeding a program's input nodes from outside, frame by frame, as the program around a structure
//! does: a [`World`]'s one value is split per member the program holds (an input of a type of
//! members stands as its members, `INPUT.PART.PART`), each member given that world's values of
//! it (its changes: what is held first, then what changes; how it looks). Members are found by
//! their type, among several of one type by their path; no part is named. A member nobody reads is
//! not made. A reader made anew while the program runs is given what is held now of an input whose
//! values are changes ([`mr_core::Port::changes`]): the first value joined with every change since.
//! So is a member the program held no more for a while (an edge no longer observed) once it holds
//! it again: its feed went on meanwhile, given to nobody. Whatever gives a member's values is a
//! [`Supplier`]: a shipped world's feed is one, and a program may write its own
//! ([`Feeder::supplying`]).
use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};

use mr_core::{BuiltStructure, ChangesJoin, Failure, InputElement, InputValue, Library, Program, compile::{Output, StoredOutput}};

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

/// What gives an input node its values, one a frame. One whose values are changes
/// ([`mr_core::Port::changes`]) owns what is held: it may hold a world in part, by whatever its
/// Rust hears of (a pose the program copies from an output, a disk), and what stands in the
/// place of an absent part is what it says there. Its readers are never told.
pub trait Supplier: Send {
    /// Its next value, in its stored form: of changes, those since the value before, of the first
    /// value since nothing. One going over to another world gives the departures of the one before
    /// among them.
    fn next(&mut self) -> Vec<u32>;
    /// All its values so far come to, as changes from nothing; the values after go on from it. It
    /// is given to a reader made anew, joined after the newest value: a reader not made anew hears
    /// it too, and what it took away. Asked only of a supplier of changes.
    fn held(&mut self) -> Vec<u32>;
}

/// One input node fed.
struct Fed1 {
    input: String,
    /// What its values are made of: its type, with no parts.
    element: InputElement,
    /// Its port, by which its values are changes or not.
    port: mr_core::Port,
    /// What gives its values, and the world in [`Feeder::worlds`] that is of; `None`: the
    /// program's own.
    supplier: Box<dyn Supplier>,
    world: Option<usize>,
    /// How many values its supplier gave.
    given: usize,
    /// Its newest value, where that is changes and not the first: some reader may not have had it.
    newest: Vec<u32>,
    /// Its next value is all that is held then: a reader's state started over.
    anew: bool,
    /// The program holds it no more: its feed goes on, given to nobody ([`Feeder::follow`]).
    gone: bool,
}

/// The supplier of a world's member: its feed at the world's settings, what is held kept as the
/// feed's first value, made again where it is asked for, and the changes since.
struct OfWorld {
    new: crate::NewFeed,
    settings: Vec<f64>,
    /// The feed under way; `None`: its next value is its first.
    feed: Option<crate::Feed>,
    /// Of an input whose values are changes, what its readers hold beyond its first value.
    held: Option<Held>,
}

/// What the readers of an input whose values are changes hold beyond its first value: the
/// changes given since. A reader made anew is given the first value and these joined; so may one
/// that was not, which ends as it was: an element taken away since stands there as taken away.
struct Held {
    join: ChangesJoin,
    between: fn(from: &[u32], to: &[u32]) -> Vec<u32>,
    /// The changes given, oldest first, none empty: all but the newest settled now and then
    /// into what differs from the first value ([`Held::take`]).
    later: Vec<Vec<u32>>,
    /// The words of the first value, and those the changes had when last settled.
    first: usize,
    settled: usize,
    /// What was held of the world before, until the first value is given.
    before: Vec<u32>,
}

impl Held {
    /// Of an input held as `port`, its readers holding `before`; `None` where its values are no
    /// changes.
    fn of(port: &mr_core::Port, before: Vec<u32>) -> Option<Held> {
        let join = port.changes?;
        let between = crate::between().into_iter().find(|b| b.ty == port.ty).map(|b| b.changes);
        let unsaid = || panic!("`{}`: a type of changes a world feeds states `between()`", port.ty_name);
        let between = between.unwrap_or_else(unsaid);
        Some(Held { join, between, later: vec![], first: 0, settled: 0, before })
    }

    /// All held now, as one value: `first` and every change since.
    fn now(&self, first: &[u32]) -> Vec<u32> {
        let all: Vec<&[u32]> = std::iter::once(first).chain(self.later.iter().map(Vec::as_slice)).collect();
        let mut now = vec![];
        (self.join)(&all, &mut now);
        now
    }

    /// The feed begins with `first`: the value to give, which also takes away what readers hold
    /// of the world before.
    fn begin(&mut self, first: Vec<u32>) -> Vec<u32> {
        let before = std::mem::take(&mut self.before);
        (self.first, self.settled) = (first.len(), 0);
        self.later = if before.is_empty() { vec![] } else { vec![(self.between)(&before, &first)] };
        self.later.retain(|v| !v.is_empty());
        if self.later.is_empty() { first } else { self.now(&first) }
    }

    /// Takes in the change `value`, just given. Once the changes before it hold more words than
    /// the first value and twice what they had when last settled, they become what differs from
    /// the first value (`first` makes it): what is held stays within that, however many were
    /// given, and settling costs about as much as the changes did. The newest stands whole, as
    /// readers may not have had it: it may take away what the first value never held.
    fn take(&mut self, value: &[u32], first: impl FnOnce() -> Vec<u32>) {
        if value.is_empty() {
            return;
        }
        if self.later.iter().map(Vec::len).sum::<usize>() > self.first + 2 * self.settled {
            let first = first();
            let differing = (self.between)(&first, &self.now(&first));
            self.settled = differing.len();
            self.later = vec![differing];
            self.later.retain(|v| !v.is_empty());
        }
        self.later.push(value.to_vec());
    }
}

impl Supplier for OfWorld {
    fn next(&mut self) -> Vec<u32> {
        let Some(feed) = &mut self.feed else {
            let first = self.feed.insert((self.new)(&self.settings))();
            return match &mut self.held {
                Some(held) => held.begin(first),
                None => first,
            };
        };
        let value = feed();
        if let Some(held) = &mut self.held {
            held.take(&value, || (self.new)(&self.settings)());
        }
        value
    }

    fn held(&mut self) -> Vec<u32> {
        let held = self.held.as_ref().expect("asked of changes only");
        if self.feed.is_some() { held.now(&(self.new)(&self.settings)()) } else { held.before.clone() }
    }
}

/// The supplier of `world`'s member the input node `name`, held as `port`, is, at the settings
/// `settings`, its readers holding `before` of another; `None` where the world has no such member.
fn supplier(world: &World, name: &str, port: &mr_core::Port, settings: &[f64], before: Vec<u32>) -> Option<Box<dyn Supplier>> {
    let new = fed_by(world, name, port.ty)?;
    Some(Box::new(OfWorld { new, settings: settings.to_vec(), feed: None, held: Held::of(port, before) }))
}

impl Fed1 {
    /// Input `input` of type `ty`, held as `port`, fed by `supplier`, of world `world`.
    fn of(input: &str, ty: &str, port: mr_core::Port, supplier: Box<dyn Supplier>, world: Option<usize>) -> Fed1 {
        let (input, element) = (input.into(), InputElement::of(ty, &[]));
        Fed1 { input, element, port, supplier, world, given: 0, newest: vec![], anew: false, gone: false }
    }

    /// Its next value; all that is held then, where a reader's state started over.
    fn next(&mut self) -> Vec<u32> {
        let value = self.supplier.next();
        // A first value is all that is held.
        let first = self.given == 0;
        self.given += 1;
        let anew = std::mem::take(&mut self.anew);
        if first || self.port.changes.is_none() {
            return value;
        }
        self.newest = value;
        if anew { self.held() } else { self.newest.clone() }
    }

    /// All its readers hold now, as one value: its first value where it gave none; `None` of an
    /// input whose values are no changes (the program holds its value whole).
    fn now(&mut self) -> Option<Vec<u32>> {
        if self.given == 0 {
            return Some(self.next());
        }
        self.anew = false;
        self.port.changes.is_some().then(|| self.held())
    }

    /// All held, as changes for a reader made anew and for one that heard all but the newest.
    fn held(&mut self) -> Vec<u32> {
        let (join, held) = (self.port.changes.expect("asked of changes only"), self.supplier.held());
        let mut all = vec![];
        join(&[&self.newest, &held], &mut all);
        all
    }
}

/// A structure whose views ask for what the worlds fed to it use ([`Feeder::asked`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// The structure, each feature a view says nothing of asked for (1) where a world uses it,
    /// else not (0); what a view says stays.
    pub structure: BuiltStructure,
    /// Each world fed, by name, with the features it uses at its settings.
    pub uses: Vec<(&'static str, BTreeSet<&'static str>)>,
    /// What is asked for that no view said: input node, feature.
    pub requested: Vec<(String, &'static str)>,
    /// What a world uses and a view says it does without: input node, feature.
    pub left_out: Vec<(String, &'static str)>,
}

impl Asked {
    /// `structure` as it stands, no world fed to it.
    pub fn bare(structure: &BuiltStructure) -> Asked {
        Asked { structure: structure.clone(), ..Asked::default() }
    }

    /// Whether a world fed uses `feature`.
    pub fn used(&self, feature: &str) -> bool {
        self.uses.iter().any(|u| u.1.contains(feature))
    }

    /// The worlds fed using `feature`, by name.
    pub fn using(&self, feature: &str) -> String {
        self.uses.iter().filter(|u| u.1.contains(feature)).map(|u| u.0).collect::<Vec<_>>().join(", ")
    }

    /// What each world uses and what of it is left out, a line each.
    pub fn said(&self) -> Vec<String> {
        let list = |all: &BTreeSet<&str>| if all.is_empty() { "no feature".into() } else { all.iter().copied().collect::<Vec<_>>().join(", ") };
        let uses = self.uses.iter().map(|(world, all)| format!("world `{world}` uses {}", list(all)));
        let without = self.left_out.iter().map(|(view, f)| format!("left out: {f}, which `{view}` says it does without"));
        uses.chain(without).collect()
    }

    /// Of the refusals `reasons`, how to go without what no view said and they name; `None`: they
    /// name none.
    pub fn without(&self, reasons: &[mr_core::Invalid]) -> Option<String> {
        let named = |f: &str| reasons.iter().any(|r| r.reason.contains(&format!("`{f}`")));
        let off: Vec<String> = self.requested.iter().filter(|r| named(r.1)).map(|(view, f)| format!("{view}.{f}=0")).collect();
        (!off.is_empty()).then(|| format!("asked for as the world uses it; to go without: {}", off.join(" ")))
    }
}

/// What feeds a program's input nodes: worlds, each with its settings, and suppliers of the
/// program's own.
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

    /// [`Feeder::choosing`] among the worlds `all` (name, world) only; one taken that is refused
    /// for what it declares ([`crate::refused_worlds`]) is refused here, saying so.
    pub fn among(all: &[(&'static str, World)], inputs: &[(String, String)], chosen: &[(String, String)]) -> Result<Feeder, String> {
        let lib = crate::library();
        // The worlds used, by their place in `all`.
        let (mut used, mut worlds, mut fed) = (vec![], vec![], vec![]);
        // Each input's member types (an input of a type of members stands as its members):
        // the world is chosen once per input, among the worlds feeding any of its members.
        let ports: Vec<Option<mr_core::Port>> =
            inputs.iter().map(|(_, ty)| mr_core::input::stored_type(&lib, ty).ok()).collect();
        let feeds = |w: usize, j: usize| fed_by(&all[w].1, &inputs[j].0, ports[j].as_ref()?.ty);
        let mut choice: Vec<(&str, usize)> = vec![];
        for (k, (name, ty)) in inputs.iter().enumerate() {
            let Some(port) = &ports[k] else { continue };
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
            if feeds(w, k).is_none() {
                continue;
            }
            let world = match used.iter().position(|&u| u == w) {
                Some(at) => at,
                None => {
                    if let Some(refused) = crate::refused_worlds(&all[w..=w]).pop() {
                        return Err(refused);
                    }
                    used.push(w);
                    let (name, world) = &all[w];
                    worlds.push((*name, world.clone(), world.defaults()));
                    worlds.len() - 1
                }
            };
            let (_, of, settings) = &worlds[world];
            let supplier = supplier(of, name, port, settings, vec![]).expect("it feeds the input");
            fed.push(Fed1::of(name, ty, port.clone(), supplier, Some(world)));
        }
        Ok(Feeder { worlds, fed })
    }

    /// Feeds input `input` (name, type; of a type of members, one of them, as
    /// [`Program::inputs`] names it) by `supplier`, the program's own, in place of a world's
    /// member. Refused, saying why, for a type no input is of, and for one whose changes another
    /// supplier began: its readers hold them.
    pub fn supplying(&mut self, input: &(String, String), supplier: Box<dyn Supplier>) -> Result<(), String> {
        let (name, ty) = input;
        let port = mr_core::input::stored_type(&crate::library(), ty)?;
        let at = self.fed.iter().position(|f| f.input == *name);
        if at.is_some_and(|k| self.fed[k].given > 0) && port.changes.is_some() {
            return Err(format!("the changes of input node `{name}` were begun by another supplier"));
        }
        let fed = Fed1::of(name, ty, port, supplier, None);
        match at {
            Some(k) => self.fed[k] = fed,
            None => self.fed.push(fed),
        }
        Ok(())
    }

    /// The world, by its place in `worlds`, feeding input `input` or a member of it.
    fn world_of(&self, input: &str) -> Option<usize> {
        self.fed.iter().filter(|f| is(&f.input, input)).find_map(|f| f.world)
    }

    /// `structure`, of `lib`, its views asking for what the worlds fed use, at their settings: for
    /// each input whose type states features ([`mr_core::Parts::stated`](field@mr_core::Parts::stated)),
    /// each it says nothing of is asked for where a world uses it, whether the structure
    /// supports it or not (one that does not is then refused, naming it), else not. The one place
    /// that default is made: whoever chooses the worlds compiles what this gives.
    pub fn asked(&self, structure: &BuiltStructure, lib: &Library) -> Asked {
        let uses = self.worlds.iter().map(|(name, world, set)| (*name, world.features_at(set))).collect();
        let mut asked = Asked { uses, ..Asked::bare(structure) };
        let mut inputs = std::mem::take(&mut asked.structure.inputs);
        for i in &mut inputs {
            let parts = mr_core::input::stored_type(lib, &i.ty).ok().and_then(|p| p.parts);
            for &f in parts.map_or(&[][..], |p| p.stated) {
                let used = asked.used(f);
                match i.fields.iter().rev().find(|g| g.0 == f).map(|g| g.1) {
                    None => {
                        i.fields.push((f.into(), f64::from(u8::from(used))));
                        asked.requested.extend(used.then(|| (i.name.clone(), f)));
                    }
                    Some(said) => asked.left_out.extend((used && said == 0.0).then(|| (i.name.clone(), f))),
                }
            }
        }
        asked.structure.inputs = inputs;
        asked
    }

    /// Whether input `input` is fed.
    pub fn feeds(&self, input: &str) -> bool {
        self.fed.iter().any(|f| !f.gone && is(&f.input, input))
    }

    /// The world feeding input `input`.
    pub fn world(&self, input: &str) -> Option<&'static str> {
        self.world_of(input).map(|w| self.worlds[w].0)
    }

    /// The settings of the world feeding input `input`.
    pub fn settings(&self, input: &str) -> &'static [mr_core::KnobDecl] {
        self.world_of(input).map_or(&[], |w| self.worlds[w].1.settings)
    }

    /// Sets `setting` of the world feeding input `input` to `value`, on its
    /// steps ([`mr_core::KnobDecl::rounded`]); every input it feeds starts
    /// anew (the next value of its changes is the whole of the new world, and takes away what
    /// readers hold of the one before). Refused, saying why, for an input fed by none or a
    /// setting it has not.
    pub fn set(&mut self, input: &str, setting: &str, value: f64) -> Result<(), String> {
        let w = self.world_of(input).ok_or(format!("no input node `{input}` fed by a world"))?;
        let (_, world, values) = &mut self.worlds[w];
        let Some(i) = world.settings.iter().position(|s| s.name == setting) else {
            let names: Vec<&str> = world.settings.iter().map(|s| s.name).collect();
            return Err(format!("the world feeding `{input}` has no setting `{setting}` (it has: {})", names.join(", ")));
        };
        values[i] = world.settings[i].rounded(value);
        for f in self.fed.iter_mut().filter(|f| f.world == Some(w)) {
            let before = if f.port.changes.is_some() { f.supplier.held() } else { vec![] };
            f.supplier = supplier(world, &f.input, &f.port, values, before).expect("the world feeds the input");
            (f.given, f.newest) = (0, vec![]);
        }
        Ok(())
    }

    /// The readers' state of each fed input of `inputs` started over ([`Program::restarted`]):
    /// where its values are changes, its next value is all that is held then, the first value and
    /// every change since as one. Any other value is whole: its feed goes on.
    pub fn restart_inputs(&mut self, inputs: &[String]) {
        self.fed.iter_mut().filter(|f| inputs.contains(&f.input)).for_each(|f| f.anew = true);
    }

    /// Each fed input's next value, in its stored form; that of one the program holds no more is
    /// made and given to nobody.
    pub fn values(&mut self) -> Vec<InputValue> {
        let next = |f: &mut Fed1| {
            let value = f.next();
            (!f.gone).then(|| (f.input.clone(), f.element.clone(), value))
        };
        self.fed.iter_mut().filter_map(next).collect()
    }

    /// What is held now of each fed input of `inputs`, whose readers' state started over, in its
    /// stored form, no feed going on: for a frame whose values are made already, in place of
    /// theirs. An input given nothing yet is given its first value; one whose values are no
    /// changes is left out, the program holding its value whole.
    pub fn refed(&mut self, inputs: &[String]) -> Vec<InputValue> {
        let asked = self.fed.iter_mut().filter(|f| !f.gone && inputs.contains(&f.input));
        asked.filter_map(|f| f.now().map(|v| (f.input.clone(), f.element.clone(), v))).collect()
    }

    /// The fed inputs as the program holds them now (`inputs`: name, type): where observing
    /// changed the members an input of a type of members stands as, a member gone is given no
    /// more, its feed going on; back, it is given what is held now, as one whose readers' state
    /// started over ([`Feeder::restart_inputs`]), never its first value again. One come that was
    /// never held is fed by the world chosen for its input as if held from the start: its feed is
    /// brought to where the world's others are, value by value, and what is held then is given.
    /// The others go on.
    fn follow(&mut self, inputs: &[(String, String)]) {
        for f in &mut self.fed {
            let gone = !inputs.iter().any(|(n, _)| *n == f.input);
            f.anew |= f.gone && !gone;
            f.gone = gone;
        }
        if inputs.iter().all(|(n, _)| self.fed.iter().any(|f| f.input == *n)) {
            return;
        }
        let lib = crate::library();
        for (name, ty) in inputs {
            if self.fed.iter().any(|f| f.input == *name) {
                continue;
            }
            let input = name.split('.').next().unwrap_or(name);
            let Some(world) = self.world_of(input) else { continue };
            let Ok(port) = mr_core::input::stored_type(&lib, ty) else { continue };
            let (_, of, settings) = &self.worlds[world];
            let Some(supplier) = supplier(of, name, &port, settings, vec![]) else { continue };
            let mut fed = Fed1::of(name, ty, port, supplier, Some(world));
            let others = self.fed.iter().filter(|f| f.world == Some(world));
            for _ in 0..others.map(|f| f.given).max().unwrap_or(0) {
                fed.next();
            }
            fed.anew = true;
            self.fed.push(fed);
        }
    }

    /// Sets each fed input of `program` to its next value (from the next frame), those whose
    /// readers' state started over ([`Program::restarted`]) given what is held now.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const SIDE: i32 = 8;

    /// A box of cells moving one cell along x a value: the box first, then the cells it enters
    /// and those it leaves; `values[0]` is where it starts.
    fn moving(values: &[f64]) -> crate::Feed {
        let (start, mut at) = (values[0] as i32, None::<i32>);
        Box::new(move || {
            let slab = |x: i32, material: u32| {
                (0..SIDE * SIDE).flat_map(move |i| [x as u32, (i % SIDE) as u32, (i / SIDE) as u32, material])
            };
            let from = at.map_or(start, |x| x + 1);
            match at.replace(from) {
                None => (0..SIDE).flat_map(|x| slab(from + x, 1)).collect(),
                Some(old) => slab(old, 0).chain(slab(old + SIDE, 1)).collect(),
            }
        })
    }

    /// The cells the box fills after `steps` moves from `start`.
    fn filled(start: i32, steps: i32) -> BTreeMap<[u32; 3], u32> {
        let at = move |x: i32| (0..SIDE * SIDE).map(move |i| ([x as u32, (i % SIDE) as u32, (i / SIDE) as u32], 1));
        (0..SIDE).flat_map(|x| at(start + steps + x)).collect()
    }

    /// The member of the library's worlds whose values are changes: its path, its port.
    fn changing() -> (String, mr_core::Port) {
        let members = crate::worlds()[0].1.members();
        members.into_iter().find(|m| m.1.changes.is_some()).map(|m| (m.0, m.1)).expect("a world that changes")
    }

    /// The settings of [`moving`].
    const START: &[mr_core::KnobDecl] = &[crate::setting::count("start", 0.0, (0.0, 100.0), "where")];

    /// The number of each value, from where it starts: a value that is no change.
    fn counting(values: &[f64]) -> crate::Feed {
        let mut at = values[0] as u32;
        Box::new(move || {
            at += 1;
            vec![at]
        })
    }

    /// The first member of the library's worlds whose values are no changes.
    fn whole() -> (String, mr_core::Port) {
        let members = crate::worlds()[0].1.members();
        members.into_iter().find(|m| m.1.changes.is_none()).map(|m| (m.0, m.1)).expect("a world with a value given whole")
    }

    /// The feeder of the members `held` of input `world`: [`moving`] and [`counting`].
    fn feeding(held: &[(String, String)]) -> Feeder {
        let feed: Member = |path| match path {
            _ if path == changing().0 => Some(moving as crate::NewFeed),
            _ if path == whole().0 => Some(counting as crate::NewFeed),
            _ => None,
        };
        let (_, one) = crate::worlds().swap_remove(0);
        let world = World { settings: START, feed, small: &[], ..one };
        Feeder::among(&[("moving", world)], held, &[]).unwrap()
    }

    /// The feeder of [`moving`] alone, as that member of input `world`.
    fn feeder() -> Feeder {
        feeding(&[(all().remove(0), changing().1.category_name())])
    }

    /// A reader of changes: the cells it holds, `values` heard.
    #[derive(Default)]
    struct Reader(BTreeMap<[u32; 3], u32>);
    impl Reader {
        fn hear(&mut self, values: &[InputValue]) {
            for c in values.iter().flat_map(|v| v.2.as_chunks::<4>().0) {
                match c[3] {
                    0 => self.0.remove(&[c[0], c[1], c[2]]),
                    m => self.0.insert([c[0], c[1], c[2]], m),
                };
            }
        }
    }

    fn all() -> Vec<String> {
        vec![format!("world.{}", changing().0)]
    }

    #[test]
    fn a_reader_made_anew_ends_as_one_that_was_not_however_long_the_feed() {
        let (mut feeder, mut kept) = (feeder(), Reader::default());
        // The feeder's supplier of it, seen from inside.
        let held = Held::of(&changing().1, vec![]);
        let mut beside = OfWorld { new: moving, settings: vec![0.0], feed: None, held };
        let (first, moved) = ((SIDE * SIDE * SIDE * 4) as usize, (2 * SIDE * SIDE * 4) as usize);
        for step in 0..3000 {
            if step % 7 == 3 {
                feeder.restart_inputs(&all());
                let (now, mut anew) = (feeder.values(), Reader::default());
                kept.hear(&now);
                anew.hear(&now);
                assert_eq!(anew.0, filled(0, step), "made anew at step {step}");
            } else {
                kept.hear(&feeder.values());
            }
            assert_eq!(kept.0, filled(0, step), "kept, step {step}");
            // What differs from the first value: the first box gone and the box now.
            beside.next();
            let held: usize = beside.held.as_ref().unwrap().later.iter().map(Vec::len).sum();
            assert!(held <= first + 2 * (2 * first) + 2 * moved, "{held} words held at step {step}");
        }
    }

    /// A member the program holds no more for some frames, then again (an edge observed no longer,
    /// then again): it is given what is held now, a reader made with it ending as one that heard
    /// every value, and its feed goes on from there.
    #[test]
    fn a_member_gone_and_back_is_given_what_is_held_now() {
        let (mut feeder, mut kept) = (feeder(), Reader::default());
        let held = [(all().remove(0), changing().1.category_name())];
        (0..3).for_each(|_| kept.hear(&feeder.values()));
        feeder.follow(&[]);
        assert!(!feeder.feeds("world"));
        (0..4).for_each(|_| assert!(feeder.values().is_empty(), "gone, it is given nothing"));
        feeder.follow(&held);
        let (now, mut anew) = (feeder.values(), Reader::default());
        anew.hear(&now);
        kept.hear(&now);
        assert_eq!((&anew.0, &kept.0), (&filled(0, 7), &filled(0, 7)));
        kept.hear(&feeder.values());
        assert_eq!(kept.0, filled(0, 8));
    }

    /// A member held for the first time while the feeds go on (an edge begins to be observed) is
    /// given what one held from the start holds, whether its values are changes or whole, also of
    /// a world set anew since; and its feed goes on from there, value for value.
    #[test]
    fn a_member_first_held_while_running_is_given_what_is_held_now() {
        let of = |m: (String, mr_core::Port)| (format!("world.{}", m.0), m.1.category_name());
        let (moved, counted) = (of(changing()), of(whole()));
        let both = [moved.clone(), counted.clone()];
        for (first, start, steps) in [(&counted, 0, 5), (&moved, 0, 5), (&counted, 50, 2), (&moved, 50, 2), (&counted, 50, 0)] {
            let (mut always, mut late) = (feeding(&both), feeding(std::slice::from_ref(first)));
            let mut kept = Reader::default();
            // The cells of the changes among `values`, and the others.
            let split = |values: Vec<InputValue>| values.into_iter().partition::<Vec<_>, _>(|v| v.0 == moved.0);
            let run = |always: &mut Feeder, late: &mut Feeder, kept: &mut Reader, n: usize| {
                (0..n).for_each(|_| {
                    kept.hear(&split(always.values()).0);
                    assert_eq!(late.values().len(), 1);
                });
            };
            if start > 0 {
                run(&mut always, &mut late, &mut kept, 3);
                [&mut always, &mut late].into_iter().for_each(|f| f.set("world", "start", f64::from(start)).unwrap());
            }
            run(&mut always, &mut late, &mut kept, steps);
            late.follow(&both);
            let ((changes, held), (now, given)) = (split(always.values()), split(late.values()));
            kept.hear(&changes);
            assert_eq!(kept.0, filled(start, steps as i32));
            assert!(given == held, "the count, {} held first, {steps} steps from {start}", first.0);
            if *first == counted {
                let mut anew = Reader::default();
                anew.hear(&now);
                assert!(anew.0 == kept.0, "the cells, {steps} steps from {start}");
            }
            let sorted = |f: &mut Feeder| f.values().into_iter().map(|v| (v.0, v.2)).collect::<BTreeMap<_, _>>();
            assert_eq!(sorted(&mut late), sorted(&mut always), "the feeds go on");
        }
    }

    #[test]
    fn what_is_held_now_stands_for_a_value_never_heard() {
        // Where the newest value comes as the changes before it are settled, too.
        for steps in 1..40 {
            let (mut feeder, mut kept) = (feeder(), Reader::default());
            (0..steps).for_each(|_| kept.hear(&feeder.values()));
            feeder.values();
            let now = feeder.refed(&all());
            assert!(feeder.refed(&all()) == now, "asked again, no feed goes on");
            let mut anew = Reader::default();
            anew.hear(&now);
            kept.hear(&now);
            assert_eq!((&anew.0, &kept.0), (&filled(0, steps), &filled(0, steps)), "{steps} steps");
            kept.hear(&feeder.values());
            assert_eq!(kept.0, filled(0, steps + 1), "the feed goes on after {steps} steps");
        }
    }

    /// A setting between its steps is read at the nearest, set before the first value or while
    /// the values go on; one past its range is taken as it is.
    #[test]
    fn a_setting_between_steps_is_read_at_the_nearest() {
        for (said, read) in [(49.6, 50), (50.4, 50), (1000.0, 1000)] {
            let (mut feeder, mut kept) = (feeder(), Reader::default());
            feeder.set("world", "start", said).unwrap();
            kept.hear(&feeder.values());
            assert_eq!(kept.0, filled(read, 0), "{said}");
            feeder.set("world", "start", 7.0).unwrap();
            kept.hear(&feeder.values());
            feeder.set("world", "start", said).unwrap();
            kept.hear(&feeder.values());
            assert_eq!(kept.0, filled(read, 0), "{said}, live");
        }
    }

    #[test]
    fn a_world_set_anew_takes_away_the_one_before() {
        let (mut feeder, mut kept) = (feeder(), Reader::default());
        (0..5).for_each(|_| kept.hear(&feeder.values()));
        // Set twice before a value is given, that value replaced as it is given.
        feeder.set("world", "start", 50.0).unwrap();
        feeder.set("world", "start", 100.0).unwrap();
        feeder.values();
        kept.hear(&feeder.refed(&all()));
        assert_eq!(kept.0, filled(100, 0));
        kept.hear(&feeder.values());
        assert_eq!(kept.0, filled(100, 1));
    }

    #[test]
    fn a_value_that_is_no_change_is_not_given_again() {
        let world = crate::worlds()[0].0;
        let programs = crate::programs().into_iter().map(|p| crate::inputs_of(&p.built().unwrap()));
        let feeders = programs.map(|inputs| Feeder::of_world(&inputs, world).unwrap());
        let both = |f: &Feeder| [true, false].iter().all(|&c| f.fed.iter().any(|f| f.port.changes.is_some() == c));
        let mut feeder = feeders.into_iter().find(both).expect("a program reading changes and more of its world");
        let fed: Vec<String> = feeder.fed.iter().map(|f| f.input.clone()).collect();
        assert_eq!(feeder.refed(&fed).len(), fed.len(), "each its first value");
        let changes: Vec<String> = feeder.fed.iter().filter(|f| f.port.changes.is_some()).map(|f| f.input.clone()).collect();
        let again: Vec<String> = feeder.refed(&fed).into_iter().map(|v| v.0).collect();
        assert!(again == changes, "{again:?} of {fed:?}");
    }
}
