//! A minimal window to fly graphs in: one output at a time shown live, scaled to the window, and
//! a pose flown by keys and mouse.
//!
//! The pose is an eye and a point looked at, given to one input node per graph: the input named
//! (after the size on the command line), or else the only input whose type an edge type offers
//! to steer as a viewpoint ([`mr_parts::Viewpoint`], found by type). It is set as the input's
//! fields' value before each frame ([`mr_core::Program::set_input`]); nothing else about the graph is
//! known. The worlds this program feeds its input nodes of world changes with
//! ([`mr_parts::Feeder`]) are given each frame: the whole world first, then its edits, and the
//! whole world again after a restart. The frame's size is given the same way to each input whose type an edge type offers
//! to give as a width and height ([`mr_parts::Dimensions`]): the size on the command line,
//! then the window's size whenever it changes. Each graph runs in a renderer isolated by a thread of its own or a
//! worker process ([`Isolated`]), all flown
//! together, each asked for its next frame as soon as it gave the last; one failing is shown
//! when its output is, the others going on. A failed one is asked nothing more until a key
//! restarts it (compiled anew, the knobs and inputs set again); nothing restarts by itself. Unless the
//! check is off, each renderer's first frame after it was compiled, at the start and after a
//! restart, is checked against the reference renderer ([`mr_parts::pipeline::side_by_side`]);
//! no other frame is.
use std::{
    collections::HashSet,
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};

use mr_core::{Failure, Graph, InputValue, Isolated, Library, Reply, Restarted, Shot, compile::Output};
use mr_parts::{
    Dimensions, Feeder, Viewpoint,
    flown::{self, Flight, Given, Pose},
    image::Image,
    paced::{Live, caps},
};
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

pub const KEYS: &str = "WASD move, Space/Q up and down, Shift faster, arrows or mouse drag look, \
                        Tab next output, R restart the shown graph's renderer, C next frame cap, Esc quit";

/// What a failure shown says to do about it.
const RESTART: &str = "(R restarts it)";

/// The input flown and how its type is steered: the input named, or the only one whose type
/// a viewpoint steers.
fn flown_input(graph: &Graph, lib: &Library, named: Option<&str>) -> Result<(String, Viewpoint), String> {
    let steered: Vec<(String, Viewpoint)> =
        flown::steered(graph, lib).into_iter().filter(|(name, _)| named.is_none_or(|n| n == name)).collect();
    let names: Vec<&str> = steered.iter().map(|(n, _)| n.as_str()).collect();
    match (steered.len(), named) {
        (1, _) => Ok(steered.into_iter().next().expect("one")),
        (0, Some(n)) => Err(format!("no input node `{n}` of a type a viewpoint steers")),
        (0, None) => Err("no input node of a type a viewpoint steers; name one after the size: fly GRAPH WxH INPUT".into()),
        _ => Err(format!("several input nodes of types a viewpoint steers ({}); name one after the size: fly GRAPH WxH INPUT", names.join(", "))),
    }
}

/// One graph flown: its renderer, the input posed and how, the frame asked for and the last
/// given.
struct View {
    renderer: Box<dyn Isolated>,
    /// Its graph, as its program was compiled from it (the input fields given set).
    graph: Graph,
    input: String,
    steer: Viewpoint,
    /// The reference renderer its first frame after each compile is checked against; `None`: off.
    reference: Option<Graph>,
    /// The inputs given the frame's size.
    sizes: Vec<(String, Dimensions)>,
    /// Each input node's value in the graph, the fields set each frame set over it.
    given: Given,
    /// The worlds fed to its input nodes, each frame.
    feeder: Feeder,
    /// The number of the frame last given inputs (the first 1).
    frames: u32,
    asked: Option<Reply<Shot>>,
    /// A restart asked for and not yet answered; no frame is asked meanwhile.
    restarting: Option<Reply<Restarted>>,
    outputs: Vec<Output>,
    /// The outputs shown, by name (`run`'s connections to the window); `None`: every one.
    only: Option<Vec<String>>,
    /// A knob refused, a restart under way, or why the renderer failed (then it is asked
    /// nothing more until restarted).
    error: Option<String>,
    failed: bool,
    waits: usize,
    /// When to ask for frames and how they kept the rate wanted.
    pace: Live,
}

