//! A graph in words, for a reader ([`Graph::text`]): written, never read. A graph is built by a
//! program ([`crate::structure`]); graph files and graph text as a form of it are retired.
use super::Graph;
use crate::UnitSpec;

impl Graph {
    /// The graph in words, a line per part, for a reader (what it cannot say of its units,
    /// cores, drivers, work groups, the default one, stands in comments); nothing reads it.
    pub fn text(&self) -> String {
        Text(self).to_string()
    }
}

/// What [`Graph::text`] gives.
struct Text<'a>(&'a Graph);

impl std::fmt::Display for Text<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let knobs = |f: &mut std::fmt::Formatter, ks: &[(String, f64)]| ks.iter().try_for_each(|(n, v)| write!(f, " {n}={v}"));
        for i in &self.0.inputs {
            write!(f, "input {} : {}", i.name, i.ty)?;
            knobs(f, &i.fields)?;
            writeln!(f)?;
        }
        for u in self.0.topology.units.iter().filter(|u| !u.is_group()) {
            writeln!(f, "kernel {} = {}", u.name, u.devices.join(","))?;
        }
        // Said to a reader; the text does not read back to it.
        for beyond in self.0.topology.units.iter().filter_map(UnitSpec::beyond_text) {
            writeln!(f, "# not said by graph text: {beyond}")?;
        }
        if let Some(name) = &self.0.topology.default {
            writeln!(f, "# not said by graph text: the default unit is {name}")?;
        }
        for n in &self.0.nodes {
            write!(f, "node {} = {}", n.id, n.component)?;
            if let Some(k) = &n.unit {
                write!(f, " in {k}")?;
            }
            if let Some(a) = &n.api {
                write!(f, " api {a}")?;
            }
            if !n.on.is_empty() {
                write!(f, " on {}", n.on.join(","))?;
            }
            knobs(f, &n.knobs)?;
            writeln!(f)?;
        }
        for g in &self.0.groups {
            write!(f, "group {} : {}", g.name, g.ty)?;
            g.members.iter().try_for_each(|(m, from)| write!(f, " {m}={from}"))?;
            writeln!(f)?;
        }
        for e in &self.0.edges {
            write!(f, "edge {} -> {}", e.from, e.to)?;
            let mark = match e.fuse {
                Some(true) => " fuse",
                Some(false) => " apart",
                None if e.iterated => " iterated",
                None if e.late => " late",
                None if e.asynchronous => " async",
                None => "",
            };
            write!(f, "{mark}")?;
            knobs(f, &e.knobs)?;
            if let Some(name) = &e.observe {
                write!(f, " observe {name}")?;
            }
            for g in &e.gates {
                write!(f, " gate")?;
                knobs(f, &g.knobs)?;
            }
            writeln!(f)?;
        }
        for (name, end) in &self.0.outputs {
            write!(f, "output {name} = {end}")?;
            writeln!(f)?;
        }
        Ok(())
    }
}
