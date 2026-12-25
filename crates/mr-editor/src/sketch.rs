//! A graph drawn small, without text: its boxes and wires laid out as the canvas lays them
//! (`layout::lay`), sized by the ports its edges use. Made once per program read, beside it.
use mr_core::{BuiltStructure, structure::End};

use crate::{
    doc::Timing,
    layout::{self, Boxed, Laid, Side, Wire},
};

/// A box's width, its header's height, a port row's height, in the layout's units.
const WIDE: f32 = 120.0;
const HEAD: f32 = 20.0;
const PORT: f32 = 14.0;

/// What a box of the sketch is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Node,
    /// An input node, of its type.
    Input(String),
    /// An output node, of what it shows.
    Output(End),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sketched {
    /// The node's id, the input's or output's name.
    pub name: String,
    pub kind: Kind,
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
}

/// A structure laid out: its boxes (nodes, inputs, outputs in that order), its wires as start and
/// end, everything within `[0, 0]`..`size`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sketch {
    pub boxes: Vec<Sketched>,
    pub wires: Vec<[[f32; 2]; 2]>,
    pub size: [f32; 2],
}

impl Sketch {
    /// `graph` laid out as the canvas lays it.
    pub fn of(graph: &BuiltStructure) -> Sketch {
        let mut kinds: Vec<(String, Kind, Side)> = graph.nodes.iter().map(|n| (n.id.clone(), Kind::Node, Side::Middle)).collect();
        kinds.extend(graph.inputs.iter().map(|i| (i.name.clone(), Kind::Input(i.ty.clone()), Side::Left)));
        kinds.extend(graph.outputs.iter().map(|(name, end)| (name.clone(), Kind::Output(end.clone()), Side::Right)));
        let at = |name: &str| kinds.iter().position(|k| k.0 == name && !matches!(k.1, Kind::Output(_)));
        // Each box's ports in, out, as the wires use them.
        let mut ports: Vec<(Vec<String>, Vec<String>)> = vec![Default::default(); kinds.len()];
        let mut row = |b: usize, port: &str, output: bool| {
            let list = if output { &mut ports[b].1 } else { &mut ports[b].0 };
            let k = list.iter().position(|p| p == port).unwrap_or_else(|| {
                list.push(port.into());
                list.len() - 1
            });
            HEAD + PORT * (k as f32 + 0.5)
        };
        let mut wires = vec![];
        for e in &graph.edges {
            let Some(to) = at(&e.to.node) else { continue };
            let ahead = Timing::of(e) == Timing::InFrame;
            // From a group: from what gives its members.
            for source in graph.sources(&e.from) {
                let Some(from) = at(&source.node) else { continue };
                wires.push(Wire { from: (from, row(from, &source.port, true)), to: (to, row(to, &e.to.port, false)), ahead });
            }
        }
        let first = graph.nodes.len() + graph.inputs.len();
        for (k, (_, end)) in graph.outputs.iter().enumerate() {
            for source in graph.sources(end) {
                let Some(from) = at(&source.node) else { continue };
                wires.push(Wire { from: (from, row(from, &source.port, true)), to: (first + k, row(first + k, "", false)), ahead: true });
            }
        }
        let boxes: Vec<Boxed> = kinds.iter().zip(&ports).map(|(k, p)| Boxed { side: k.2, size: [WIDE, HEAD + PORT * p.0.len().max(p.1.len()).max(1) as f32] }).collect();
        let Laid { at, .. } = layout::lay(&boxes, &wires);
        let rect = |b: usize| [at[b][0], at[b][1], at[b][0] + boxes[b].size[0], at[b][1] + boxes[b].size[1]];
        let lo = (0..boxes.len()).map(rect).fold([f32::INFINITY; 2], |m, r| [m[0].min(r[0]), m[1].min(r[1])]);
        let moved = |p: [f32; 2]| [p[0] - lo[0], p[1] - lo[1]];
        let sketched: Vec<Sketched> = kinds.into_iter().enumerate().map(|(b, k)| {
            let r = rect(b);
            let ([l, t], [r, d]) = (moved([r[0], r[1]]), moved([r[2], r[3]]));
            Sketched { name: k.0, kind: k.1, rect: [l, t, r, d] }
        }).collect();
        let size = sketched.iter().fold([0f32; 2], |m, b| [m[0].max(b.rect[2]), m[1].max(b.rect[3])]);
        let wires = wires.iter().map(|w| {
            let (f, t) = (&sketched[w.from.0].rect, &sketched[w.to.0].rect);
            [[f[2], f[1] + w.from.1], [t[0], t[1] + w.to.1]]
        }).collect();
        Sketch { boxes: sketched, wires, size }
    }

    /// The sketch scaled to fit `within` (left, top, right, bottom) whole, its shape kept,
    /// centred: its boxes' rectangles and its wires.
    pub fn placed(&self, within: [f32; 4]) -> (Vec<[f32; 4]>, Vec<[[f32; 2]; 2]>) {
        let room = [within[2] - within[0], within[3] - within[1]];
        let scale = (room[0] / self.size[0].max(1.0)).min(room[1] / self.size[1].max(1.0));
        let left = [within[0] + (room[0] - self.size[0] * scale) / 2.0, within[1] + (room[1] - self.size[1] * scale) / 2.0];
        let p = |q: [f32; 2]| [left[0] + q[0] * scale, left[1] + q[1] * scale];
        let boxes = self.boxes.iter().map(|b| {
            let ([l, t], [r, d]) = (p([b.rect[0], b.rect[1]]), p([b.rect[2], b.rect[3]]));
            [l, t, r, d]
        }).collect();
        (boxes, self.wires.iter().map(|w| [p(w[0]), p(w[1])]).collect())
    }
}