impl View {
    /// The input values of its next frame at the pose `look` and the frame's size `size`, the
    /// worlds' next values among them.
    fn inputs(&mut self, (eye, target): ([f64; 3], [f64; 3]), size: Option<[u32; 2]>) -> Result<Vec<InputValue>, String> {
        let mut fields = vec![(self.input.clone(), self.steer.set(eye, target))];
        if let Some(size) = size {
            fields.extend(self.sizes.iter().map(|(name, d)| (name.clone(), d.set(size))));
        }
        self.frames = self.frames.wrapping_add(1);
        fields.extend(self.given.numbered(self.frames));
        let mut inputs = self.given.words(fields)?;
        inputs.extend(self.feeder.values());
        Ok(inputs)
    }

    /// Says the renderer failed, why, and how to restart it.
    fn fail(&mut self, why: &Failure) {
        let said = format!("{}: failed: {why} {RESTART}", self.renderer.name());
        eprintln!("{said}");
        self.error = Some(said);
        self.failed = true;
    }
}

struct Viewer {
    views: Vec<View>,
    pose: Pose,
    /// How the pose is flown, as the options say.
    flight: Flight,
    /// The frame's size given to every graph: the command line's, then the window's; `None`:
    /// each graph's own.
    size: Option<[u32; 2]>,
    /// Which output is shown, counted over every view's outputs (a view with none counts one).
    output: usize,
    keys: HashSet<KeyCode>,
    drag: Option<(f64, f64)>,
    last: Instant,
    shown: (Instant, u32),
    window: Option<(Rc<Window>, Surface)>,
    /// Whether the shown output changed since it was drawn.
    stale: bool,
    /// Frames presented, all told.
    presented: u64,
    /// The caps C cycles through, the one in force, and the rate wanted (`--want`).
    caps: (Vec<Option<f64>>, usize, Option<f64>),
    /// When to close by itself (`MR_FLY_SECONDS`, for checks).
    close_at: Option<Instant>,
}

/// One frame of each of `views` (renderers just compiled) at the pose `look` and the frame's
/// size `size`, checked against the reference renderer each view names (`View::reference`;
/// none: not checked): each check said under its renderer's name, the frame kept as the view's outputs (or its failure shown).
fn check(views: &mut [&mut View], look: ([f64; 3], [f64; 3]), size: Option<[u32; 2]>) {
    let mut asked = vec![];
    for v in views.iter_mut() {
        match v.inputs(look, size) {
            Ok(inputs) => asked.push(inputs),
            Err(e) => {
                v.error = Some(e);
                asked.push(vec![]);
            }
        }
    }
    let renderers: Vec<_> = views.iter().zip(asked).map(|(v, inputs)| (&*v.renderer, &v.graph, inputs, v.reference.as_ref())).collect();
    let shown = mr_parts::pipeline::side_by_side_each(&renderers);
    for (view, shown) in views.iter_mut().zip(shown) {
        if let Some(c) = &shown.check {
            crate::report(view.renderer.name(), c);
        }
        match shown.outputs {
            Ok(mut outputs) => {
                if let Some(only) = &view.only {
                    outputs.retain(|o| only.contains(&o.name));
                }
                view.outputs = outputs;
            }
            Err(f) => view.fail(&f),
        }
    }
}

