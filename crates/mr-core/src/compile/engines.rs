//! The run's devices and APIs, and which of them each node runs on.

use std::sync::Arc;

use crate::{Invalid, Library, backend::{ApiFacts, Backend}, model::{Combine, Domain, Out, Write}};

/// A slot of the run's device configuration and the APIs (indices into the library's) that
/// can run on it.
pub(super) struct DeviceSlot {
    pub(super) name: &'static str,
    apis: Vec<usize>,
}

/// The run's device configuration: every device slot some API of the library reaches on this
/// host, and the host's own.
pub(super) struct Devices {
    pub(super) slots: Vec<DeviceSlot>,
    pub(super) host: Option<usize>,
}

impl Devices {
    pub(super) fn of(lib: &Library) -> Devices {
        let mut d = Devices {
            slots: vec![],
            host: None,
        };
        for (a, (_, api)) in lib.apis().iter().enumerate() {
            for reach in (api.reaches)() {
                let i = match d.slots.iter().position(|s| s.name == reach.device) {
                    Some(i) => i,
                    None => {
                        d.slots.push(DeviceSlot {
                            name: reach.device,
                            apis: vec![],
                        });
                        d.slots.len() - 1
                    }
                };
                d.slots[i].apis.push(a);
                if reach.host && d.host.is_none() {
                    d.host = Some(i);
                }
            }
        }
        d
    }
}

/// A back end opened for this program: an API on a device.
#[derive(Clone)]
pub(crate) struct Engine {
    pub(super) device: &'static str,
    pub(super) api: &'static str,
    pub(super) facts: ApiFacts,
    /// Its extension's code of the forms of types ([`crate::ApiDecl::forms`]).
    pub(super) forms: &'static [(&'static str, crate::FormCode)],
    /// Its extension's code of the combines types state ([`crate::ApiDecl::combines`]).
    pub(super) combines: &'static [(&'static str, crate::CombineCode)],
    pub(super) backend: Arc<dyn Backend>,
}

impl Engine {
    /// `the API on the device`, for messages.
    pub(super) fn on(&self) -> String {
        format!("`{}` on `{}`", self.api, self.device)
    }
}

/// The devices and APIs (indices) node `spec` runs on in a unit of `unit`'s devices: as it
/// states them, each defaulting only where one choice exists; one pair per device it names
/// (several split it), or one among all of its unit's. Where its component has code in none of
/// several APIs, the first of them and why it cannot run there, in `unfit`: a refusal if it is used.
pub(super) fn choose(
    lib: &Library,
    devices: &Devices,
    unit: &[usize],
    spec: &crate::structure::NodeSpec,
    decl: &crate::Component,
    unfit: &mut Vec<Invalid>,
) -> Result<Vec<(usize, usize)>, Invalid> {
    let wrong = |e: String| Invalid::new(&spec.id, e);
    if unit.is_empty() {
        return Err(wrong("its unit has no device (no API of the library reaches the host)".into()));
    }
    if spec.on.is_empty() {
        return choose_among(lib, devices, unit.to_vec(), spec, decl, unfit).map(|c| vec![c]);
    }
    let mut chosen = vec![];
    for d in &spec.on {
        let Some(&i) = unit.iter().find(|&&i| devices.slots[i].name == d) else {
            return Err(wrong(format!("device `{d}` is not one of its unit's")));
        };
        if chosen.iter().any(|&(c, _)| c == i) {
            return Err(wrong(format!("device `{d}` given twice")));
        }
        chosen.push(choose_among(lib, devices, vec![i], spec, decl, unfit)?);
    }
    Ok(chosen)
}

