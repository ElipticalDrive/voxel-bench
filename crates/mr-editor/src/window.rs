//! The device the window is drawn by: how it is opened, so that what programs give in shared memory
//! is opened there, and the pictures made on it ([`mr_parts::paint`]). Where there is no window,
//! or its device opens no shared memory, every output is asked for as its words.
use std::ops::{Deref, DerefMut};
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use eframe::{
    egui_wgpu::{RenderState, WgpuConfiguration, WgpuSetup},
    wgpu,
};
use egui::{TextureId, Vec2};
use mr_core::compile::Output;
use mr_parts::display::{Display, WHITE_POINT};
use mr_parts::paint::{self, Painters, Turn, Turns};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::WindowId,
};

/// Whether the window is to be closed and the editor has not answered yet, by leaving or by asking
/// what becomes of unsaved edits.
#[derive(Clone, Default)]
pub struct Closing(Arc<AtomicBool>);

impl Closing {
    pub fn asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Answered, or asked for.
    pub fn set(&self, asked: bool) {
        self.0.store(asked, Ordering::Relaxed);
    }
}

/// How often a frame is made while the window is to be closed.
const CLOSING: Duration = Duration::from_millis(50);

/// eframe's application, its window closed also where the display asks for no frame of it: covered
/// or minimised, a window is given none on Wayland, and eframe hears of a close in a frame alone.
struct Closed<'a> {
    app: eframe::EframeWinitApplication<'a>,
    /// Of the window's device; eframe is reached by [`Closed::eframe`] alone.
    turns: Turns,
    closing: Closing,
    /// The editor's own window: the first any event is of, the others being opened by its frames.
    own: Option<WindowId>,
    /// When a frame was last made for the close.
    made: Option<Instant>,
}

/// eframe while it handles an event, the turn its thread's.
struct Handling<'a, 'b> {
    app: &'a mut eframe::EframeWinitApplication<'b>,
    _turn: Turn<'a>,
}

impl<'b> Deref for Handling<'_, 'b> {
    type Target = eframe::EframeWinitApplication<'b>;
    fn deref(&self) -> &Self::Target {
        self.app
    }
}

impl DerefMut for Handling<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.app
    }
}

impl<'b> Closed<'b> {
    /// eframe, for one event: it configures a surface of the window's in any (a new size, a frame,
    /// a window opened), so no other thread submits to the device until it is handled.
    fn eframe(&mut self) -> Handling<'_, 'b> {
        Handling { _turn: self.turns.take(), app: &mut self.app }
    }
}

impl ApplicationHandler<eframe::UserEvent> for Closed<'_> {
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if *self.own.get_or_insert(id) == id && event == WindowEvent::CloseRequested {
            self.closing.set(true);
        }
        self.eframe().window_event(event_loop, id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(own), true) = (self.own, self.closing.asked()) {
            if self.made.is_none_or(|t| t.elapsed() >= CLOSING) {
                self.eframe().window_event(event_loop, own, WindowEvent::RedrawRequested);
                self.made = Some(Instant::now());
            }
            self.eframe().about_to_wait(event_loop);
            let next = Instant::now() + CLOSING;
            if !matches!(event_loop.control_flow(), ControlFlow::WaitUntil(t) if t <= next) {
                event_loop.set_control_flow(ControlFlow::WaitUntil(next));
            }
        } else {
            self.eframe().about_to_wait(event_loop);
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe().resumed(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.eframe().new_events(event_loop, cause);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: eframe::UserEvent) {
        self.eframe().user_event(event_loop, event);
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.eframe().device_event(event_loop, id, event);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe().suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe().exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe().memory_warning(event_loop);
    }
}

/// The last error eframe logged: run on a loop not its own, it says nowhere else why it ended.
struct Logged(Mutex<Option<String>>);

static LOGGED: Logged = Logged(Mutex::new(None));

