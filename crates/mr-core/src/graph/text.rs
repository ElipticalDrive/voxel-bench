//! Graphs as text: the form the editor keeps its documents in, and nobody else's. A graph is
//! built by a program ([`crate::structure`]); this module goes when the editor edits a
//! program's source.
//!
//! ```text
//! # comment
//! kernel k = dev
//! kernel both = dev,dev1
//! input view : some category x=1 y=2.5
//! node cam = some_camera tilt=1
//! edge view -> cam.pose
//! node prim = primary in k
//! node walk = some_walk in both api some_api on dev1
//! group lit : some members near=prim.near far=walk.far
//! edge cam.camera -> prim.camera
//! edge prim.hits -> shade.hits fuse
//! edge load.chunks -> store.changes async waiting=3
//! edge walk.query -> prim.query gate latency=20 gate latency=5 bandwidth=12.5
//! edge cam.camera -> prim.camera observe rays
//! output shown = shade.out
//! output lit = shade.out lighting=0
//! ```
//!
//! `NAME.value` (or just `NAME`) is an input node's one output, or a whole group. A unit is
//! written with the older word `kernel`; its cores, what drives it, work groups and which unit
//! is the default one the text cannot say. An edge's words stand in this order: its mark, its
//! knobs, `observe NAME`, its gates, each `gate` with its own knobs.
use super::{EdgeSpec, End, GateSpec, Graph, GroupSpec, INPUT_PORT, InputSpec, NodeSpec};
use crate::{KnobDecl, Library, UnitSpec, asynchronous, source::Places};

/// `node.port`; a bare name is an input node's output or a whole group (see [`Graph::parse`]).
fn end(s: &str, line: usize) -> Result<End, String> {
    let (node, port) = s.split_once('.').unwrap_or((s, ""));
    if node.is_empty() {
        return Err(format!("line {line}: `{s}` is not node.port"));
    }
    Ok(End {
        node: node.into(),
        port: port.into(),
    })
}

/// The `name=value` words ending line `line`.
///  A value is a number or the name of a mode `decls` declares for the knob.
fn knobs(words: &[&str], line: usize, decls: &[KnobDecl]) -> Result<Vec<(String, f64)>, String> {
    words
        .iter()
        .map(|k| {
            let (n, v) = k
                .split_once('=')
                .ok_or(format!("line {line}: knob `{k}` is not name=value"))?;
            let v = crate::model::knob_value(decls, n, v).map_err(|e| format!("line {line}: {e}"))?;
            Ok((n.to_string(), v))
        })
        .collect()
}

impl Graph {
    /// The graph `text` says, its knob values numbers.
    pub fn parse(text: &str) -> Result<Graph, String> {
        Graph::parse_with(text, None)
    }

    /// [`Graph::parse`], a value of a knob also written as the name of one of its modes
    /// (`KnobDecl::modes`), as `lib`'s components, edge timings and gates declare them.
    pub fn parse_in(text: &str, lib: &Library) -> Result<Graph, String> {
        Graph::parse_with(text, Some(lib))
    }

