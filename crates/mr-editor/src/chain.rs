//! The chain of post effects as the editor holds it: its own setting, not a structure's (no
//! structure file holds it), kept with its other settings ([`crate::prefs::Kept::chain`]). It is
//! the effects, in order, each a library component by its name with its knobs and its place
//! ([`mr_parts::chain::Effect`]), the step closing it, which brings the picture to the view's size
//! and is always there, and the structure output it refines where it names one ([`Setting`]); the changes the user makes to it are [`Change`]s, the same from the pane, a
//! script and the kept lines.
use mr_core::{BuiltStructure, Library, structure::End};
pub use mr_parts::chain::{Effect, closing, outputs};

/// The chain as the editor holds it: its effects, in order, the step closing it (`None`: the first
/// component that can, [`closing`]), and the structure output it refines by name (`None`: the only
/// output of the type its first effect refines).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub effects: Vec<Effect>,
    pub closing: Option<Effect>,
    pub refines: Option<String>,
}

/// The chain holding nothing, the setting of a [`crate::session::Drive`] by default.
static NONE: Setting = Setting { effects: Vec::new(), closing: None, refines: None };

impl Default for &Setting {
    fn default() -> Self {
        &NONE
    }
}

impl Setting {
    /// The step closing the chain: the one chosen, or else the first of `lib` that can.
    pub fn last(&self, lib: &Library) -> Option<Effect> {
        self.closing.clone().or_else(|| closing(lib).first().map(|n| Effect::new(n, &[])))
    }

    /// The effect at place `at`, the closing step's being the one after the last effect's.
    fn at(&mut self, at: usize, lib: &Library) -> Result<&mut Effect, String> {
        let len = self.effects.len();
        if at == len
            && let Some(last) = self.last(lib)
        {
            return Ok(self.closing.insert(last));
        }
        self.effects.get_mut(at).ok_or(format!("the chain has no effect at {at} (it holds {len})"))
    }
}

/// A change of the chain. A place is counted from 0, the closing step's the one after the last
/// effect's.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The component of this name at the chain's end, its knobs at their defaults.
    Add(String),
    /// The effect at this place taken out.
    Remove(usize),
    /// The effect at the first place moved to the second.
    Move(usize, usize),
    /// A knob of the effect at this place set, or (`None`) back at its default.
    Knob(usize, String, Option<f64>),
    /// The effect at this place run on the unit of this name, or (`None`) where the chain puts it.
    Place(usize, Option<String>),
    /// The component of this name closing it, its knobs at their defaults, or (`None`) the first
    /// that can.
    Closing(Option<String>),
    /// The structure output of this name refined, or (`None`) the only one of the type refined.
    Refines(Option<String>),
}

impl Change {
    /// Reads `chain-add NAME`, `chain-remove N`, `chain-move N TO`, `chain-knob N KNOB VALUE`
    /// (places counted from 0; the value `-`: back at its default), `chain-place N UNIT` (`-`: where
    /// the chain puts it), `chain-closing NAME` (`-`: the first component that can), `chain-refines OUTPUT` (`-`: the only output of the type refined);
    /// `None`: the words are no change of the chain.
    pub fn parse(words: &[&str]) -> Result<Option<Change>, String> {
        let at = |w: &str| w.parse::<usize>().map_err(|_| format!("`{w}` is no place in the chain"));
        Ok(Some(match words {
            ["chain-add", name] => Change::Add(name.to_string()),
            ["chain-remove", a] => Change::Remove(at(a)?),
            ["chain-move", a, to] => Change::Move(at(a)?, at(to)?),
            ["chain-knob", a, knob, "-"] => Change::Knob(at(a)?, knob.to_string(), None),
            ["chain-knob", a, knob, v] => {
                let v = v.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("`{v}` is not a number"))?;
                Change::Knob(at(a)?, knob.to_string(), Some(v))
            }
            ["chain-place", a, "-"] => Change::Place(at(a)?, None),
            ["chain-place", a, unit] => Change::Place(at(a)?, Some(unit.to_string())),
            ["chain-closing", "-"] => Change::Closing(None),
            ["chain-closing", name] => Change::Closing(Some(name.to_string())),
            ["chain-refines", "-"] => Change::Refines(None),
            ["chain-refines", output] => Change::Refines(Some(output.to_string())),
            _ => return Ok(None),
        }))
    }
}

