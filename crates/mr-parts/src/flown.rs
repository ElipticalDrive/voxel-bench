//! Flying graphs: a pose, the input nodes it steers (found by type, [`Viewpoint`]) and the
//! values a graph's input nodes are given with fields set over them.
use mr_core::{Graph, InputValue, Library, Port, input};

use crate::{Look, Viewpoint};

/// The input nodes of `graph` whose type a viewpoint steers, each with it.
pub fn steered(graph: &Graph, lib: &Library) -> Vec<(String, Viewpoint)> {
    let all = crate::viewpoints();
    let steer = |ty: &str| {
        let port = input::stored_type(lib, ty).ok()?;
        all.iter().find(|v| v.ty == port.ty).copied()
    };
    graph.inputs.iter().filter_map(|i| Some((i.name.clone(), steer(&i.ty)?))).collect()
}

/// A pose: eye, and the look direction as yaw and pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub eye: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
}

impl Pose {
    /// The pose input `name` of `graph` has before it is set, steered by `steer`.
    pub fn of(graph: &Graph, lib: &Library, name: &str, steer: &Viewpoint) -> Result<Pose, String> {
        let spec = graph.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"))?;
        let port = input::stored_type(lib, &spec.ty)?;
        let words = input::with_fields(&port, None, &spec.fields)?.unwrap_or_else(|| input::empty(&port));
        let (eye, target) = (steer.of)(&words);
        let d = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
        Ok(Pose {
            eye,
            yaw: d[2].atan2(d[0]),
            pitch: d[1].atan2(flat),
        })
    }

    pub fn forward(&self) -> [f64; 3] {
        let c = self.pitch.cos();
        [self.yaw.cos() * c, self.pitch.sin(), self.yaw.sin() * c]
    }

    /// The eye and the point looked at.
    pub fn look(&self) -> Look {
        let f = self.forward();
        let e = self.eye;
        (e, [e[0] + f[0], e[1] + f[1], e[2] + f[2]])
    }

    /// Turns the look direction by `yaw` and `pitch` (radians), kept short of straight up and
    /// down.
    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(-1.55, 1.55);
    }

    /// Moves the eye by lengths ahead (level), to the right and up.
    pub fn go(&mut self, [ahead, right, up]: [f64; 3]) {
        let (c, s) = (self.yaw.cos(), self.yaw.sin());
        // Right of the look direction, with y up: (-sin, 0, cos) for yaw measured x toward z.
        self.eye[0] += ahead * c - right * s;
        self.eye[2] += ahead * s + right * c;
        self.eye[1] += up;
    }
}

/// Each input node's type and value in its graph, for fields to be set over.
pub struct Given {
    values: Vec<(String, Port, Vec<u32>)>,
}

impl Given {
    /// Of the input nodes of `graph`.
    pub fn of(graph: &Graph, lib: &Library) -> Result<Given, String> {
        let mut values = vec![];
        for i in &graph.inputs {
            let port = input::stored_type(lib, &i.ty)?;
            let words = input::with_fields(&port, None, &i.fields)?.unwrap_or_else(|| input::empty(&port));
            values.push((i.name.clone(), port, words));
        }
        Ok(Given { values })
    }

    /// The words of each input `fields` names, its value in the graph with those fields set
    /// (fields of one input gathered).
    pub fn words(&self, fields: Vec<(String, Vec<(String, f64)>)>) -> Result<Vec<InputValue>, String> {
        let mut gathered: Vec<(String, Vec<(String, f64)>)> = vec![];
        for (name, set) in fields {
            match gathered.iter_mut().find(|(n, _)| *n == name) {
                Some((_, all)) => all.extend(set),
                None => gathered.push((name, set)),
            }
        }
        gathered
            .into_iter()
            .map(|(name, set)| {
                let (port, words) = self.values.iter().find(|(n, _, _)| *n == name).map(|(_, p, w)| (p, w.clone())).ok_or(format!("no input node `{name}`"))?;
                Ok((name, input::with_fields(port, Some(words), &set)?.expect("fields given")))
            })
            .collect()
    }
}
