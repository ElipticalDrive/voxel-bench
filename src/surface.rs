//! What a window's pixels are drawn on: a surface of linear light where the system offers one and
//! the display's headroom is known, else one of 8-bit codes, SDR. Which is chosen once, when the
//! window opens ([`headroom`]), and why it is SDR is said in words. What the system says of the
//! display stands before the user's setting: no light above white goes to one said to show none.
//!
//! The surface of linear light is scRGB's: half floats, the primaries those of the colour given out
//! and 1.0 at 80 cd/m2, the codes of [`Curve::Linear`]. One of the perceptual quantizer is not taken:
//! it expects other primaries, which the mapping to a display does not convert to.
//!
//! On Wayland the compositor is told here what the codes stand for, not by the driver, whose word
//! for linear light may cut all above 1.0 or take 1.0 for white.
use std::{num::NonZeroU32, sync::Arc};

use mr_parts::{
    display::{Curve, Display, WHITE_POINT},
    image::{HIGHEST, Image, Seen},
};
use wgpu::{SurfaceColorSpaces, SurfaceFormatCapabilities, TextureFormat};
use winit::window::Window;

/// The light above full white a display shows, as it is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Headroom {
    /// The user's setting, in whole bits.
    Set(u32),
    /// The most light the system says the display gives, in cd/m2.
    Most(f64),
}

impl Headroom {
    /// The most light the display gives, in cd/m2, white at the default white point.
    #[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
    fn most(self) -> f64 {
        match self {
            Headroom::Set(bits) => WHITE_POINT * f64::from(1u32 << bits),
            Headroom::Most(light) => light,
        }
    }

    /// The display a picture whose 1.0 is `white` cd/m2 is shown on: of the light the display
    /// gives, the whole bits above that white, none past what it shows.
    pub fn display(self, white: f64) -> Display {
        let headroom = match self {
            Headroom::Set(bits) => bits,
            Headroom::Most(light) => (light / white).log2().floor().clamp(0.0, f64::from(HIGHEST)) as u32,
        };
        Display { curve: Curve::Linear, headroom }
    }
}

/// The light of a display as it is set now, in cd/m2: of the desktop's white, and the most it gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    pub white: f64,
    pub most: f64,
}

/// What a system says of the display a window is on, light being the light the window's codes
/// stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// Whether it is in HDR now, showing light above the desktop's white; `None`: not told.
    pub hdr: Option<bool>,
    /// The most light it gives, in cd/m2; `None`: not told.
    pub most: Option<f64>,
    /// The light of the desktop's white, in cd/m2; `None`: not told.
    pub white: Option<f64>,
}

impl Told {
    /// Of a system that shows a window's reference white, [`WHITE_POINT`] in linear light, as the
    /// desktop's own, and says the light of each of its displays (`None`: not of this one). Which of
    /// them the window comes to stand on it does not say, so what does not hold of all is not told;
    /// where all go above white, the least does.
    #[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
    fn of_displays(all: &[Option<Lit>]) -> Told {
        let above = |lit: &Option<Lit>| lit.filter(|l| l.white > 0.0).map(|l| l.most / l.white);
        let Some(above) = all.iter().map(above).collect::<Option<Vec<f64>>>().filter(|a| !a.is_empty()) else {
            return Told::default();
        };
        let least = above.iter().copied().fold(f64::INFINITY, f64::min);
        let (some, every) = (above.iter().any(|a| *a > 1.0), least > 1.0);
        Told { hdr: (some == every).then_some(every), most: every.then_some(least * WHITE_POINT), white: Some(WHITE_POINT) }
    }

    /// The light, in cd/m2, a picture's 1.0 is drawn at whose white point is `white`: at the default
    /// white point the desktop's white where that is told, the user's offset moving it from there.
    fn placed(&self, white: f64) -> f64 {
        white * self.white.filter(|w| w.is_finite() && *w > 0.0).unwrap_or(WHITE_POINT) / WHITE_POINT
    }

