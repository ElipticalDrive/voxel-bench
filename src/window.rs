//! A minimal window to fly a graph in: one of its outputs shown live, scaled to the window, and
//! a pose flown by keys and mouse.
//!
//! The pose is the knobs `x y z` (eye) and `tx ty tz` (a point looked at) of one node: the
//! node named (after the size on the command line), or else the only node whose component has all six. They are set live
//! ([`Program::set_knob`]) each frame the pose changes; nothing else about the node is known.
use std::{
    collections::HashSet,
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};

use mr_core::{Graph, Image, Library, Program, Screen};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

/// A window's surface for drawing pixels.
type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

const POSE: [&str; 6] = ["x", "y", "z", "tx", "ty", "tz"];

pub const KEYS: &str = "WASD move, Space/Q up and down, Shift faster, arrows or mouse drag look, \
                        Tab next output, Esc quit";

/// The node flown: the one named, or the only one with every pose knob.
fn flown(graph: &Graph, lib: &Library, named: Option<&str>) -> Result<String, String> {
    if let Some(n) = named {
        return Ok(n.to_string());
    }
    let posed: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|n| {
            lib.component(&n.component)
                .is_some_and(|c| POSE.iter().all(|k| c.knobs.iter().any(|d| d.name == *k)))
        })
        .map(|n| n.id.as_str())
        .collect();
    match posed[..] {
        [one] => Ok(one.to_string()),
        [] => Err(format!(
            "no node has the knobs {POSE:?} to fly; name it after the size: fly GRAPH WxH NODE"
        )),
        _ => Err(format!(
            "several nodes have the knobs {POSE:?} ({}); name it after the size: fly GRAPH WxH NODE",
            posed.join(", ")
        )),
    }
}

/// A pose: eye, and the look direction as yaw and pitch.
struct Pose {
    eye: [f64; 3],
    yaw: f64,
    pitch: f64,
}

impl Pose {
    fn of(graph: &Graph, lib: &Library, node: &str) -> Result<Pose, String> {
        let spec = graph
            .nodes
            .iter()
            .find(|n| n.id == node)
            .ok_or(format!("no node `{node}`"))?;
        let decl = lib
            .component(&spec.component)
            .ok_or(format!("no component `{}`", spec.component))?;
        let mut v = [0.0; 6];
        for (i, k) in POSE.iter().enumerate() {
            v[i] = spec
                .knobs
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, x)| *x)
                .or(decl.knobs.iter().find(|d| d.name == *k).map(|d| d.default))
                .ok_or(format!("`{node}` has no knob `{k}`"))?;
        }
        let d = [v[3] - v[0], v[4] - v[1], v[5] - v[2]];
        let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
        Ok(Pose {
            eye: [v[0], v[1], v[2]],
            yaw: d[2].atan2(d[0]),
            pitch: d[1].atan2(flat),
        })
    }

    fn forward(&self) -> [f64; 3] {
        let c = self.pitch.cos();
        [self.yaw.cos() * c, self.pitch.sin(), self.yaw.sin() * c]
    }

    fn knobs(&self) -> [f64; 6] {
        let f = self.forward();
        let e = self.eye;
        [e[0], e[1], e[2], e[0] + f[0], e[1] + f[1], e[2] + f[2]]
    }
}

struct Viewer {
    program: Program,
    node: String,
    pose: Pose,
    screen: Screen,
    output: usize,
    keys: HashSet<KeyCode>,
    drag: Option<(f64, f64)>,
    last: Instant,
    shown: (Instant, u32),
    window: Option<(Rc<Window>, Surface)>,
    error: Option<String>,
    /// Frames presented, all told.
    presented: u64,
    /// When to close by itself (`MR_FLY_SECONDS`, for checks).
    close_at: Option<Instant>,
}