impl log::Log for Logged {
    fn enabled(&self, of: &log::Metadata) -> bool {
        of.level() == log::Level::Error && of.target().starts_with("eframe")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

/// Opens the window named `name` as `options` say, what `made` makes in it; returns when it is
/// closed, or with why it could not go on. While it handles an event, its thread has the turn of
/// `turns`, those of the window's device ([`Window::of`]).
pub fn open(name: &str, options: eframe::NativeOptions, made: eframe::AppCreator, closing: Closing, turns: Turns) -> Result<(), String> {
    if log::set_logger(&LOGGED).is_ok() {
        log::set_max_level(log::LevelFilter::Error);
    }
    let events = EventLoop::with_user_event().build().map_err(|e| e.to_string())?;
    let app = eframe::create_native(name, options, made, &events);
    events.run_app(&mut Closed { app, turns, closing, own: None, made: None }).map_err(|e| e.to_string())?;
    let logged = LOGGED.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    logged.map_or(Ok(()), Err)
}

/// A window's device.
pub struct Window {
    state: RenderState,
    painters: Painters,
}

/// How a window's device is opened: on the GPU programs run on where that can draw the window,
/// with what making pictures there takes.
pub fn configuration() -> WgpuConfiguration {
    let mut all = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(new) = &mut all.wgpu_setup {
        // No names on the device's objects unless asked for: naming one is not safe beside another
        // instance in the process, which a program running in it or a device looked at opens.
        if std::env::var_os("WGPU_DEBUG").is_none() {
            new.instance_descriptor.flags.remove(wgpu::InstanceFlags::DEBUG);
        }
        new.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            let can = |a: &wgpu::Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
            paint::adapter(adapters, &can).map(|i| adapters[i].clone()).ok_or_else(|| "no GPU adapter draws this window".into())
        }));
        let base = new.device_descriptor.clone();
        new.device_descriptor = Arc::new(move |adapter| paint::descriptor(adapter, base(adapter)));
    }
    all
}

impl Window {
    /// The window drawn by `state`, its device submitted to in `turns`.
    pub fn of(state: RenderState, turns: &Turns) -> Arc<Window> {
        let painters = Painters::on(&state.device, &state.queue, &state.adapter.get_info(), turns);
        Arc::new(Window { state, painters })
    }

    /// Whether pictures are made here of values of type `ty` given in shared memory.
    pub fn shows(&self, ty: &str) -> bool {
        self.painters.shows(ty)
    }

    /// The picture of `output` for the editor's window, SDR, in shared memory, or why there is none; it waits for the device.
    pub(crate) fn paint(&self, output: &Output, extent: Option<[u32; 2]>) -> Result<wgpu::Texture, String> {
        self.painters.paint(output, extent, &Display::SDR, WHITE_POINT)
    }
}

/// Whether `output` came in shared memory, without its words.
pub fn wordless(output: &Output) -> bool {
    output.words.is_empty() && output.shared.as_ref().is_some_and(|s| s.words > 0)
}

/// `output` with its words, read back by `window` where it came without; it then waits for the
/// device.
pub fn worded(output: &Output, window: Option<&Window>) -> Result<Output, String> {
    match window {
        _ if !wordless(output) => Ok(output.clone()),
        Some(w) => w.painters.words(output),
        None => Err("it is in shared memory, and no window's device opens it".into()),
    }
}

/// A texture of the window's device where the UI draws it by its number, until dropped.
pub(crate) struct Placed {
    id: TextureId,
    size: Vec2,
    window: Arc<Window>,
}

fn size(texture: &wgpu::Texture) -> Vec2 {
    Vec2::new(texture.width() as f32, texture.height() as f32)
}

impl Placed {
    pub fn new(window: Arc<Window>, texture: &wgpu::Texture) -> Placed {
        let view = texture.create_view(&Default::default());
        let id = window.state.renderer.write().register_native_texture(&window.state.device, &view, wgpu::FilterMode::Nearest);
        Placed { id, size: size(texture), window }
    }

    /// Another picture in its place.
    pub fn set(&mut self, texture: &wgpu::Texture) {
        let view = texture.create_view(&Default::default());
        let state = &self.window.state;
        state.renderer.write().update_egui_texture_from_wgpu_texture(&state.device, &view, wgpu::FilterMode::Nearest, self.id);
        self.size = size(texture);
    }

    pub fn id(&self) -> TextureId {
        self.id
    }

    pub fn size(&self) -> Vec2 {
        self.size
    }
}

impl Drop for Placed {
    fn drop(&mut self) {
        self.window.state.renderer.write().free_texture(&self.id);
    }
}
