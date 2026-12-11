//! The chain of post effects as the editor holds it: its own setting, not a graph's (no graph
//! file holds it), kept with its other settings ([`crate::prefs::Kept::chain`]). It is the
//! effects, in order, each a library component by its name with its knobs
//! ([`mr_parts::chain::Effect`]); the changes the user makes to it are [`Change`]s, the same from
//! the pane, a script and the kept lines.
use mr_core::{Graph, Library};
pub use mr_parts::chain::Effect;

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
}

impl Change {
    /// Reads `chain-add NAME`, `chain-remove N`, `chain-move N TO`, `chain-knob N KNOB VALUE`
    /// (places counted from 0; the value `-`: back at its default); `None`: the words are no
    /// change of the chain.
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
            _ => return Ok(None),
        }))
    }
}

/// `chain` changed by `change`; refused, unchanged, where a place is beyond its end or a
/// component is not in `lib`.
pub fn apply(chain: &mut Vec<Effect>, change: &Change, lib: &Library) -> Result<(), String> {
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
    }
    Ok(())
}

/// The lines keeping `chain`: one `effect NAME KNOB=VALUE ...` per effect, in order.
pub fn lines(chain: &[Effect]) -> String {
    let knobs = |e: &Effect| e.knobs.iter().map(|(k, v)| format!(" {k}={v}")).collect::<String>();
    chain.iter().map(|e| format!("effect {}{}\n", e.component, knobs(e))).collect()
}

/// Reads a line [`lines`] wrote; `None`: it is no effect's.
pub fn line(words: &[&str]) -> Result<Option<Effect>, String> {
    let ["effect", name, knobs @ ..] = words else { return Ok(None) };
    let mut effect = Effect::new(name, &[]);
    for k in knobs {
        let (knob, v) = k.split_once('=').ok_or(format!("`{k}` is no KNOB=VALUE"))?;
        let v = v.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("`{v}` is not a number"))?;
        effect.knobs.push((knob.into(), v));
    }
    Ok(Some(effect))
}

/// Every component of `lib` a chain may hold, by name, with the type of its output carrying an
/// input ([`mr_parts::chain::carried`]): the effect refines a value of that type.
pub fn carriers(lib: &Library) -> Vec<(&'static str, String)> {
    let carried = |n: &str| lib.component(n).and_then(|c| mr_parts::chain::carried(&c).map(|o| o.category_name()));
    lib.components().iter().filter_map(|(n, _)| Some((*n, carried(n)?))).collect()
}

/// Of `carriers`, the components the chain may take after `graph`: those refining a type one of
/// the graph's outputs is of.
pub fn offered<'a>(carriers: &'a [(&'static str, String)], graph: &Graph, lib: &Library) -> Vec<&'a (&'static str, String)> {
    let given: Vec<String> = graph
        .outputs
        .iter()
        .filter_map(|(_, end)| {
            let node = graph.nodes.iter().find(|n| n.id == end.node)?;
            let c = lib.component(&node.component)?;
            c.outputs.iter().find(|o| o.name == end.port).map(|o| o.category_name())
        })
        .collect();
    carriers.iter().filter(|(_, t)| given.contains(t)).collect()
}
