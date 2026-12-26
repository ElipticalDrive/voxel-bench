//! The topology a program runs over: the units it uses, stated through the API
//! ([`crate::structure`]) as every other object is.
//!
//! A unit is a domain of control: some cores of the machine's CPU (a number of them, or the
//! whole CPU), or the domain of control of a device the system does not run on itself. One rule
//! says what drives every unit, read from the devices it lives on ([`crate::Reach`]) and never
//! from their kind:
//!
//! - A unit living on the device the system itself runs on owns cores of it: as many as it
//!   states ([`UnitSpec::cores`]), of its own; stating none, the whole CPU, which is the same
//!   cores for every unit that does, of every program of the process.
//! - Any other unit owns none. Its work is submitted from the cores of the unit driving it: the
//!   one it states ([`UnitSpec::driver`]), else the default unit; where that owns none, the
//!   whole CPU.
//!
//! Units may together own more cores than the machine has: they run, sharing them as the
//! operating system does, and the program says so, naming both numbers
//! ([`crate::Program::cores_over`]).
//!
//! Units may stand together in the place of one, a work group ([`UnitSpec::members`]): it owns
//! nothing itself, and a node placed on it is run by each member, on its own cores, over a piece
//! of what it reads ([`crate::split`]).
//!
//! A node runs on the unit it is placed on; placed nowhere, on the default unit: the one the
//! program states ([`Topology::default`]), else the whole CPU. No node knows its unit.
//!
//! A unit is part of a machine: this one, or a far one the program names
//! ([`Machine::Far`]), whose address the run gives ([`crate::far`]). Units on one machine share
//! its memory; an edge between units on different machines is a gate with a real far end. A far
//! one may name a fallback ([`Fallback`]), a unit of this machine its nodes run on where it does
//! not answer.
use crate::{Invalid, Library, source::Places};

/// A machine a unit is part of.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Machine {
    /// The one the program runs on.
    #[default]
    This,
    /// Another, by the name the program gives it; where it is, the run says
    /// ([`crate::far::reach`]).
    Far(String),
}

impl Machine {
    /// The name of a far one; `None`: this one.
    pub fn far(&self) -> Option<&str> {
        match self {
            Machine::This => None,
            Machine::Far(name) => Some(name),
        }
    }
}

impl std::fmt::Display for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Machine::This => write!(f, "this machine"),
            Machine::Far(name) => write!(f, "machine `{name}`"),
        }
    }
}

/// A unit as a program states it (see the module's documentation).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitSpec {
    /// Its name in the structure.
    pub name: String,
    /// The machine it is part of.
    pub machine: Machine,
    /// The devices it lives on, by the slots of the run's device configuration.
    pub devices: Vec<String>,
    /// How many cores it owns (`None`: the whole CPU, where it lives on it).
    pub cores: Option<usize>,
    /// The unit driving it (`None`: the default one, where it owns no cores).
    pub driver: Option<String>,
    /// For a work group, the units standing together in it, in the order of their pieces; it
    /// states nothing else (empty: a unit of its own).
    pub members: Vec<String>,
    /// Where the program said it.
    pub places: Places,
}

impl UnitSpec {
    /// Whether it is a work group.
    pub fn is_group(&self) -> bool {
        !self.members.is_empty()
    }

    /// The unit `name` living on `devices`, nothing more stated.
    pub fn on(name: &str, devices: &[&str]) -> UnitSpec {
        UnitSpec { name: name.into(), devices: devices.iter().map(|d| d.to_string()).collect(), ..UnitSpec::default() }
    }
}

/// The unit of this machine that what stands on a far machine runs on where that does not answer
/// ([`crate::far`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fallback {
    /// The far machine, by its name in the program.
    pub machine: String,
    /// The unit, by its name in the structure.
    pub unit: String,
    /// Where the program said it.
    pub places: Places,
}

/// The units a program uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topology {
    /// Its units, in the order they were created.
    pub units: Vec<UnitSpec>,
    /// The unit of the nodes placed nowhere (`None`: the whole CPU).
    pub default: Option<String>,
    /// The fallbacks its far machines name, one at most each.
    pub fallbacks: Vec<Fallback>,
}