    /// What is said of a window of linear light whose picture goes `bits` above white.
    fn said(&self, bits: u32) -> String {
        match self.hdr {
            Some(_) => format!("the window is HDR: {bits} bits above the default white"),
            None => format!(
                "the window is of linear light, {bits} bits above the default white; whether its display is in HDR \
                 is not known, the system does not say: where white is darker in it than the desktop's, \
                 the display is not, and --headroom=0 shows the picture as it should be"
            ),
        }
    }
}

/// The headroom of the display a window is drawn for in linear light, the formats `offered` for its
/// surface, the display being as `told`, the user's setting `set`; or why the window is SDR. The
/// setting, 0 asking for SDR, stands before the headroom the system says, not before the display's
/// state: one in SDR shows nothing above white, whatever is set.
pub fn headroom(offered: &[SurfaceFormatCapabilities], told: Told, set: Option<u32>) -> Result<Headroom, String> {
    let linear = |f: &SurfaceFormatCapabilities| f.format == TextureFormat::Rgba16Float && f.color_spaces.contains(SurfaceColorSpaces::EXTENDED_SRGB_LINEAR);
    match (set, told) {
        (Some(0), _) => Err("--headroom=0 asks for it".into()),
        _ if !offered.iter().any(linear) => Err("the system offers no window of linear light (scRGB)".into()),
        (_, Told { hdr: Some(false), .. }) => Err("the display is in SDR, as the system says: turn HDR on in the system's display settings, then open the window again".into()),
        (Some(bits), _) => Ok(Headroom::Set(bits)),
        (None, Told { most: Some(light), .. }) if light.is_finite() && light > 0.0 => Ok(Headroom::Most(light)),
        _ => Err("the system offers HDR but does not say how far above white the display goes: --headroom=BITS says it".into()),
    }
}

/// The user's setting `--headroom=BITS`, if given.
pub fn setting() -> Result<Option<u32>, String> {
    let given = std::env::args().find_map(|a| a.strip_prefix("--headroom=").map(str::to_string));
    let bits = |v: String| v.parse().ok().filter(|b| *b <= HIGHEST).ok_or(format!("bad `--headroom={v}`: whole bits above white, 0 (SDR) to {HIGHEST}"));
    given.map(bits).transpose()
}

/// A window's surface, for drawing pixels.
pub enum Surface {
    /// 8-bit codes, SDR.
    Codes(softbuffer::Surface<Arc<Window>, Arc<Window>>),
    Light(Box<Light>),
}

/// A surface of linear light, on the device `device`.
pub struct Light {
    /// Told what the window's codes stand for, as long as it is kept.
    #[cfg(all(unix, not(target_os = "macos")))]
    _compositor: Option<crate::wayland::Compositor>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// Whether it is configured as `config` says.
    fits: bool,
    headroom: Headroom,
    told: Told,
}

impl Surface {
    /// `window`'s, in linear light where [`headroom`] finds one with the user's setting `set`;
    /// where it is SDR, why is said.
    pub fn of(window: &Arc<Window>, set: Option<u32>) -> Result<Surface, String> {
        match Light::of(window, set) {
            Ok(light) => {
                let bits = light.headroom.display(light.told.placed(WHITE_POINT)).headroom;
                eprintln!("{}", light.told.said(bits));
                return Ok(Surface::Light(Box::new(light)));
            }
            Err(why) => eprintln!("the window is SDR: {why}"),
        }
        let context = softbuffer::Context::new(window.clone()).map_err(|e| e.to_string())?;
        softbuffer::Surface::new(&context, window.clone()).map(Surface::Codes).map_err(|e| e.to_string())
    }

    /// Draws `seen`, whose 1.0 is `white` cd/m2, over the whole window, `w` x `h`, nearest pixel;
    /// whether it was, the window not taking it now where not.
    pub fn draw(&mut self, seen: Seen, white: f64, [w, h]: [NonZeroU32; 2]) -> bool {
        match self {
            Surface::Codes(surface) => {
                if surface.resize(w, h).is_err() {
                    return false;
                }
                let Ok(mut buffer) = surface.buffer_mut() else { return false };
                // 0RGB words.
                stretch(&seen.on::<u8>(&Display::SDR, white), &mut buffer, [w.get(), h.get()], |[r, g, b]| u32::from_be_bytes([0, r, g, b]));
                buffer.present().is_ok()
            }
            Surface::Light(light) => {
                let white = light.told.placed(white);
                let image = seen.on::<u16>(&light.headroom.display(white), white);
                light.draw(&image, [w.get(), h.get()]).is_some()
            }
        }
    }
}