impl Viewer {
    /// Moves the pose by the keys held for `dt` seconds.
    fn fly(&mut self, dt: f64) {
        let held = |k| self.keys.contains(&k);
        let axis = |a, b| (held(a) as i32 - held(b) as i32) as f64;
        let turn = [axis(KeyCode::ArrowRight, KeyCode::ArrowLeft), axis(KeyCode::ArrowUp, KeyCode::ArrowDown)];
        let go = [axis(KeyCode::KeyW, KeyCode::KeyS), axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::Space, KeyCode::KeyQ)];
        let fast = held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight);
        self.flight.keys(&mut self.pose, turn, go, fast, dt);
    }

    /// The view and output index shown.
    fn shown(&mut self) -> (usize, usize) {
        let total: usize = self.views.iter().map(|v| v.outputs.len().max(1)).sum();
        self.output %= total;
        let mut i = self.output;
        for (v, view) in self.views.iter().enumerate() {
            let n = view.outputs.len().max(1);
            if i < n {
                return (v, i);
            }
            i -= n;
        }
        unreachable!("the output index is below the total")
    }

    /// Restarts the shown view's renderer, unless that is under way.
    fn restart(&mut self) {
        let (v, _) = self.shown();
        let view = &mut self.views[v];
        if view.restarting.is_some() {
            return;
        }
        let said = format!("{}: restarting", view.renderer.name());
        eprintln!("{said}");
        // A frame still asked for is of the program being dropped.
        view.asked = None;
        view.restarting = Some(view.renderer.restart());
        view.pace.restart();
        view.error = Some(said);
        view.failed = false;
        self.stale = true;
    }

    /// Takes the frames given and asks each idle renderer for its next one at the pose now.
    /// Whether the shown view gave a new frame.
    fn collect(&mut self) -> bool {
        let (shown, _) = self.shown();
        let ((eye, target), size) = (self.pose.look(), self.size);
        let mut fresh = false;
        for (v, view) in self.views.iter_mut().enumerate() {
            if let Some(answer) = view.restarting.as_ref().and_then(Reply::ready) {
                view.restarting = None;
                fresh |= v == shown;
                match answer {
                    Ok(Restarted { refused, restarted }) => {
                        // Its inputs whose readers' state started over are given whole again.
                        view.feeder.restart_inputs(&restarted);
                        eprintln!("{}: restarted", view.renderer.name());
                        for r in &refused {
                            eprintln!("{}: {r}", view.renderer.name());
                        }
                        view.error = refused.last().cloned();
                        if view.reference.is_some() {
                            check(&mut [&mut *view], (eye, target), size);
                        }
                    }
                    Err(f) => view.fail(&f),
                }
            }
            if let Some(answer) = view.asked.as_ref().and_then(Reply::ready) {
                view.asked = None;
                view.pace.given();
                match answer.and_then(|shot| {
                    view.waits = shot.waits;
                    view.error = shot.refused.last().cloned();
                    shot.outputs
                }) {
                    Ok(mut outputs) => {
                        if let Some(only) = &view.only {
                            outputs.retain(|o| only.contains(&o.name));
                        }
                        view.outputs = outputs;
                        fresh |= v == shown;
                    }
                    Err(f) => {
                        view.fail(&f);
                        fresh |= v == shown;
                    }
                }
            }
            if view.asked.is_none() && view.restarting.is_none() && !view.failed && view.pace.due() {
                view.pace.asked();
                let inputs = match view.inputs((eye, target), size) {
                    Ok(inputs) => inputs,
                    Err(e) => {
                        view.error = Some(e);
                        continue;
                    }
                };
                view.asked = Some(view.renderer.shoot_with(vec![], inputs, true));
            }
        }
        fresh
    }

    /// Flies, collects frames, and draws the shown output when it changed. Whether anything
    /// new came.
    fn redraw(&mut self) -> bool {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64().min(0.1);
        self.last = now;
        self.fly(dt);
        let fresh = self.collect();
        if !(fresh || self.stale) {
            return false;
        }
        self.stale = false;
        let (v, o) = self.shown();
        let paced = self.views[v].pace.said();
        let view = &self.views[v];
        let Some((window, surface)) = &mut self.window else {
            return fresh;
        };
        let name = view.renderer.name();
        let Some(output) = view.outputs.get(o) else {
            // Nothing to show yet, or it failed before its first frame: the title says which.
            window.set_title(
                view.error
                    .as_deref()
                    .unwrap_or(&format!("{name}: starting")),
            );
            return fresh;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return fresh;
        };
        if surface.resize(w, h).is_err() {
            return fresh;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return fresh;
        };
        let Some(image) = mr_parts::show(output, self.size) else {
            window.set_title(&format!("{name}: {}: not shown (no observer of {}, or no grid)", output.name, output.ty));
            return fresh;
        };
        blit(&image, &mut buffer, size.width, size.height);
        if buffer.present().is_ok() {
            self.presented += 1;
        }
        self.shown.1 += fresh as u32;
        let since = now - self.shown.0;
        if since >= Duration::from_millis(500) || view.failed || view.restarting.is_some() {
            let fps = self.shown.1 as f64 / since.as_secs_f64();
            let error = view
                .error
                .as_deref()
                .map(|e| format!(" | {e}"))
                .unwrap_or_default();
            window.set_title(&format!(
                "{name}: {} {}x{} | {fps:.0} fps{paced} | {} device waits per frame{error}",
                output.name, image.w, image.h, view.waits
            ));
            self.shown = (now, 0);
        }
        fresh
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
            .with_inner_size(match self.size {
                Some([w, h]) => LogicalSize::new(w as f64, h as f64),
                None => LogicalSize::new(640.0, 400.0),
            });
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
                    (KeyCode::Tab, ElementState::Pressed) if !event.repeat => {
                        self.output += 1;
                        self.stale = true;
                    }
                    (KeyCode::KeyR, ElementState::Pressed) if !event.repeat => self.restart(),
                    (KeyCode::KeyC, ElementState::Pressed) if !event.repeat => {
                        let (caps, cap, want) = &mut self.caps;
                        *cap = (*cap + 1) % caps.len();
                        self.views.iter_mut().for_each(|v| v.pace.set(caps[*cap], *want));
                        self.stale = true;
                    }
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
                        self.flight.drag(&mut self.pose, position.x - x, y - position.y);
                    }
                    self.drag = Some((position.x, position.y));
                }
            }
            WindowEvent::RedrawRequested => {
                // Nothing new from any renderer: wait a little before looking again.
                if !self.redraw() {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(
                        Instant::now() + Duration::from_millis(1),
                    ));
                } else {
                    event_loop.set_control_flow(ControlFlow::Poll);
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    self.size = Some([size.width, size.height]);
                    self.views.iter_mut().for_each(|v| v.pace.resized(self.size));
                }
                self.stale = true;
            }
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