    fn parse_with(text: &str, lib: Option<&Library>) -> Result<Graph, String> {
        let mut g = Graph::default();
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let l = raw.split('#').next().unwrap().trim();
            if l.is_empty() {
                continue;
            }
            let words: Vec<&str> = l.split_whitespace().collect();
            match words.as_slice() {
                ["input", name, ":", rest @ ..] if rest.first().is_some_and(|w| !w.contains('=')) => {
                    let words = rest.iter().position(|w| w.contains('=')).unwrap_or(rest.len());
                    g.inputs.push(InputSpec {
                        name: name.to_string(),
                        ty: rest[..words].join(" "),
                        fields: knobs(&rest[words..], line, &[])?,
                        knobs: vec![],
                        places: Places::default(),
                    })
                }
                ["group", name, ":", rest @ ..] if rest.first().is_some_and(|w| !w.contains('=')) => {
                    let words = rest.iter().position(|w| w.contains('=')).unwrap_or(rest.len());
                    let member = |w: &&str| {
                        let (m, from) = w.split_once('=').ok_or(format!("line {line}: member `{w}` is not name=node.port"))?;
                        Ok((m.to_string(), end(from, line)?))
                    };
                    g.groups.push(GroupSpec {
                        name: name.to_string(),
                        ty: rest[..words].join(" "),
                        members: rest[words..].iter().map(member).collect::<Result<_, String>>()?,
                        places: Places::default(),
                    })
                }
                ["kernel", name, "=", devices] => {
                    g.topology.units.push(UnitSpec::on(name, &devices.split(',').collect::<Vec<_>>()));
                }
                ["node", id, "=", component, rest @ ..] => {
                    let (mut unit, mut api, mut device) = (None, None, None);
                    let mut rest = rest;
                    while let [word @ ("in" | "api" | "on"), value, more @ ..] = rest {
                        let place = match *word {
                            "in" => &mut unit,
                            "api" => &mut api,
                            _ => &mut device,
                        };
                        if place.replace(value.to_string()).is_some() {
                            return Err(format!("line {line}: `{word}` given twice"));
                        }
                        rest = more;
                    }
                    let decls = lib.and_then(|l| l.component(component)).map_or(vec![], |c| c.knobs);
                    let ks = knobs(rest, line, &decls)?;
                    g.nodes.push(NodeSpec {
                        id: id.to_string(),
                        component: component.to_string(),
                        knobs: ks,
                        unit,
                        api,
                        on: device
                            .map(|d| d.split(',').map(str::to_string).collect())
                            .unwrap_or_default(),
                        places: Places::default(),
                    });
                }
                ["edge", from, "->", to, rest @ ..] => {
                    // The mark, if any, then the knobs, then the gates, each with its knobs.
                    let own = rest.iter().take_while(|w| **w != "gate").count();
                    let (mut rest, mut gated) = rest.split_at(own);
                    let mut observe = None;
                    if let [before @ .., "observe", name] = rest {
                        observe = Some(name.to_string());
                        rest = before;
                    }
                    if rest.contains(&"observe") {
                        return Err(format!("line {line}: `observe NAME` ends an edge's own words, before its gates"));
                    }
                    let mut gates = vec![];
                    while let ["gate", more @ ..] = gated {
                        let n = more.iter().take_while(|w| **w != "gate").count();
                        gates.push(GateSpec {
                            knobs: knobs(&more[..n], line, crate::gate::KNOBS)?,
                            places: Places::default(),
                        });
                        gated = &more[n..];
                    }
                    let marks = rest.iter().take_while(|w| !w.contains('=')).count();
                    let (mark, set) = rest.split_at(marks);
                    g.edges.push(EdgeSpec {
                        from: end(from, line)?,
                        to: end(to, line)?,
                        fuse: match mark {
                            [] | ["iterated"] | ["late"] | ["async"] => None,
                            ["fuse"] => Some(true),
                            ["apart"] => Some(false),
                            _ => {
                                return Err(format!(
                                    "line {line}: an edge is marked `fuse`, `apart`, `iterated`, `late`, `async` or nothing, before its knobs"
                                ));
                            }
                        },
                        iterated: mark == ["iterated"],
                        late: mark == ["late"],
                        asynchronous: mark == ["async"],
                        knobs: knobs(set, line, if mark == ["async"] { asynchronous::KNOBS } else { &[] })?,
                        gates,
                        observe,
                        places: Places::default(),
                    })
                }
                ["output", name, "=", from] => {
                    g.outputs.push((name.to_string(), end(from, line)?));
                }
                _ => {
                    return Err(format!(
                        "line {line}: expected `input NAME : TYPE [field=value]...`, `kernel NAME = DEVICE[,DEVICE...]`, `node ID = COMPONENT [in UNIT] [api API] [on DEVICE] [knob=value]...`, `group NAME : TYPE [member=A.out]...`, `edge A.out -> B.in [fuse|apart|iterated|late|async] [knob=value]... [observe NAME] [gate [knob=value]...]...` or `output NAME = A.out`"
                    ));
                }
            }
        }
        // A bare name is an input node's output or a whole group; anything else bare is not
        // node.port.
        let bare: Vec<String> = g.inputs.iter().map(|i| &i.name).chain(g.groups.iter().map(|g| &g.name)).cloned().collect();
        let ends = g.edges.iter_mut().flat_map(|e| [&mut e.from, &mut e.to]).chain(g.outputs.iter_mut().map(|(_, e)| e));
        for e in ends.chain(g.groups.iter_mut().flat_map(|g| &mut g.members).map(|(_, e)| e)) {
            if e.port.is_empty() {
                if !bare.contains(&e.node) {
                    return Err(format!("`{}` is not node.port, nor an input node or a group", e.node));
                }
                e.port = INPUT_PORT.into();
            }
        }
        Ok(g)
    }

    /// The text [`Graph::parse`] reads back to the same graph, but for what the text cannot say
    /// of its units (cores, drivers, work groups, the default one), which stands in comments.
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