impl Topology {
    /// The unit named `name`.
    pub fn unit(&self, name: &str) -> Option<&UnitSpec> {
        self.units.iter().find(|u| u.name == name)
    }

    /// The machine node `node` runs on: its unit's, else the default unit's.
    pub fn machine_of(&self, node: &crate::structure::NodeSpec) -> &Machine {
        static THIS: Machine = Machine::This;
        let unit = node.unit.as_deref().or(self.default.as_deref());
        unit.and_then(|u| self.unit(u)).map_or(&THIS, |u| self.machine(u))
    }

    /// The machine unit `u` is part of: a work group's is its units' (one, else it is refused).
    pub fn machine<'t>(&'t self, u: &'t UnitSpec) -> &'t Machine {
        match u.members.first().and_then(|m| self.unit(m)) {
            Some(member) => &member.machine,
            None => &u.machine,
        }
    }

    /// The far machines it names, each once, in the order of their units.
    pub fn far_machines(&self) -> Vec<&str> {
        let mut out: Vec<&str> = vec![];
        for m in self.units.iter().filter_map(|u| u.machine.far()) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    /// The unit what stands on far machine `machine` runs on where that does not answer; none where
    /// it names none, or one that is refused.
    pub fn fallback(&self, machine: &str) -> Option<&UnitSpec> {
        let named = self.fallbacks.iter().find(|f| f.machine == machine)?;
        self.unit(&named.unit).filter(|u| !u.is_group() && u.machine == Machine::This)
    }

    /// The refusals of its fallbacks, each at its machine.
    fn no_fallbacks(&self) -> Vec<Invalid> {
        let mut out = vec![];
        for (k, Fallback { machine, unit, .. }) in self.fallbacks.iter().enumerate() {
            let mut refuse = |why: String| out.push(Invalid::new(machine, format!("its fallback is unit `{unit}`{why}")));
            if !self.far_machines().contains(&machine.as_str()) {
                refuse(", and no unit is on a machine of this name".into());
            }
            if let Some(first) = self.fallbacks[..k].iter().find(|f| f.machine == *machine) {
                refuse(format!(", and unit `{}` is it already: a machine names one", first.unit));
            }
            match self.unit(unit) {
                None => refuse(", which is not there".into()),
                Some(u) if u.is_group() => refuse(", which is a work group: a fallback is one unit".into()),
                Some(u) if u.machine != Machine::This => {
                    refuse(format!(" on {}: not built: a fallback stands on this machine", u.machine));
                }
                Some(_) => {}
            }
        }
        out
    }

    /// Why `group` is no work group.
    fn no_group(&self, group: &UnitSpec) -> Vec<String> {
        let mut out = vec![];
        if group.cores.is_some() || group.driver.is_some() || !group.devices.is_empty() {
            out.push("a work group owns no cores or devices and has no driver: its units do".into());
        }
        for (k, m) in group.members.iter().enumerate() {
            match self.unit(m) {
                None => out.push(format!("a work group of unit `{m}`, which is not there")),
                Some(u) if u.is_group() => out.push(format!("a work group of `{m}`, which is one itself")),
                Some(_) if group.members[..k].contains(m) => out.push(format!("unit `{m}` is given twice")),
                Some(_) => {}
            }
        }
        // One machine runs a work group's node: its pieces run on its units, all there.
        let mut on = group.members.iter().filter_map(|m| Some((m, &self.unit(m)?.machine)));
        if let Some((first, machine)) = on.next()
            && let Some((other, there)) = on.find(|(_, there)| there != &machine)
        {
            out.push(format!("a work group's units are on one machine: `{first}` is on {machine}, and `{other}` on {there}"));
        }
        out
    }

    /// The cores its units run on, and which each runs on.
    pub(crate) fn driven(&self, lib: &Library, machine: usize) -> Driven {
        let hosts: Vec<&str> = lib.apis().iter().flat_map(|(_, a)| (a.reaches)()).filter(|r| r.host).map(|r| r.device).collect();
        // The device the system runs on: the first an API of the library reaches so.
        let owns = |u: &UnitSpec| hosts.first().is_some_and(|h| u.devices.iter().any(|d| d == h));
        let mut out = Driven { groups: vec![Cores { units: vec![], size: machine }], of: vec![WHOLE; self.units.len()], default: WHOLE, refused: vec![] };
        for (k, u) in self.units.iter().enumerate() {
            let mut refuse = |why: String| out.refused.push(Invalid::new(&u.name, why));
            if u.machine != Machine::This {
                // Its machine runs it: checked there.
                if u.is_group() {
                    refuse("a work group is on no machine of its own: its units are".into());
                }
                continue;
            }
            if u.is_group() {
                self.no_group(u).into_iter().for_each(refuse);
                continue;
            }
            match (owns(u), u.cores, &u.driver) {
                (true, _, Some(d)) => refuse(format!("it runs on cores of its own, so unit `{d}` cannot drive it")),
                (true, Some(0), _) => refuse("a unit owns one core at least".into()),
                (true, Some(n), _) if n > machine => refuse(format!("it is given {n} cores, and there are {machine}")),
                (true, Some(size), _) => {
                    out.of[k] = out.groups.len();
                    out.groups.push(Cores { units: vec![], size });
                }
                (false, Some(_), _) => refuse(format!(
                    "it is given cores, and lives on no device the system runs on (it lives on {})",
                    u.devices.join(", ")
                )),
                _ => {}
            }
        }
        let at = |name: &str| self.units.iter().position(|u| u.name == name);
        if let Some(name) = &self.default {
            match at(name) {
                Some(k) if self.units[k].is_group() => {
                    out.refused.push(Invalid::new(name, "the default unit, and it is a work group: what is placed nowhere is in no pieces"));
                }
                Some(k) => out.default = out.of[k],
                None => out.refused.push(Invalid::new(name, "the default unit, and there is no unit of this name")),
            }
        }
        for (k, u) in self.units.iter().enumerate().filter(|(_, u)| !owns(u) && !u.is_group() && u.machine == Machine::This) {
            out.of[k] = match &u.driver {
                None => out.default,
                Some(d) => match at(d) {
                    Some(by) if owns(&self.units[by]) => out.of[by],
                    found => {
                        let why = if found.is_some() { "owns no cores" } else { "is not there" };
                        out.refused.push(Invalid::new(&u.name, format!("driven by unit `{d}`, which {why}")));
                        WHOLE
                    }
                },
            };
        }
        out.refused.extend(self.no_fallbacks());
        // A default unit owning no cores is driven as it states.
        if let Some(k) = self.default.as_deref().and_then(at) {
            out.default = out.of[k];
        }
        // What waits on a work group's members waits where the first of them runs.
        for (k, u) in self.units.iter().enumerate() {
            if let Some(first) = u.members.first().and_then(|m| at(m)) {
                out.of[k] = out.of[first];
            }
        }
        for (u, &of) in self.units.iter().zip(&out.of).filter(|(u, _)| !u.is_group() && u.machine == Machine::This) {
            out.groups[of].units.push(u.name.clone());
        }
        if self.default.is_none() {
            out.groups[WHOLE].units.push("the default unit".into());
        }
        out
    }
}

/// The group of cores that is the whole CPU.
pub(crate) const WHOLE: usize = 0;

/// A group of cores and the units whose work it runs: those owning it, those it drives.
pub(crate) struct Cores {
    pub(crate) units: Vec<String>,
    pub(crate) size: usize,
}

/// A topology's groups of cores.
pub(crate) struct Driven {
    pub(crate) groups: Vec<Cores>,
    /// Per unit, the group running its work.
    pub(crate) of: Vec<usize>,
    /// The default unit's.
    pub(crate) default: usize,
    pub(crate) refused: Vec<Invalid>,
}

/// What a group of cores ran for a program so far ([`crate::Program::ran_on`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RanOn {
    /// The units whose work it runs: those owning it, those it drives.
    pub units: Vec<String>,
    /// How many cores it is.
    pub cores: usize,
    /// The most threads that ran on it at once.
    pub at_once: usize,
    /// Per node with work run on it, how many calls of its functions it ran, by name.
    pub calls: Vec<(String, u64)>,
}
