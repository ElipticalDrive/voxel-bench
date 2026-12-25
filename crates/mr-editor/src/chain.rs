//! The chain of post effects as the editor holds it: its own setting, not a structure's (no
//! structure file holds it), kept with its other settings ([`crate::prefs::Kept::chain`]). It is
//! the effects, in order, each a library component by its name with its knobs
//! ([`mr_parts::chain::Effect`]), and the structure output it refines where it names one
//! ([`Setting`]); the changes the user makes to it are [`Change`]s, the same from the pane, a
//! script and the kept lines.
use mr_core::{BuiltStructure, Library};
pub use mr_parts::chain::Effect;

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
    /// The structure output of this name refined, or (`None`) the only one of the type refined.
    Refines(Option<String>),
}

impl Change {
    /// Reads `chain-add NAME`, `chain-remove N`, `chain-move N TO`, `chain-knob N KNOB VALUE`
    /// (places counted from 0; the value `-`: back at its default), `chain-refines OUTPUT` (`-`:
    /// the only output of the type refined); `None`: the words are no change of the chain.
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
            ["chain-refines", "-"] => Change::Refines(None),
            ["chain-refines", output] => Change::Refines(Some(output.to_string())),
            _ => return Ok(None),
        }))
    }
}

/// `setting` changed by `change`; refused, unchanged, where a place is beyond its end or a
/// component is not in `lib`. The output named is not held to a structure: the chain runs after
/// every structure opened, and one giving no output of that name refuses it as it runs.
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
        Change::Refines(output) => setting.refines.clone_from(output),
    }
    Ok(())
}

/// The lines keeping `chain`: one `effect NAME KNOB=VALUE ...` per effect, in order, and
/// `refines OUTPUT` where it names the output it refines.
pub fn lines(chain: &Setting) -> String {
    let knobs = |e: &Effect| e.knobs.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>();
    let effects = chain.effects.iter().map(|e| format!("effect {}{}\n", e.component, knobs(e)));
    effects.chain(chain.refines.iter().map(|o| format!("refines {o}\n"))).collect()
}

/// Reads a line [`lines`] wrote into `chain`; `false`: it is no line of the chain's.
pub fn line(chain: &mut Setting, words: &[&str]) -> Result<bool, String> {
    if let ["refines", output] = words {
        chain.refines = Some(output.to_string());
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

/// The outputs of `graph`, by name, each with the name of its type (those of no known node's
/// port left out).
pub fn outputs(graph: &BuiltStructure, lib: &Library) -> Vec<(String, String)> {
    let ty = |end: &mr_core::structure::End| {
        let node = graph.nodes.iter().find(|n| n.id == end.node)?;
        let c = lib.component(&node.component)?;
        c.outputs.iter().find(|o| o.name == end.port).map(|o| o.category_name())
    };
    graph.outputs.iter().filter_map(|(name, end)| Some((name.clone(), ty(end)?))).collect()
}

/// Of `carriers`, the components the chain may take after `graph`: those refining a type one of
/// the structure's outputs is of.
pub fn offered<'a>(carriers: &'a [(&'static str, String)], graph: &BuiltStructure, lib: &Library) -> Vec<&'a (&'static str, String)> {
    let given = outputs(graph, lib);
    carriers.iter().filter(|(_, t)| given.iter().any(|(_, g)| g == t)).collect()
}
