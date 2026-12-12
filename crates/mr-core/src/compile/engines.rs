//! The run's devices and APIs, and which of them each node runs on.

use std::sync::Arc;

use crate::{Invalid, Library, backend::{ApiFacts, Backend}, model::{Domain, Out, Write}};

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
    pub(super) backend: Arc<dyn Backend>,
}

impl Engine {
    /// `the API on the device`, for messages.
    pub(super) fn on(&self) -> String {
        format!("`{}` on `{}`", self.api, self.device)
    }
}

/// The devices and APIs (indices) node `spec` runs on in a kernel of `kernel`'s devices: as it
/// states them, each defaulting only where one choice exists; one pair per device it names
/// (several split it), or one among all of its kernel's.
pub(super) fn choose(
    lib: &Library,
    devices: &Devices,
    kernel: &[usize],
    spec: &crate::graph::NodeSpec,
    decl: &crate::Component,
) -> Result<Vec<(usize, usize)>, Invalid> {
    let wrong = |e: String| Invalid::new(&spec.id, e);
    if kernel.is_empty() {
        return Err(wrong("its kernel has no device (no API of the library reaches the host)".into()));
    }
    if spec.on.is_empty() {
        return choose_among(lib, devices, kernel.to_vec(), spec, decl).map(|c| vec![c]);
    }
    let mut chosen = vec![];
    for d in &spec.on {
        let Some(&i) = kernel.iter().find(|&&i| devices.slots[i].name == d) else {
            return Err(wrong(format!("device `{d}` is not one of its kernel's")));
        };
        if chosen.iter().any(|&(c, _)| c == i) {
            return Err(wrong(format!("device `{d}` given twice")));
        }
        chosen.push(choose_among(lib, devices, vec![i], spec, decl)?);
    }
    Ok(chosen)
}

/// The device and API (indices) among devices `ds` for node `spec`.
fn choose_among(
    lib: &Library,
    devices: &Devices,
    ds: Vec<usize>,
    spec: &crate::graph::NodeSpec,
    decl: &crate::Component,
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
            "no device of its kernel"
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
        ([], _) => Err(Invalid::unfit(
            &spec.id,
            format!("`{}` has code in none of the APIs of its kernel's devices ({})", spec.component, described(&ds)),
        )),
        (many, _) => Err(wrong(format!(
            "several back ends fit; say which with `api` or `on` ({})",
            many.iter()
                .map(|&(d, a)| format!("`{}` on `{}`", lib.apis()[a].0, devices.slots[d].name))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Whether a node of component `c` can be split across devices: every function it runs is
/// per index of a grid (each call's result depends on its own index only, so shares of the
/// rows can run anywhere) and writes no state, and each output can be joined through its
/// stored form.
pub(super) fn splits(c: &crate::Component) -> Result<(), String> {
    for f in &c.functions {
        let per_index = matches!(f.domain, Domain::Grid(_))
            && !f.writes_state()
            && f.writes
                .iter()
                .all(|w| matches!(w, Write::Output { how: Out::One, .. }));
        if f.domain != Domain::Open && !per_index {
            return Err(format!(
                "is split across devices, and `{}` is not a function over a grid writing one value per index and no state",
                f.name
            ));
        }
        for w in &f.writes {
            if let Write::Output {
                port,
                how: Out::One,
            } = *w
                && c.outputs[port].stored.is_none()
            {
                return Err(format!(
                    "is split across devices, and its output {} has no stored form to join the shares",
                    c.outputs[port].category_name()
                ));
            }
        }
    }
    Ok(())
}
