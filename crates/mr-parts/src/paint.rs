//! Pictures made on the device a window is drawn by, of values given in shared memory
//! ([`mr_core::compile::Shared`]): nothing of them passes through the host. An API that can says
//! so ([`Painting`], a `pub fn painting()` in its `mod.rs`), the types shown say each element's
//! colour in its language ([`Observer::code`](crate::Observer)), and the display's one mapping
//! ([`crate::display`]) is applied there as [`crate::image::Seen::on`] applies it here. A window
//! drawn by wgpu opens its device as [`adapter`] and [`descriptor`] say, and asks [`Painters`].
use std::{collections::HashMap, sync::{Mutex, PoisonError}};

use mr_core::compile::{Output, Shared};

use crate::display::Display;

/// Whether a window can be drawn by an adapter.
pub type Draws<'a> = dyn Fn(&wgpu::Adapter) -> bool + 'a;

/// How an API makes pictures on the device a window is drawn by.
#[derive(Clone, Copy)]
pub struct Painting {
    /// Of the adapters given, those a window can be drawn by as the test says, the one this API
    /// opens for its first device slot; one that shares memory with it, else any.
    pub adapter: fn(&[wgpu::Adapter], &Draws) -> Option<usize>,
    /// What a window's device of the adapter is to have on for it, where the adapter offers it.
    pub features: fn(&wgpu::Adapter) -> wgpu::Features,
    /// It on a window's device, `None` where that opens no memory shared between processes.
    pub on: fn(&wgpu::Device, &wgpu::Queue, &wgpu::AdapterInfo) -> Option<Box<dyn Painter>>,
}

/// An API on a window's device. Both wait for the device: for a thread that is not the window's.
pub trait Painter: Send + Sync {
    /// The picture of the value `shared` holds over a grid of `extent`, row by row, elements of
    /// `stride` words; `code`: the colour of one, in this API's language
    /// ([`crate::Observer::code`]). It is in the codes of the display `on` names, 1.0 being the
    /// cd/m2 beside it, and to be bound: `Rgba8Unorm`, `Rgb10a2Unorm` or `Rgba16Float`, whichever
    /// holds such codes. Or why there is none.
    fn paint(&self, shared: &Shared, code: &str, stride: usize, extent: [u32; 2], on: (&Display, f64)) -> Result<wgpu::Texture, String>;
    /// The words `shared` holds, read back; or why they are not.
    fn words(&self, shared: &Shared) -> Result<Vec<u32>, String>;
}

/// Of `adapters`, those a window can be drawn by as `can` says, the one it is best drawn by:
/// where programs run, so that their values are shown without passing through the host.
pub fn adapter(adapters: &[wgpu::Adapter], can: &Draws) -> Option<usize> {
    crate::paintings().iter().find_map(|(_, p)| (p.adapter)(adapters, can))
}

/// `base`, how a window's device of `adapter` is opened, with what making pictures there takes:
/// the features the APIs ask, and values as large as the adapter binds.
pub fn descriptor(adapter: &wgpu::Adapter, base: wgpu::DeviceDescriptor<'static>) -> wgpu::DeviceDescriptor<'static> {
    let asked = crate::paintings().iter().fold(wgpu::Features::empty(), |all, (_, p)| all | (p.features)(adapter));
    let (most, limits) = (adapter.limits(), base.required_limits);
    let required_limits = wgpu::Limits {
        max_buffer_size: limits.max_buffer_size.max(most.max_buffer_size),
        max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size.max(most.max_storage_buffer_binding_size),
        ..limits
    };
    wgpu::DeviceDescriptor { required_features: base.required_features | asked, required_limits, ..base }
}

/// Every API that makes pictures on one window's device, there.
pub struct Painters {
    all: Vec<(&'static str, Box<dyn Painter>)>,
    /// Whether values of a type are shown so, by its name, as looked up.
    shown: Mutex<HashMap<String, bool>>,
}

impl Painters {
    /// Those on the window's `device`, of the adapter `info` tells of; none where it opens no
    /// shared memory.
    pub fn on(device: &wgpu::Device, queue: &wgpu::Queue, info: &wgpu::AdapterInfo) -> Painters {
        let all = crate::paintings().into_iter().filter_map(|(api, p)| Some((api, (p.on)(device, queue, info)?)));
        Painters { all: all.collect(), shown: Mutex::default() }
    }

    /// Whether a picture is made here of values of stored type `ty` (named as
    /// [`mr_core::Port::category_name`] names it), given in shared memory by an API that can.
    pub fn shows(&self, ty: &str) -> bool {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(shows) = shown.get(ty) {
            return *shows;
        }
        let observer = crate::observed(ty, &[]);
        let shows = observer.is_some_and(|(_, o)| self.all.iter().any(|(api, _)| o.code_for(api).is_some()));
        shown.insert(ty.into(), shows);
        shows
    }

    /// The painter of the API that gave `output`, and its shared memory.
    fn of<'a>(&'a self, output: &'a Output) -> Result<(&'a dyn Painter, &'a Shared), String> {
        let shared = output.shared.as_ref().ok_or("it is not in shared memory")?;
        let painter = self.all.iter().find(|(api, _)| *api == shared.api);
        let (_, painter) = painter.ok_or_else(|| format!("the window's device opens no memory of the API {}", shared.api))?;
        Ok((&**painter, shared))
    }

    /// The picture of what is [`crate::seen`] of `output`, in the codes of `display`, 1.0 being
    /// `white` cd/m2, made on the window's device of its shared memory; or why there is none.
    pub fn paint(&self, output: &Output, extent: Option<[u32; 2]>, display: &Display, white: f64) -> Result<wgpu::Texture, String> {
        let (painter, shared) = self.of(output)?;
        let (stride, observer) = crate::observed(&output.ty, &output.parts).ok_or_else(|| format!("no observer shows {}", output.ty))?;
        let code = observer.code_for(&shared.api).ok_or_else(|| format!("the observer of {} has no code for the API {}", output.ty, shared.api))?;
        let extent = output.extent.or(extent).ok_or("it was written over no grid")?;
        let [w, h] = extent;
        if w == 0 || h == 0 || w as usize * h as usize * stride != shared.words {
            return Err(format!("its {} words do not fill a grid of {w} x {h}", shared.words));
        }
        painter.paint(shared, code, stride, extent, (display, white))
    }

    /// `output` with its words, read back from its shared memory by the window's device: what is
    /// held, whatever its program does since. Or why they are not.
    pub fn words(&self, output: &Output) -> Result<Output, String> {
        let (painter, shared) = self.of(output)?;
        Ok(Output { words: painter.words(shared)?.into(), ..output.clone() })
    }
}
