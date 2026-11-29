//! A graph: nodes (instances of components, with knob values) and edges binding an output to
//! an input, plus the outputs of the whole system. Read from a small text form:
//!
//! ```text
//! # comment
//! kernel gpu = gpu
//! node cam = some_camera x=1 y=2.5
//! node prim = primary in gpu
//! edge cam.camera -> prim.camera
//! output image = shade.colour
//! ```
//!
//! A kernel is a domain of separate control pinned to a set of devices: `kernel NAME = KIND`,
//! the kinds being `cpu` and `gpu` (the host's). A node without `in KERNEL` is in the kernel
//! `cpu`, which every graph has.
//!
//! Every edge carries its value within the frame; other timings come with the step that needs
//! them.

#[derive(Clone, Debug, PartialEq)]
pub struct NodeSpec {
    pub id: String,
    pub component: String,
    pub knobs: Vec<(String, f64)>,
    /// The kernel driving it (`None`: `cpu`).
    pub kernel: Option<String>,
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
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    /// Kernels by name, with their kind.
    pub kernels: Vec<(String, String)>,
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
                ["kernel", name, "=", kind] => g.kernels.push((name.to_string(), kind.to_string())),
                ["node", id, "=", component, rest @ ..] => {
                    let (kernel, knobs) = match rest {
                        ["in", k, knobs @ ..] => (Some(k.to_string()), knobs),
                        _ => (None, rest),
                    };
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
                    });
                }
                ["edge", from, "->", to] => g.edges.push(EdgeSpec {
                    from: end(from, line)?,
                    to: end(to, line)?,
                }),
                ["output", name, "=", from] => g.outputs.push((name.to_string(), end(from, line)?)),
                _ => {
                    return Err(format!(
                        "line {line}: expected `kernel NAME = KIND`, `node ID = COMPONENT [in KERNEL] [knob=value]...`, `edge A.out -> B.in` or `output NAME = A.out`"
                    ));
                }
            }
        }
        Ok(g)
    }
}
