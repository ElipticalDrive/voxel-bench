//! The chain of post effects as the editor holds it: its own setting, not a structure's (no
//! structure file holds it), kept with its other settings ([`crate::prefs::Kept::chain`]). It is
//! the effects, in order, each a library component by its name with its knobs and its place
//! ([`mr_parts::chain::Effect`]), and the structure output it refines where it names one
//! ([`Setting`]); the changes the user makes to it are [`Change`]s, the same from the pane, a
//! script and the kept lines.
use mr_core::{BuiltStructure, Library, structure::End};
pub use mr_parts::chain::{Effect, outputs};

/// The chain as the editor holds it: its effects, in order, and the structure output it refines by
/// name (`None`: the only output of the type its first effect refines).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub effects: Vec<Effect>,
    pub refines: Option<String>,
}

/// The chain holding nothing, the setting of a [`crate::session::Drive`] by default.
static NONE: Setting = Setting { effects: Vec::new(), refines: None };

impl Default for &Setting {
    fn default() -> Self {
        &NONE
    }
}

/// A change of the chain.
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
    /// The structure output of this name refined, or (`None`) the only one of the type refined.
    Refines(Option<String>),
}

impl Change {
    /// Reads `chain-add NAME`, `chain-remove N`, `chain-move N TO`, `chain-knob N KNOB VALUE`
    /// (places counted from 0; the value `-`: back at its default), `chain-place N UNIT` (`-`: where
    /// the chain puts it), `chain-refines OUTPUT` (`-`: the only output of the type refined);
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
            ["chain-refines", "-"] => Change::Refines(None),
            ["chain-refines", output] => Change::Refines(Some(output.to_string())),
            _ => return Ok(None),
        }))
    }
}

/// `setting` changed by `change`; refused, unchanged, where a place is beyond its end or a
/// component is not in `lib`. The output and the units named are not held to a structure: the chain
/// runs behind every structure opened, and one having none of that name refuses it as it runs.
pub fn apply(setting: &mut Setting, change: &Change, lib: &Library) -> Result<(), String> {
    let chain = &mut setting.effects;
    let len = chain.len();
    let place = |at: usize| if at < len { Ok(at) } else { Err(format!("the chain has no effect at {at} (it holds {len})")) };
    match change {
        Change::Add(name) => {
            lib.component(name).ok_or(format!("no component `{name}`"))?;
            chain.push(Effect::new(name, &[]));
        }
        Change::Remove(at) => drop(chain.remove(place(*at)?)),
        Change::Move(at, to) => {
            let (at, to) = (place(*at)?, place(*to)?);
            let effect = chain.remove(at);
            chain.insert(to, effect);
        }
        Change::Knob(at, knob, value) => {
            let knobs = &mut chain[place(*at)?].knobs;
            knobs.retain(|(k, _)| k != knob);
            knobs.extend(value.map(|v| (knob.clone(), v)));
        }
        Change::Place(at, unit) => {
            let at = place(*at)?;
            chain[at].place.clone_from(unit);
        }
        Change::Refines(output) => setting.refines.clone_from(output),
    }
    Ok(())
}

/// The lines keeping `chain`: one `effect NAME KNOB=VALUE ...` per effect, in order, `effect-place
/// UNIT` after one given a unit, and
/// `refines OUTPUT` where it names the output it refines.
pub fn lines(chain: &Setting) -> String {
    let knobs = |e: &Effect| e.knobs.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>();
    let place = |e: &Effect| e.place.iter().map(|u| format!("effect-place {u}\n")).collect::<String>();
    let effects = chain.effects.iter().map(|e| format!("effect {}{}\n{}", e.component, knobs(e), place(e)));
    effects.chain(chain.refines.iter().map(|o| format!("refines {o}\n"))).collect()
}

/// Reads a line [`lines`] wrote into `chain`; `false`: it is no line of the chain's.
pub fn line(chain: &mut Setting, words: &[&str]) -> Result<bool, String> {
    if let ["refines", output] = words {
        chain.refines = Some(output.to_string());
        return Ok(true);
    }
    if let ["effect-place", unit] = words {
        chain.effects.last_mut().ok_or("a place of no effect")?.place = Some(unit.to_string());
        return Ok(true);
    }
    let ["effect", name, knobs @ ..] = words else { return Ok(false) };
    let mut effect = Effect::new(name, &[]);
    for k in knobs {
        let (knob, v) = k.split_once('=').ok_or(format!("`{k}` is no KNOB=VALUE"))?;
        let v = v.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("`{v}` is not a number"))?;
        effect.knobs.push((knob.into(), v));
    }
    chain.effects.push(effect);
    Ok(true)
}

/// Every component of `lib` a chain may hold, by name, with the type of its output carrying an
/// input ([`mr_parts::chain::carried`]): the effect refines a value of that type.
pub fn carriers(lib: &Library) -> Vec<(&'static str, String)> {
    let carried = |n: &str| lib.component(n).and_then(|c| mr_parts::chain::carried(&c).map(|o| o.category_name()));
    lib.components().iter().filter_map(|(n, _)| Some((*n, carried(n)?))).collect()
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