/// `setting` changed by `change`; refused, unchanged, where a place is beyond its end or a
/// component is not in `lib`, where the closing step would be moved or taken out, and where a
/// component would stand in the place of the closing step that cannot, or among the effects that
/// closes a chain. The output and the units named are not held to a structure: the chain
/// runs behind every structure opened, and one having none of that name refuses it as it runs.
pub fn apply(setting: &mut Setting, change: &Change, lib: &Library) -> Result<(), String> {
    let len = setting.effects.len();
    let place = |at: usize| match at {
        _ if at < len => Ok(at),
        _ if at == len => Err("the step closing the chain stays, last: it brings the picture to the view's size".to_string()),
        _ => Err(format!("the chain has no effect at {at} (it holds {len})")),
    };
    match change {
        Change::Add(name) => {
            lib.component(name).ok_or(format!("no component `{name}`"))?;
            if closing(lib).contains(&name.as_str()) {
                return Err(format!("`{name}` closes a chain: it is chosen as its closing step, not added among its effects"));
            }
            setting.effects.push(Effect::new(name, &[]));
        }
        Change::Remove(at) => drop(setting.effects.remove(place(*at)?)),
        Change::Move(at, to) => {
            let (at, to) = (place(*at)?, place(*to)?);
            let effect = setting.effects.remove(at);
            setting.effects.insert(to, effect);
        }
        Change::Knob(at, knob, value) => {
            let knobs = &mut setting.at(*at, lib)?.knobs;
            knobs.retain(|(k, _)| k != knob);
            knobs.extend(value.map(|v| (knob.clone(), v)));
        }
        Change::Place(at, unit) => setting.at(*at, lib)?.place.clone_from(unit),
        Change::Closing(None) => setting.closing = None,
        Change::Closing(Some(name)) => {
            if !closing(lib).contains(&name.as_str()) {
                return Err(format!("no component `{name}` brings a picture to the view's size"));
            }
            setting.closing = Some(Effect::new(name, &[]));
        }
        Change::Refines(output) => setting.refines.clone_from(output),
    }
    Ok(())
}

/// The lines keeping `chain`: one `effect NAME KNOB=VALUE ...` per effect, in order, `effect-place
/// UNIT` after one given a unit, `closing NAME KNOB=VALUE ...` and `closing-place UNIT` alike where
/// the closing step is chosen, and `refines OUTPUT` where it names the output it refines.
pub fn lines(chain: &Setting) -> String {
    let line = |word: &str, e: &Effect| {
        let knobs = e.knobs.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>();
        let place = e.place.iter().map(|u| format!("{word}-place {u}\n")).collect::<String>();
        format!("{word} {}{knobs}\n{place}", e.component)
    };
    let effects = chain.effects.iter().map(|e| line("effect", e)).chain(chain.closing.iter().map(|e| line("closing", e)));
    effects.chain(chain.refines.iter().map(|o| format!("refines {o}\n"))).collect()
}

/// Reads a line [`lines`] wrote into `chain`; `false`: it is no line of the chain's.
pub fn line(chain: &mut Setting, words: &[&str]) -> Result<bool, String> {
    match words {
        ["refines", output] => chain.refines = Some(output.to_string()),
        ["effect-place", unit] => chain.effects.last_mut().ok_or("a place of no effect")?.place = Some(unit.to_string()),
        ["closing-place", unit] => chain.closing.as_mut().ok_or("a place of no closing step")?.place = Some(unit.to_string()),
        ["effect", name, knobs @ ..] => chain.effects.push(kept(name, knobs)?),
        ["closing", name, knobs @ ..] => chain.closing = Some(kept(name, knobs)?),
        _ => return Ok(false),
    }
    Ok(true)
}

/// The effect of component `name` its line keeps with `knobs`, each `KNOB=VALUE`.
fn kept(name: &str, knobs: &[&str]) -> Result<Effect, String> {
    let mut effect = Effect::new(name, &[]);
    for k in knobs {
        let (knob, v) = k.split_once('=').ok_or(format!("`{k}` is no KNOB=VALUE"))?;
        let v = v.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("`{v}` is not a number"))?;
        effect.knobs.push((knob.into(), v));
    }
    Ok(effect)
}