/// Opens a window flying each graph's renderer at frames of `size` (each graph's own when
/// `None`) until the window is resized, then of the window's size, flying input `fly` or each
/// graph's only steered input, showing of each graph the outputs `only` names for it (`None`:
/// every output); returns when it is closed. With `references` (one per graph, `None`: that
/// one not checked), each renderer's first frame after it is compiled is checked against it ([`check`]): at the start when
/// `compiled` (the renderers were not asked for a frame yet), and after every restart.
pub fn fly(
    flown: Vec<(Graph, Box<dyn Isolated>, Feeder)>,
    size: Option<[u32; 2]>,
    fly: Option<&str>,
    only: Option<Vec<Vec<String>>>,
    references: Vec<Option<Graph>>,
    compiled: bool,
) -> Result<(), String> {
    let mut only = only.map(Vec::into_iter);
    let lib = mr_parts::library();
    let (cap, want) = crate::paced::rates()?;
    let stretch = crate::paced::stretch()?.unwrap_or(Live::STRETCH);
    let flight = Flight::given(&std::env::args().collect::<Vec<_>>())?;
    let mut views = vec![];
    let mut pose = None;
    let mut references = references.into_iter();
    for (graph, renderer, feeder) in flown {
        let (input, steer) =
            flown_input(&graph, &lib, fly).map_err(|e| format!("{}: {e}", renderer.name()))?;
        if pose.is_none() {
            pose = Some(Pose::of(&graph, &lib, &input, &steer)?);
        }
        let given = Given::of(&graph, &lib)?;
        let sizes = mr_parts::dimensioned(&mr_parts::inputs_of(&graph));
        let pace = Live::new(renderer.name(), size, cap, want)?.stretched(stretch);
        views.push(View {
            renderer,
            graph,
            input,
            steer,
            sizes,
            given,
            feeder,
            frames: 0,
            asked: None,
            restarting: None,
            outputs: vec![],
            only: only.as_mut().and_then(Iterator::next),
            reference: references.next().flatten(),
            error: None,
            failed: false,
            waits: 0,
            pace,
        });
    }
    let pose = pose.ok_or("no graph to fly")?;
    // Made before the window opens: a graph that cannot be is said at once, and when none
    // can be, there is nothing to fly.
    let made: Vec<_> = views.iter().map(|v| v.renderer.shoot(vec![], false)).collect();
    for (view, made) in views.iter_mut().zip(made) {
        if let Err(f) = made.wait() {
            view.fail(&f);
        }
    }
    if compiled {
        let mut made: Vec<&mut View> = views.iter_mut().filter(|v| !v.failed && v.reference.is_some()).collect();
        check(&mut made, pose.look(), size);
    }
    if views.iter().all(|v| v.failed) {
        return Err("no graph could be flown".into());
    }
    let event_loop = EventLoop::new().map_err(|e| format!("cannot open a window: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let now = Instant::now();
    let mut viewer = Viewer {
        views,
        pose,
        flight,
        size,
        output: 0,
        keys: HashSet::new(),
        drag: None,
        last: now,
        shown: (now, 0),
        window: None,
        stale: true,
        presented: 0,
        caps: (caps(cap), caps(cap).iter().position(|c| *c == cap).expect("given"), want),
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
