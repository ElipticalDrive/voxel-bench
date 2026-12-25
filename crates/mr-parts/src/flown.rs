//! Flying structures: a pose, the input nodes it steers (found by type, [`Viewpoint`]) and the
//! values a structure's input nodes are given with fields set over them.
use mr_core::{BuiltStructure, InputElement, InputValue, Library, Port, input};

use crate::{Look, Viewpoint};

/// The input nodes of `structure` whose type a viewpoint steers, each with it.
pub fn steered(structure: &BuiltStructure, lib: &Library) -> Vec<(String, Viewpoint)> {
    let all = crate::viewpoints();
    let steer = |ty: &str| {
        let port = input::stored_type(lib, ty).ok()?;
        all.iter().find(|v| v.ty == port.ty).copied()
    };
    structure.inputs.iter().filter_map(|i| Some((i.name.clone(), steer(&i.ty)?))).collect()
}

/// A pose: eye, and the look direction as yaw and pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub eye: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
}

impl Pose {
    /// The pose input `name` of `structure` has before it is set, steered by `steer`.
    pub fn of(structure: &BuiltStructure, lib: &Library, name: &str, steer: &Viewpoint) -> Result<Pose, String> {
        let spec = structure.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"))?;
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

    /// Turns the look direction by `yaw` and `pitch` (radians), the pitch kept within the
    /// default limit ([`Flight`]).
    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.turn_within(yaw, pitch, Flight::default().pitch_limit);
    }

    /// Turns the look direction by `yaw` and `pitch` (radians), the pitch kept within `limit`
    /// of level.
    fn turn_within(&mut self, yaw: f64, pitch: f64, limit: f64) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(-limit, limit);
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

/// How a pose is flown by keys and mouse: each number an option of the command line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// The furthest the pitch goes from level, in radians (`--pitch-limit`).
    pub pitch_limit: f64,
    /// Radians turned per pixel the mouse is dragged (`--mouse`).
    pub mouse: f64,
    /// Radians turned per second a look key is held (`--look`).
    pub look: f64,
    /// Lengths moved per second a move key is held (`--speed`).
    pub speed: f64,
    /// The same with the key for faster held too (`--fast`).
    pub fast: f64,
}

impl Default for Flight {
    fn default() -> Flight {
        Flight { pitch_limit: 1.55, mouse: 0.005, look: 1.5, speed: 10.0, fast: 40.0 }
    }
}

impl Flight {
    /// The default with each option among `args` (`--NAME=VALUE`) set.
    pub fn given(args: &[String]) -> Result<Flight, String> {
        let mut f = Flight::default();
        for (name, to) in [
            ("--pitch-limit", &mut f.pitch_limit),
            ("--mouse", &mut f.mouse),
            ("--look", &mut f.look),
            ("--speed", &mut f.speed),
            ("--fast", &mut f.fast),
        ] {
            let said = args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='));
            if let Some(said) = said {
                *to = said.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0).ok_or(format!("bad `{name}={said}`"))?;
            }
        }
        Ok(f)
    }

    /// Flies `pose` by the keys held for `dt` seconds: `turn` right and up, `go` ahead, right
    /// and up (each -1, 0 or 1), `fast` whether the key for faster is held.
    pub fn keys(&self, pose: &mut Pose, turn: [f64; 2], go: [f64; 3], fast: bool, dt: f64) {
        let [yaw, pitch] = turn.map(|t| t * (self.look * dt));
        pose.turn_within(yaw, pitch, self.pitch_limit);
        let length = if fast { self.fast } else { self.speed } * dt;
        pose.go(go.map(|g| g * length));
    }

    /// Turns `pose` by the mouse dragged `right` and `up` pixels.
    pub fn drag(&self, pose: &mut Pose, right: f64, up: f64) {
        pose.turn_within(right * self.mouse, up * self.mouse, self.pitch_limit);
    }
}

/// Each input node's type and value in its structure, for fields to be set over.
pub struct Given {
    values: Vec<(String, InputElement, Port, Vec<u32>)>,
}

impl Given {
    /// Of the input nodes of `structure`.
    pub fn of(structure: &BuiltStructure, lib: &Library) -> Result<Given, String> {
        Given::made(structure, lib, false)
    }

    /// Of the input nodes of `structure`, each holding every part of its type, not only those its
    /// readers read (where the type stores a value so whole): the whole view a program hands
    /// the chain of post effects.
    pub fn whole(structure: &BuiltStructure, lib: &Library) -> Result<Given, String> {
        Given::made(structure, lib, true)
    }

    fn made(structure: &BuiltStructure, lib: &Library, whole: bool) -> Result<Given, String> {
        let mut values = vec![];
        // An input of a type of members is given as its members ([`mr_core::members`]).
        let traced = mr_core::members::as_compiled(structure, lib).ok();
        let (structure, lib) = traced.as_ref().map_or((structure, lib), |t| (&t.structure, &t.library));
        for i in &structure.inputs {
            let held = traced.as_ref().map(|t| t.input_held(&i.name));
            let (mut element, mut port) = held.unwrap_or_else(|| crate::input_held(structure, lib, &i.name))?;
            if whole {
                let of = input::stored_type(lib, &i.ty)?;
                let all = of.parts.as_ref().map_or(0, |p| ((1u64 << p.parts.len()) - 1) as u32);
                let wide = of.holding(all);
                if wide.stored.is_some() {
                    (element, port) = (InputElement::given(&i.ty, &of, all), wide);
                }
            }
            if port.stored.is_none() {
                return Err(format!("input node `{}`: no value of a structure refused", i.name));
            }
            let words = input::with_fields(&port, None, &i.fields)?.unwrap_or_else(|| input::empty(&port));
            values.push((i.name.clone(), element, port, words));
        }
        Ok(Given { values })
    }

    /// The fields to set for the frame's number `n` (the first frame 1) at each input whose
    /// value holds it ([`crate::frames::fields`]), for [`Given::words`].
    pub fn numbered(&self, n: u32) -> Vec<(String, Vec<(String, f64)>)> {
        let set = self.values.iter().map(|(name, element, port, _)| (name.clone(), crate::frames::fields(port, element, n)));
        set.filter(|(_, f)| !f.is_empty()).collect()
    }

    /// The words of each input `fields` names, its value in the structure with those fields set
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
                let (element, port, words) = self.values.iter().find(|v| v.0 == name).map(|(_, e, p, w)| (e.clone(), p, w.clone())).ok_or(format!("no input node `{name}`"))?;
                Ok((name, element, input::with_fields(port, Some(words), &set)?.expect("fields given")))
            })
            .collect()
    }
}