/// Every component of `lib` a chain may hold among its effects (none that closes it), by name, with the type of its output carrying an
/// input ([`mr_parts::chain::carried`]): the effect refines a value of that type.
pub fn carriers(lib: &Library) -> Vec<(&'static str, String)> {
    let carried = |n: &str| lib.component(n).and_then(|c| mr_parts::chain::carried(&c).map(|o| o.category_name()));
    let closing = closing(lib);
    lib.components().iter().filter(|(n, _)| !closing.contains(n)).filter_map(|(n, _)| Some((*n, carried(n)?))).collect()
}

/// A value the chain needs that no output of the structure gives, and the node outputs an edge
/// of it carries one from, none of which is an output: any of them, added as an output, gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    pub effect: String,
    pub ty: String,
    pub from: Vec<End>,
}

/// What `chain` needs that `graph` could give by an output more, each type once: the type its
/// first effect refines where no output is of it, then every other input of an effect that
/// neither an output nor a view feeding the refined output is of.
pub fn missing(chain: &Setting, graph: &BuiltStructure, lib: &Library) -> Vec<Missing> {
    let given = outputs(graph, lib);
    let parts: Vec<(&str, mr_core::Component)> = chain.effects.iter().filter_map(|e| Some((e.component.as_str(), lib.component(&e.component)?))).collect();
    let Some((first, c)) = parts.first() else { return vec![] };
    let carried = mr_parts::chain::carried;
    let Some(refines) = carried(c).and_then(|o| c.inputs.iter().find(|i| i.name == o.carries[0])) else { return vec![] };
    let refined = match &chain.refines {
        Some(name) => given.iter().find(|(n, _)| n == name),
        None => given.iter().find(|(_, t)| *t == refines.category_name()),
    };
    let mut needed: Vec<(&str, String)> = vec![];
    match refined {
        // Which views feed it is known only once there is an output to refine.
        None if chain.refines.is_none() => needed.push((*first, refines.category_name())),
        None => {}
        Some((name, _)) => {
            let fed = mr_parts::chain::feeding(graph, name);
            let views: Vec<&str> = graph.inputs.iter().filter(|i| fed.contains(&i.name)).map(|i| i.ty.as_str()).collect();
            for (effect, c) in &parts {
                let Some(out) = carried(c) else { continue };
                // Not the value it refines, nor its history.
                for i in c.inputs.iter().filter(|i| i.name != out.carries[0] && i.ty != out.ty) {
                    let ty = i.category_name();
                    let is_given = given.iter().any(|g| g.1 == ty) || views.contains(&ty.as_str());
                    if !is_given && needed.iter().all(|n| n.1 != ty) {
                        needed.push((*effect, ty));
                    }
                }
            }
        }
    }
    let carries = |end: &End, ty: &str| {
        let node = graph.nodes.iter().find(|n| n.id == end.node);
        let c = node.and_then(|n| lib.component(&n.component));
        c.is_some_and(|c| c.outputs.iter().any(|o| o.name == end.port && o.category_name() == ty))
    };
    needed
        .into_iter()
        .map(|(effect, ty)| {
            let mut from: Vec<End> = vec![];
            for e in graph.edges.iter().map(|e| &e.from) {
                if carries(e, &ty) && !from.contains(e) && graph.outputs.iter().all(|o| o.1 != *e) {
                    from.push(e.clone());
                }
            }
            Missing { effect: effect.into(), ty, from }
        })
        .filter(|m| !m.from.is_empty())
        .collect()
}

/// Of `carriers`, the components the chain may take after `graph`: those refining a type one of
/// the structure's outputs is of.
pub fn offered<'a>(carriers: &'a [(&'static str, String)], graph: &BuiltStructure, lib: &Library) -> Vec<&'a (&'static str, String)> {
    let given = outputs(graph, lib);
    carriers.iter().filter(|(_, t)| given.iter().any(|(_, g)| g == t)).collect()
}