impl Viewer {
    /// Moves the pose by the keys held for `dt` seconds.
    fn fly(&mut self, dt: f64) {
        let held = |k| self.keys.contains(&k);
        let axis = |a, b| (held(a) as i32 - held(b) as i32) as f64;
        let speed = if held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight) {
            40.0
        } else {
            10.0
        } * dt;
        let look = 1.5 * dt;
        self.pose.yaw += axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * look;
        self.pose.pitch += axis(KeyCode::ArrowUp, KeyCode::ArrowDown) * look;
        self.pose.pitch = self.pose.pitch.clamp(-1.55, 1.55);
        let (fwd, side, up) = (
            axis(KeyCode::KeyW, KeyCode::KeyS),
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::Space, KeyCode::KeyQ),
        );
        let (c, s) = (self.pose.yaw.cos(), self.pose.yaw.sin());
        // Right of the look direction, with y up: (-sin, 0, cos) for yaw measured x toward z.
        self.pose.eye[0] += (fwd * c - side * s) * speed;
        self.pose.eye[2] += (fwd * s + side * c) * speed;
        self.pose.eye[1] += up * speed;
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64().min(0.1);
        self.last = now;
        self.fly(dt);
        for (k, v) in POSE.iter().zip(self.pose.knobs()) {
            if let Err(e) = self.program.set_knob(&self.node, k, v) {
                self.error = Some(e);
            }
        }
        // A failed frame is shown in the title; the window lives on with the last image.
        let outputs = match self.program.frame(self.screen) {
            Ok(outputs) => outputs,
            Err(f) => {
                let f = format!("failed: {f}");
                if self.error.as_deref() != Some(&f) {
                    eprintln!("{f}");
                    if let Some((window, _)) = &self.window {
                        window.set_title(&f);
                    }
                    self.error = Some(f);
                }
                return;
            }
        };
        self.output %= outputs.len().max(1);
        let Some((name, image)) = outputs.get(self.output) else {
            return;
        };
        let Some((window, surface)) = &mut self.window else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        blit(image, &mut buffer, size.width, size.height);
        if buffer.present().is_ok() {
            self.presented += 1;
        }
        self.shown.1 += 1;
        let since = now - self.shown.0;
        if since >= Duration::from_millis(500) {
            let fps = self.shown.1 as f64 / since.as_secs_f64();
            let error = self
                .error
                .as_deref()
                .map(|e| format!(" | {e}"))
                .unwrap_or_default();
            window.set_title(&format!(
                "{name} {}x{} | {fps:.0} fps | {} device waits per frame{error}",
                self.screen.w,
                self.screen.h,
                self.program.waits()
            ));
            self.shown = (now, 0);
        }
    }
}

/// Draws `image` over the whole buffer, nearest pixel (0RGB words).
fn blit(image: &Image, buffer: &mut [u32], w: u32, h: u32) {
    for y in 0..h {
        let sy = (y as u64 * image.h as u64 / h as u64) as usize;
        for x in 0..w {
            let sx = (x as u64 * image.w as u64 / w as u64) as usize;
            let [r, g, b] = image.rgb[sy * image.w as usize + sx];
            buffer[(y * w + x) as usize] = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        }
    }
}

impl ApplicationHandler for Viewer {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("multirenderer")
            .with_inner_size(LogicalSize::new(
                self.screen.w.max(640) as f64,
                self.screen.h.max(400) as f64,
            ));
        let made = event_loop
            .create_window(attrs)
            .map_err(|e| e.to_string())
            .and_then(|w| {
                let w = Rc::new(w);
                let context = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
                let surface =
                    softbuffer::Surface::new(&context, w.clone()).map_err(|e| e.to_string())?;
                Ok((w, surface))
            });
        match made {
            Ok(w) => self.window = Some(w),
            Err(e) => {
                eprintln!("cannot open a window: {e}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                match (code, event.state) {
                    (KeyCode::Escape, ElementState::Pressed) => event_loop.exit(),
                    (KeyCode::Tab, ElementState::Pressed) if !event.repeat => self.output += 1,
                    (_, ElementState::Pressed) => {
                        self.keys.insert(code);
                    }
                    (_, ElementState::Released) => {
                        self.keys.remove(&code);
                    }
                }
            }
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Released {
                    self.drag = None;
                } else {
                    self.drag = Some((f64::NAN, f64::NAN));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((x, y)) = self.drag {
                    if !x.is_nan() {
                        self.pose.yaw += (position.x - x) * 0.005;
                        self.pose.pitch =
                            (self.pose.pitch - (position.y - y) * 0.005).clamp(-1.55, 1.55);
                    }
                    self.drag = Some((position.x, position.y));
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.close_at.is_some_and(|t| Instant::now() >= t) {
            event_loop.exit();
        }
        if let Some((w, _)) = &self.window {
            w.request_redraw();
        }
    }
}

/// Opens a window flying `program` (compiled from `graph`) at `screen`, flying node `fly` or the
/// only posed node; returns when it is closed.
pub fn fly(
    graph: &Graph,
    program: Program,
    screen: Screen,
    fly: Option<&str>,
) -> Result<(), String> {
    let lib = mr_parts::library();
    let node = flown(graph, &lib, fly)?;
    let pose = Pose::of(graph, &lib, &node)?;
    let event_loop = EventLoop::new().map_err(|e| format!("cannot open a window: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let now = Instant::now();
    let mut viewer = Viewer {
        program,
        node,
        pose,
        screen,
        output: 0,
        keys: HashSet::new(),
        drag: None,
        last: now,
        shown: (now, 0),
        window: None,
        error: None,
        presented: 0,
        close_at: std::env::var("MR_FLY_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map(|s| now + Duration::from_secs_f64(s)),
    };
    event_loop.run_app(&mut viewer).map_err(|e| e.to_string())?;
    let secs = now.elapsed().as_secs_f64();
    eprintln!("{} frames presented in {secs:.1} s", viewer.presented);
    Ok(())
}
