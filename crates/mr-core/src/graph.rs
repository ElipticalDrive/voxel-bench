//! A graph: nodes (instances of components, with knob values) and edges binding an output to
//! an input, plus the outputs of the whole system. Read from a small text form:
//!
//! ```text
//! # comment
//! kernel k = dev
//! kernel both = dev,dev1
//! node cam = some_camera x=1 y=2.5
//! node prim = primary in k
//! node walk = some_walk in both api some_api on dev1
//! edge cam.camera -> prim.camera
//! edge prim.hits -> shade.hits fuse
//! output image = shade.colour
//! ```
//!
//! A kernel is a domain of separate control living on one or more devices, named by the slots
//! of the run's device configuration: `kernel NAME = DEVICE[,DEVICE...]`. A node without
//! `in KERNEL` is in the default kernel, which lives on the host's device. Inside its kernel a
//! node may state its API (`api NAME`) and, when the kernel has several devices, the device it
//! runs on (`on DEVICE`); each defaults only where there is one choice. A node given several
//! devices (`on DEVICE,DEVICE`) is split across them, each running a share of its calls.
//!
//! Fusion is an input to the compiler, given on the graph: an edge marked `fuse` must be fused
//! (the graph is refused, with the reason, where the general rules do not allow it), one
//! marked `apart` never is, and an unmarked edge is fused where the rules allow. The compiled
//! program shows how every edge came out and why ([`crate::Program::edges`]).
//!
//! Every edge carries its value within the frame. An edge marked `iterated` closes a cycle
//! within the frame: the input it binds takes its other edge's value in the first round and
//! this edge's value, written in the round before, in each round after; the system repeats the
//! functions of the cycle until the edge carries nothing (see [`crate::Program`]). An edge
//! marked `late` carries the value its output had at the end of the previous frame, so a cycle
//! it closes runs once per frame; in the first frame (and after the screen changes) the input
//! takes the empty value of its type. An edge marked `async` is asynchronous: its producer (the
//! nodes joined to its source by other edges) runs on a thread of its own, at its own pace, and
//! the input, which must declare it takes such an edge, holds each value the producer finished
//! in one frame, the frame never waiting for it (see [`crate::Program`]).

#[derive(Clone, Debug, PartialEq)]
pub struct NodeSpec {
    pub id: String,
    pub component: String,
    pub knobs: Vec<(String, f64)>,
    /// The kernel driving it (`None`: the default kernel).
    pub kernel: Option<String>,
    /// The API it runs in (`None`: the only one that fits).
    pub api: Option<String>,
    /// Its devices, among its kernel's (empty: the kernel's only one); several split it.
    pub on: Vec<String>,
}

/// One end of an edge: a node's port by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub node: String,
    pub port: String,
}

impl std::fmt::Display for End {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}", self.node, self.port)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeSpec {
    pub from: End,
    pub to: End,
    /// `Some(true)`: marked `fuse`; `Some(false)`: marked `apart`; `None`: the rules decide.
    pub fuse: Option<bool>,
    /// Marked `iterated`: its value reaches the input in the next round of the frame.
    pub iterated: bool,
    /// Marked `late`: its value reaches the input in the next frame.
    pub late: bool,
    /// Marked `async`: its value reaches the input whenever its producer finishes one.
    pub asynchronous: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    /// Kernels by name, with their devices.
    pub kernels: Vec<(String, Vec<String>)>,
    pub nodes: Vec<NodeSpec>,
    pub edges: Vec<EdgeSpec>,
    /// Named outputs of the system and the output ports they show.
    pub outputs: Vec<(String, End)>,
}

fn end(s: &str, line: usize) -> Result<End, String> {
    let (node, port) = s
        .split_once('.')
        .ok_or(format!("line {line}: `{s}` is not node.port"))?;
    Ok(End {
        node: node.into(),
        port: port.into(),
    })
}

impl Graph {
    pub fn parse(text: &str) -> Result<Graph, String> {
        let mut g = Graph::default();
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let l = raw.split('#').next().unwrap().trim();
            if l.is_empty() {
                continue;
            }
            let words: Vec<&str> = l.split_whitespace().collect();
            match words.as_slice() {
                ["kernel", name, "=", devices] => g.kernels.push((
                    name.to_string(),
                    devices.split(',').map(str::to_string).collect(),
                )),
                ["node", id, "=", component, rest @ ..] => {
                    let (mut kernel, mut api, mut device) = (None, None, None);
                    let mut knobs = rest;
                    while let [word @ ("in" | "api" | "on"), value, more @ ..] = knobs {
                        let place = match *word {
                            "in" => &mut kernel,
                            "api" => &mut api,
                            _ => &mut device,
                        };
                        if place.replace(value.to_string()).is_some() {
                            return Err(format!("line {line}: `{word}` given twice"));
                        }
                        knobs = more;
                    }
                    let mut ks = vec![];
                    for k in knobs {
                        let (n, v) = k
                            .split_once('=')
                            .ok_or(format!("line {line}: knob `{k}` is not name=value"))?;
                        let v: f64 = v.parse().map_err(|_| {
                            format!("line {line}: knob `{n}`: `{v}` is not a number")
                        })?;
                        ks.push((n.to_string(), v));
                    }
                    g.nodes.push(NodeSpec {
                        id: id.to_string(),
                        component: component.to_string(),
                        knobs: ks,
                        kernel,
                        api,
                        on: device
                            .map(|d| d.split(',').map(str::to_string).collect())
                            .unwrap_or_default(),
                    });
                }
                ["edge", from, "->", to, mark @ ..] => g.edges.push(EdgeSpec {
                    from: end(from, line)?,
                    to: end(to, line)?,
                    fuse: match mark {
                        [] | ["iterated"] | ["late"] | ["async"] => None,
                        ["fuse"] => Some(true),
                        ["apart"] => Some(false),
                        _ => {
                            return Err(format!(
                                "line {line}: an edge ends with `fuse`, `apart`, `iterated`, `late`, `async` or nothing"
                            ));
                        }
                    },
                    iterated: mark == ["iterated"],
                    late: mark == ["late"],
                    asynchronous: mark == ["async"],
                }),
                ["output", name, "=", from] => g.outputs.push((name.to_string(), end(from, line)?)),
                _ => {
                    return Err(format!(
                        "line {line}: expected `kernel NAME = DEVICE[,DEVICE...]`, `node ID = COMPONENT [in KERNEL] [api API] [on DEVICE] [knob=value]...`, `edge A.out -> B.in [fuse|apart|iterated|late|async]` or `output NAME = A.out`"
                    ));
                }
            }
        }
        Ok(g)
    }
}
