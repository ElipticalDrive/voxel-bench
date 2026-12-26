//! The device the window is drawn by: how it is opened, so that what programs give in shared memory
//! is opened there, and the pictures made on it ([`mr_parts::paint`]). Where there is no window,
//! or its device opens no shared memory, every output is asked for as its words.
use std::sync::Arc;

use eframe::{
    egui_wgpu::{RenderState, WgpuConfiguration, WgpuSetup},
    wgpu,
};
use egui::{TextureId, Vec2};
use mr_core::compile::Output;
use mr_parts::display::{Display, WHITE_POINT};
use mr_parts::paint::{self, Painters};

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
    /// The window drawn by `state`.
    pub fn of(state: RenderState) -> Arc<Window> {
        let painters = Painters::on(&state.device, &state.queue, &state.adapter.get_info());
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