/// The device and API (indices) among devices `ds` for node `spec` ([`choose`]).
fn choose_among(
    lib: &Library,
    devices: &Devices,
    ds: Vec<usize>,
    spec: &crate::structure::NodeSpec,
    decl: &crate::Component,
    unfit: &mut Vec<Invalid>,
) -> Result<(usize, usize), Invalid> {
    let wrong = |e: String| Invalid::new(&spec.id, e);
    let described = |ds: &[usize]| {
        ds.iter()
            .map(|&d| {
                let apis: Vec<_> = devices.slots[d]
                    .apis
                    .iter()
                    .map(|&a| lib.apis()[a].0)
                    .collect();
                format!("`{}` supports {}", devices.slots[d].name, apis.join(", "))
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    let mut pairs = vec![];
    for &d in &ds {
        for &a in &devices.slots[d].apis {
            if spec.api.as_deref().is_none_or(|x| x == lib.apis()[a].0) {
                pairs.push((d, a));
            }
        }
    }
    if let (Some(api), true) = (&spec.api, pairs.is_empty()) {
        let which = if !spec.on.is_empty() {
            "its device"
        } else {
            "no device of its unit"
        };
        return Err(wrong(format!("{which} supports API `{api}` ({})", described(&ds))));
    }
    let fitting: Vec<_> = pairs
        .iter()
        .copied()
        .filter(|&(_, a)| lib.has_code(decl, lib.apis()[a].0))
        .collect();
    match (fitting.as_slice(), pairs.as_slice()) {
        ([one], _) | ([], [one]) => Ok(*one),
        ([], several) => {
            let why = format!("`{}` has code in none of the APIs of its unit's devices ({})", spec.component, described(&ds));
            let first = several.first().copied();
            first.inspect(|_| unfit.push(Invalid::unfit(&spec.id, &why))).ok_or_else(|| Invalid::unfit(&spec.id, &why))
        }
        (many, _) => Err(wrong(format!(
            "several back ends fit; say which with `api` or `on` ({})",
            many.iter()
                .map(|&(d, a)| format!("`{}` on `{}`", lib.apis()[a].0, devices.slots[d].name))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Whether a node of component `c` can be split across devices: every function it runs is per index
/// of a grid (each call's result depends on its own index only, so shares of its cells can run
/// anywhere) and writes no state, and the type of each output states its split
/// ([`crate::Splitting`]); none runs its calls in bands ([`crate::FnDecl::band`]). On a work group
/// (`group`), per item of a set too: a piece of one is a set; and an output may be of a split type,
/// its join the one its bundle carries, refused where it carries none ([`crate::split`]). On a work
/// group and across devices alike, a function may scatter: each share writes the whole grid, and
/// the shares join by the scatter's combine through the stored form
/// ([`crate::Combine::join_words`]); refused, by name, where that combine depends on the order
/// values land in, or needs keys the shares do not hand (nearest wins), or the output has no stored
/// form.
pub(super) fn splits(c: &crate::Component, group: bool) -> Result<(), String> {
    let how = if group { "is put on a work group" } else { "is split across devices" };
    let over = if group { "a grid or a set" } else { "a grid" };
    for f in &c.functions {
        if f.band > 1 {
            return Err(format!(
                "{how}, and `{}` runs its calls in bands of {}, which share room and wait for each other on one unit",
                f.name, f.band
            ));
        }
        let per_index = (matches!(f.domain, Domain::Grid(_)) || group && matches!(f.domain, Domain::Items { .. }))
            && !f.writes_state()
            && f.writes
                .iter()
                .all(|w| matches!(w, Write::Output { how: Out::One | Out::Scatter(..), .. }));
        if f.domain != Domain::Open && !per_index {
            return Err(format!(
                "{how}, and `{}` is not a function over {over} writing one value per index or scattering, and no state",
                f.name
            ));
        }
        for w in &f.writes {
            let &Write::Output { port, how: Out::Scatter(combine, _) } = w else { continue };
            let (into, stored) = (c.outputs[port].name, c.outputs[port].stored);
            let why = match (combine, stored.and_then(|s| s.combine)) {
                _ if stored.is_none() => format!("its output `{into}` has no stored form, through which the shares of a scatter join"),
                (Combine::Nearest, _) => format!("`{}` scatters into `{into}` nearest-wins, whose keys its shares do not hand", f.name),
                (Combine::Stated, Some(s)) if s.ordered => {
                    format!("`{}` scatters into `{into}` by `{}`, which depends on the order values land in", f.name, s.name)
                }
                (Combine::Unique | Combine::Stated, _) => continue,
            };
            return Err(format!("{how}, and {why}"));
        }
        for w in &f.writes {
            if let Write::Output {
                port,
                how: Out::One,
            } = *w
                && !group
                && c.outputs[port].splittings.is_empty()
            {
                return Err(format!(
                    "{how}, and its output `{}`: {}",
                    c.outputs[port].name,
                    crate::split::no_split(&c.outputs[port])
                ));
            }
        }
    }
    Ok(())
}
