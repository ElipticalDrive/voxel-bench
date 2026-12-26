//! What a Wayland compositor says of the light of its displays, and what a window's codes are said
//! to it to stand for: by the colour management protocol, which no graphics API passes on. Said
//! here, since what a driver says of linear light differs from one to the next: one has 1.0 be the
//! desktop's white, another the most light there is.
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::{Backend, ObjectId},
    delegate_noop,
    protocol::{wl_output::WlOutput, wl_registry, wl_surface::WlSurface},
};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::WpColorManagementOutputV1 as Managed,
    wp_color_management_surface_v1::WpColorManagementSurfaceV1 as Coloured,
    wp_color_manager_v1::{self as manager, Feature, Primaries, RenderIntent, TransferFunction, WpColorManagerV1 as Manager},
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1 as Creator,
    wp_image_description_info_v1::{self as info, WpImageDescriptionInfoV1 as Info},
    wp_image_description_v1::{self as description, WpImageDescriptionV1 as Description},
};
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
    window::Window,
};

use crate::surface::Lit;

/// What is heard of one image description.
#[derive(Default)]
struct Heard {
    /// The light of white, then the most, in cd/m2.
    white: Option<u32>,
    most: Option<u32>,
    /// Whether it may be used.
    ready: bool,
    /// Whether nothing more comes.
    ended: bool,
}

/// What the compositor offers, and what is heard of the descriptions asked after, in their order.
#[derive(Default)]
struct Asking {
    outputs: Vec<WlOutput>,
    manager: Option<Manager>,
    features: Vec<Feature>,
    curves: Vec<TransferFunction>,
    heard: Vec<Heard>,
}

/// What is asked of a description once it is ready.
#[derive(Clone, Copy)]
enum Asked {
    Light(usize),
    Nothing(usize),
}

/// The compositor a window is on, asked over the window's own connection.
pub struct Compositor {
    queue: EventQueue<Asking>,
    asking: Asking,
    manager: Manager,
    window: WlSurface,
    /// What says what the window's codes stand for, as long as it is there.
    coloured: Option<Coloured>,
}

impl Compositor {
    /// `window`'s, which must outlive it; `None`: it is on none, or on one without the protocol.
    pub fn of(window: &Window) -> Option<Compositor> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else { return None };
        let RawWindowHandle::Wayland(surface) = window.window_handle().ok()?.as_raw() else { return None };
        // SAFETY: the display and the surface are the window's, alive as long as it is.
        let (backend, id) = unsafe {
            let id = ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast()).ok()?;
            (Backend::from_foreign_display(display.display.as_ptr().cast()), id)
        };
        let connection = Connection::from_backend(backend);
        let window = WlSurface::from_id(&connection, id).ok()?;
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut asking = Asking::default();
        // What is offered, then what the manager can do.
        queue.roundtrip(&mut asking).ok()?;
        queue.roundtrip(&mut asking).ok()?;
        let manager = asking.manager.clone()?;
        Some(Compositor { queue, asking, manager, window, coloured: None })
    }

    /// Waits for all asked after: each is answered, by what it is or by a failure (the protocol's
    /// promise).
    fn hear(&mut self) -> Option<()> {
        while self.asking.heard.iter().any(|h| !h.ended) {
            self.queue.blocking_dispatch(&mut self.asking).ok()?;
        }
        Some(())
    }

    /// The light of each display; `None`: one it does not say it of.
    pub fn displays(&mut self) -> Vec<Option<Lit>> {
        let handle = self.queue.handle();
        self.asking.heard.clear();
        for (k, output) in self.asking.outputs.iter().enumerate() {
            let managed = self.manager.get_output(output, &handle, ());
            managed.get_image_description(&handle, Asked::Light(k));
            managed.destroy();
            self.asking.heard.push(Heard::default());
        }
        if self.hear().is_none() {
            return vec![];
        }
        let lit = |h: &Heard| Some(Lit { white: h.white?.into(), most: h.most?.into() });
        self.asking.heard.iter().map(lit).collect()
    }

    /// Says that the window's codes are linear light, the primaries sRGB's, 1.0 at `one` cd/m2, the
    /// desktop's white at `white` and the most at `most`; whether the compositor takes that.
    /// Nothing else may say it of this window.
    pub fn linear(&mut self, one: u32, white: u32, most: u32) -> bool {
        let needed = [Feature::Parametric, Feature::SetLuminances, Feature::SetMasteringDisplayPrimaries, Feature::ExtendedTargetVolume];
        if !needed.iter().all(|f| self.asking.features.contains(f)) || !self.asking.curves.contains(&TransferFunction::ExtLinear) {
            return false;
        }
        let handle = self.queue.handle();
        let creator = self.manager.create_parametric_creator(&handle, ());
        creator.set_primaries_named(Primaries::Srgb);
        creator.set_tf_named(TransferFunction::ExtLinear);
        creator.set_luminances(0, one, white);
        creator.set_mastering_luminance(0, most);
        self.asking.heard = vec![Heard::default()];
        let described = creator.create(&handle, Asked::Nothing(0));
        let taken = self.hear().is_some() && self.asking.heard[0].ready;
        if taken {
            let coloured = self.manager.get_surface(&self.window, &handle, ());
            coloured.set_image_description(&described, RenderIntent::Perceptual);
            self.coloured = Some(coloured);
        }
        described.destroy();
        taken
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        if let Some(coloured) = &self.coloured {
            coloured.destroy();
        }
        self.manager.destroy();
        let _ = self.queue.flush();
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Asking {
    fn event(asking: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, handle: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, .. } = event else { return };
        // The first version of each says all that is asked.
        if interface == WlOutput::interface().name {
            asking.outputs.push(registry.bind(name, 1, handle, ()));
        } else if interface == Manager::interface().name {
            asking.manager = Some(registry.bind(name, 1, handle, ()));
        }
    }
}

impl Dispatch<Manager, ()> for Asking {
    fn event(asking: &mut Self, _: &Manager, event: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            manager::Event::SupportedFeature { feature: WEnum::Value(f) } => asking.features.push(f),
            manager::Event::SupportedTfNamed { tf: WEnum::Value(c) } => asking.curves.push(c),
            _ => {}
        }
    }
}

impl Dispatch<Description, Asked> for Asking {
    fn event(asking: &mut Self, of: &Description, event: description::Event, asked: &Asked, _: &Connection, handle: &QueueHandle<Self>) {
        let (Asked::Light(k) | Asked::Nothing(k)) = *asked;
        match event {
            description::Event::Ready { .. } => {
                asking.heard[k].ready = true;
                match asked {
                    Asked::Light(_) => drop(of.get_information(handle, k)),
                    Asked::Nothing(_) => asking.heard[k].ended = true,
                }
            }
            description::Event::Failed { .. } => asking.heard[k].ended = true,
            _ => {}
        }
    }
}

impl Dispatch<Info, usize> for Asking {
    fn event(asking: &mut Self, _: &Info, event: info::Event, k: &usize, _: &Connection, _: &QueueHandle<Self>) {
        let heard = &mut asking.heard[*k];
        match event {
            info::Event::Luminances { reference_lum, .. } => heard.white = Some(reference_lum),
            info::Event::TargetLuminance { max_lum, .. } => heard.most = Some(max_lum),
            info::Event::Done => heard.ended = true,
            _ => {}
        }
    }
}

delegate_noop!(Asking: ignore WlOutput);
delegate_noop!(Asking: ignore WlSurface);
delegate_noop!(Asking: ignore Managed);
delegate_noop!(Asking: ignore Coloured);
delegate_noop!(Asking: ignore Creator);