/// `image` over the whole of `pixels`, `w` a row and `h` rows, nearest pixel, each made by `pixel`
/// of its three codes.
fn stretch<C: Copy, P>(image: &Image<C>, pixels: &mut [P], [w, h]: [u32; 2], pixel: impl Fn([C; 3]) -> P) {
    for y in 0..h {
        let sy = (y as u64 * image.h as u64 / h as u64) as usize;
        for x in 0..w {
            let sx = (x as u64 * image.w as u64 / w as u64) as usize;
            pixels[(y * w + x) as usize] = pixel(image.rgb[sy * image.w as usize + sx]);
        }
    }
}

/// A pixel of half floats, opaque, from its three codes.
fn halves([r, g, b]: [u16; 3]) -> [[u8; 2]; 4] {
    // The half float 1.0.
    [r, g, b, 0x3c00].map(u16::to_ne_bytes)
}

impl Light {
    fn of(window: &Arc<Window>, set: Option<u32>) -> Result<Light, String> {
        if set == Some(0) {
            // No device is opened for a window that is to be SDR.
            headroom(&[], Told::default(), set)?;
        }
        let mut asked = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        // No names on the device's objects unless asked for: naming one is not safe beside another
        // instance in the process.
        if std::env::var_os("WGPU_DEBUG").is_none() {
            asked.flags.remove(wgpu::InstanceFlags::DEBUG);
        }
        let instance = wgpu::Instance::new(asked);
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
        let can = |a: &wgpu::Adapter| a.is_surface_supported(&surface);
        let adapter = &adapters[mr_parts::paint::adapter(&adapters, &can).ok_or("no GPU draws this window")?];
        let able = surface.get_capabilities(adapter);
        // Pixels are written into it, not drawn; and where 1.0 is not 80 cd/m2 but the system's
        // white (macOS), its codes are not the linear ones.
        let written = able.usages.contains(wgpu::TextureUsages::COPY_DST) && !cfg!(target_os = "macos");
        let info = surface.display_hdr_info(adapter);
        let lit = |of: fn(wgpu::DisplayLuminance) -> Option<f32>| info.luminance.and_then(of).map(f64::from);
        let told = Told { hdr: info.coarse.and_then(|c| c.high_dynamic_range), most: lit(|l| l.max_nits), white: lit(|l| l.sdr_white_nits) };
        #[cfg(all(unix, not(target_os = "macos")))]
        let mut compositor = crate::wayland::Compositor::of(window);
        #[cfg(all(unix, not(target_os = "macos")))]
        let told = compositor.as_mut().map_or(told, |c| Told::of_displays(&c.displays()));
        let headroom = headroom(if written { &able.format_capabilities } else { &[] }, told, set)?;
        let color_space = wgpu::SurfaceColorSpace::ExtendedSrgbLinear;
        // Where the compositor is told here what the codes stand for, the driver is to say nothing
        // of them: it says nothing of sRGB's.
        #[cfg(all(unix, not(target_os = "macos")))]
        let color_space = {
            let silent = able.format_capabilities.iter().any(|f| f.format == TextureFormat::Rgba16Float && f.color_spaces.contains(SurfaceColorSpaces::SRGB));
            let [one, white, most] = [mr_parts::display::LINEAR_ONE.into(), WHITE_POINT, headroom.most()].map(|l| l.round() as u32);
            let said = silent && compositor.as_mut().is_some_and(|c| c.linear(one, white, most));
            if said { wgpu::SurfaceColorSpace::Srgb } else { color_space }
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST,
            format: TextureFormat::Rgba16Float,
            color_space,
            width: 0,
            height: 0,
            desired_maximum_frame_latency: 2,
            // The newest picture at each refresh, none waited for, where there is such a mode.
            present_mode: [wgpu::PresentMode::Mailbox].into_iter().find(|m| able.present_modes.contains(m)).unwrap_or(wgpu::PresentMode::Fifo),
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        Ok(Light {
            #[cfg(all(unix, not(target_os = "macos")))]
            _compositor: compositor,
            surface, device, queue, config, fits: false, headroom, told,
        })
    }

    /// Draws `image` over the whole surface, `size` large; `None`: not now, the surface being hidden
    /// or no longer fitting its window (it is fitted at the next).
    fn draw(&mut self, image: &Image<u16>, size: [u32; 2]) -> Option<()> {
        let [w, h] = size;
        if !self.fits || [self.config.width, self.config.height] != size {
            [self.config.width, self.config.height] = size;
            self.surface.configure(&self.device, &self.config);
            self.fits = true;
        }
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                self.fits = false;
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.fits = false;
                return None;
            }
            _ => return None,
        };
        let mut pixels = vec![[[0u8; 2]; 4]; w as usize * h as usize];
        stretch(image, &mut pixels, size, halves);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * w), rows_per_image: None };
        let bytes = pixels.as_flattened().as_flattened();
        self.queue.write_texture(texture.texture.as_image_copy(), bytes, layout, texture.texture.size());
        self.queue.submit([]);
        self.queue.present(texture);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(all: &[(TextureFormat, SurfaceColorSpaces)]) -> Vec<SurfaceFormatCapabilities> {
        all.iter().map(|&(format, color_spaces)| SurfaceFormatCapabilities { format, color_spaces }).collect()
    }

    /// The window is in linear light where a surface of it is offered and the display's headroom is
    /// told or set, the setting first, and the display is not said to be in SDR; else SDR, each time
    /// for a reason of its own. The perceptual quantizer's surface, of other primaries, is no such
    /// surface.
    #[test]
    fn hdr_is_chosen_where_offered_and_its_headroom_known() {
        use TextureFormat::{Bgra8Unorm, Rgb10a2Unorm, Rgba16Float};
        let sdr = offered(&[(Bgra8Unorm, SurfaceColorSpaces::SRGB), (Rgb10a2Unorm, SurfaceColorSpaces::SRGB | SurfaceColorSpaces::BT2100_PQ), (Rgba16Float, SurfaceColorSpaces::SRGB)]);
        let mut hdr = sdr.clone();
        hdr.extend(offered(&[(Rgba16Float, SurfaceColorSpaces::EXTENDED_SRGB_LINEAR)]));
        let bright = Told { hdr: Some(true), most: Some(1000.0), white: None };
        let nothing = Told::default();

        assert_eq!(headroom(&hdr, bright, None), Ok(Headroom::Most(1000.0)));
        assert_eq!(headroom(&hdr, nothing, Some(2)), Ok(Headroom::Set(2)));
        assert_eq!(headroom(&hdr, bright, Some(1)), Ok(Headroom::Set(1)), "the user's setting first");

        let refused = |offered: &[_], told, set, says: &str| {
            let why = headroom(offered, told, set).unwrap_err();
            assert!(why.contains(says), "{why}");
        };
        for none in [&[][..], &sdr] {
            refused(none, bright, None, "offers no window of linear light");
            refused(none, nothing, Some(2), "offers no window of linear light");
        }
        refused(&hdr, nothing, None, "--headroom=BITS");
        refused(&hdr, Told { most: Some(0.0), ..bright }, None, "--headroom=BITS");
        refused(&hdr, Told { hdr: Some(false), ..bright }, None, "is in SDR");
        refused(&hdr, bright, Some(0), "--headroom=0");
        // What the system says of the display's state stands before the user's setting.
        refused(&hdr, Told { hdr: Some(false), ..bright }, Some(2), "is in SDR");
    }

    /// What a system says of its displays is told of the window's as far as it holds of all: in SDR
    /// where none goes above its white, in HDR where each does, by the least of them.
    #[test]
    fn displays_tell_what_holds_of_all_of_them() {
        let (sdr, hdr, brighter) = (Lit { white: 200.0, most: 200.0 }, Lit { white: 250.0, most: 1000.0 }, Lit { white: 100.0, most: 1000.0 });
        let told = |all: &[Option<Lit>]| Told::of_displays(all);
        let white = Some(WHITE_POINT);
        assert_eq!(told(&[Some(sdr)]), Told { hdr: Some(false), most: None, white });
        assert_eq!(told(&[Some(sdr), Some(sdr)]).hdr, Some(false));
        // Four times the desktop's white, which the window's 203 cd/m2 are shown as.
        assert_eq!(told(&[Some(hdr)]), Told { hdr: Some(true), most: Some(812.0), white });
        assert_eq!(told(&[Some(brighter), Some(hdr)]), told(&[Some(hdr)]));
        assert_eq!(told(&[Some(sdr), Some(hdr)]), Told { hdr: None, most: None, white });
        for unsaid in [&[][..], &[None], &[Some(hdr), None], &[Some(Lit { white: 0.0, most: 80.0 })]] {
            assert_eq!(told(unsaid), Told::default());
        }
    }

    /// Only a display said to be in HDR has its window called HDR.
    #[test]
    fn a_display_of_unknown_state_is_said_to_be_one() {
        let said = |hdr| Told { hdr, ..Told::default() }.said(2);
        assert!(said(Some(true)).contains("is HDR: 2 bits"));
        assert!(!said(None).contains("is HDR") && said(None).contains("not known") && said(None).contains("--headroom=0"));
    }

    /// The default white point is drawn at the desktop's white where it is told, the user's offset
    /// from it in proportion; the headroom is counted from there.
    #[test]
    fn white_is_the_desktops_where_told() {
        let told = |white| Told { white, ..Told::default() };
        assert_eq!([told(None), told(Some(203.0)), told(Some(0.0))].map(|t| t.placed(203.0)), [203.0; 3]);
        assert_eq!([told(Some(400.0)).placed(203.0), told(Some(400.0)).placed(406.0)], [400.0, 800.0]);
        assert_eq!(Headroom::Most(1000.0).display(told(Some(400.0)).placed(203.0)).headroom, 1);
    }

    /// The headroom is of the picture's own white: the whole bits of light the display gives above
    /// it, never past what it gives, and never past the most a colour is written with.
    #[test]
    fn the_headroom_is_whole_bits_above_the_pictures_white() {
        let bits = |light, white| Headroom::Most(light).display(white).headroom;
        assert_eq!([bits(1000.0, 203.0), bits(812.0, 203.0), bits(811.0, 203.0), bits(1000.0, 480.0)], [2, 2, 1, 1]);
        assert_eq!([bits(150.0, 203.0), bits(1e9, 80.0)], [0, HIGHEST]);
        assert_eq!([Headroom::Set(2), Headroom::Most(700.0)].map(Headroom::most), [812.0, 700.0]);
        assert_eq!(Headroom::Set(3).display(480.0), Display { curve: Curve::Linear, headroom: 3 });
    }

    /// Light above white reaches the surface: at the white point of 160 cd/m2, full white is
    /// scRGB's 2.0 and light twice that its 4.0, what lies above the headroom clipped to it; the
    /// picture is stretched over the window, each pixel opaque.
    #[test]
    fn light_above_white_reaches_the_surface() {
        let light = [1.0, 2.0, 9.0, 0.0];
        let seen = Seen { w: 4, h: 1, colours: Box::new(light.into_iter().map(|c| mr_parts::image::Rgb([c; 3]))) };
        let image = seen.on::<u16>(&Headroom::Set(1).display(160.0), 160.0);
        let mut pixels = vec![[[0; 2]; 4]; 16];
        stretch(&image, &mut pixels, [8, 2], halves);
        let of = |k: usize| pixels[k].map(u16::from_ne_bytes);
        let (one, two, four) = (0x3c00, 0x4000, 0x4400);
        for row in [0, 8] {
            assert_eq!([0, 1, 2, 5, 7].map(|x| of(row + x)), [[two, two, two, one], [two, two, two, one], [four, four, four, one], [four, four, four, one], [0, 0, 0, one]]);
        }
    }
}
