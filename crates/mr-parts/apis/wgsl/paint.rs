//! Pictures made on the device a window is drawn by ([`crate::paint`]): shared memory opened
//! there ([`super::shared`]), one compute pass turning each element into the display's codes, and
//! these copied into a texture.
use std::borrow::Borrow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use mr_core::compile::Shared;

use super::gpu::{self, Binding, Gpu, Groups, Held};
use crate::display::{Curve, Display, HALF_MOST, LINEAR_ONE, PQ, PQ_FULL};
use crate::paint::{Painter, Painting, Turns};

pub(super) const PAINTING: Painting = Painting { adapter: gpu::for_a_window, features: gpu::shares_memory, on };

/// This API on a window's device.
struct OnWindow(Arc<Gpu>);

fn on(device: &wgpu::Device, queue: &wgpu::Queue, info: &wgpu::AdapterInfo, turns: &Turns) -> Option<Box<dyn Painter>> {
    let gpu = Gpu::over(device, queue, info, turns);
    super::shared::opens(&gpu).then(|| Box::new(OnWindow(Arc::new(gpu))) as Box<dyn Painter>)
}

impl Painter for OnWindow {
    fn paint(&self, shared: &Shared, code: &str, stride: usize, extent: [u32; 2], on: (&Display, f64)) -> Result<wgpu::Texture, String> {
        // Held until the device has read it: its maker writes nothing else into it before.
        self.contained(|gpu| picture(gpu, || Held::opened(gpu, shared), code, stride, extent, on))
    }

    fn words(&self, shared: &Shared) -> Result<Vec<u32>, String> {
        self.contained(|gpu| {
            let mut words = [vec![]];
            gpu.read(&[(&Held::opened(gpu, shared)?, shared.words)], &mut words);
            let [words] = words;
            Ok(words)
        })
    }
}

impl OnWindow {
    /// What `work` gives; a device failing under it is a reason, never the window's end.
    fn contained<T>(&self, work: impl FnOnce(&Arc<Gpu>) -> Result<T, String>) -> Result<T, String> {
        catch_unwind(AssertUnwindSafe(|| work(&self.0))).unwrap_or_else(|panic| {
            let said = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
            Err(format!("{}: {}", self.0.name, said.unwrap_or_else(|| "the device failed".into())))
        })
    }
}

/// How many texels a row of the codes is a multiple of: rows copied into a texture start at so
/// many bytes, four a texel (or eight).
const ROW: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT / 4;

/// One element's colour is `shown`, given with the pass; `grid`: width, height, the texels of a row
/// of `codes`, the words of an element, the bits of the light of 1.0 in cd/m2.
const PASS: &str = "
@group(0) @binding(0) var<storage, read> words: array<u32>;
@group(0) @binding(1) var<storage, read_write> codes: array<u32>;
@group(0) @binding(2) var<storage, read> grid: array<u32>;
fn code(c: f32) -> u32 {
    if (bitcast<u32>(c) & 0x7fffffffu) > 0x7f800000u { return 0u; }
    return encode(clamp(c, -$top, $top));
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x >= grid[0] || g.y >= grid[1] { return; }
    let c = shown((g.y * grid[0] + g.x) * grid[3]);
    let e = vec3<u32>(code(c.x), code(c.y), code(c.z));
    let t = g.y * grid[2] + g.x;
    $pack
}
";

/// A texture holding a display's codes, opaque: its format, the words of a texel, and the WGSL
/// writing texel `t` of the codes `e`. `None`: no format here holds codes of so many bits.
fn holding(display: &Display) -> Option<(wgpu::TextureFormat, u32, &'static str)> {
    match display.bits() {
        8 => Some((wgpu::TextureFormat::Rgba8Unorm, 1, "codes[t] = e.x | (e.y << 8u) | (e.z << 16u) | 0xff000000u;")),
        10 => Some((wgpu::TextureFormat::Rgb10a2Unorm, 1, "codes[t] = e.x | (e.y << 10u) | (e.z << 20u) | 0xc0000000u;")),
        // Half floats, 0x3c00 their 1.
        16 if display.curve == Curve::Linear => Some((
            wgpu::TextureFormat::Rgba16Float,
            2,
            "codes[2u * t] = e.x | (e.y << 16u);\n    codes[2u * t + 1u] = e.z | 0x3c000000u;",
        )),
        _ => None,
    }
}

/// The pass showing elements coloured by `code` on `display`, its codes written by `pack`: its
/// mapping ([`Display::code`]) in this API's language.
fn pass(code: &str, display: &Display, pack: &str) -> String {
    let whole = |bits: u32| format!("fn whole(share: f32) -> u32 {{ return u32(share * {:?} + 0.5); }}\n", ((1u64 << bits) - 1) as f32);
    let encode = match display.curve {
        Curve::Srgb { bits } => whole(bits) + "\
fn encode(c: f32) -> u32 {
    let light = max(c, 0.0) / $top;
    if light <= 0.0031308 { return whole(12.92 * light); }
    return whole(1.055 * pow(light, 1.0 / 2.4) - 0.055);
}
",
        Curve::Pq { bits } => {
            let [m1, m2, c1, c2, c3] = PQ;
            whole(bits) + &format!("\
fn encode(c: f32) -> u32 {{
    let y = pow(min(max(c, 0.0) * bitcast<f32>(grid[4]) / {PQ_FULL:?}, 1.0), {m1:?});
    return whole(pow(({c1:?} + {c2:?} * y) / (1.0 + {c3:?} * y), {m2:?}));
}}
")
        }
        Curve::Linear => format!("\
fn encode(c: f32) -> u32 {{
    let x = c * bitcast<f32>(grid[4]) / {LINEAR_ONE:?};
    let m = min(abs(x), {HALF_MOST:?});
    let b = bitcast<u32>(m);
    var code = ((b + 0xfffu + ((b >> 13u) & 1u)) >> 13u) - 114688u;
    if m < 0.00006103515625 {{ code = u32(round(m * 16777216.0)); }}
    if x < 0.0 && code > 0u {{ code |= 0x8000u; }}
    return code;
}}
"),
    };
    format!("{code}{encode}{PASS}").replace("$top", &format!("{:?}", display.top())).replace("$pack", pack)
}

/// The picture of what `value` gives, elements of `stride` words over a grid of `extent`, each
/// coloured by `code`, in the codes of a display, 1.0 being `white` cd/m2, there when this returns;
/// or why there is none. All it submits goes in one turn ([`gpu::Queue::turn`]), the opening of the
/// value with it: the window has a turn for each of its frames, and a picture waits for one of them.
fn picture<V: Borrow<Held>>(
    gpu: &Arc<Gpu>, value: impl FnOnce() -> Result<V, String>, code: &str, stride: usize, [w, h]: [u32; 2], (display, white): (&Display, f64),
) -> Result<wgpu::Texture, String> {
    let (format, words, pack) = holding(display).ok_or_else(|| format!("no texture holds codes of {} bits", display.bits()))?;
    let (limits, row) = (gpu.device.limits(), w.next_multiple_of(ROW));
    let most = limits.max_texture_dimension_2d;
    if w.max(h) > most {
        return Err(format!("a picture of {w} x {h} is larger than {} takes, {most}", gpu.name));
    }
    let made = gpu.pipeline(&pass(code, display, pack), &[Binding::Read, Binding::Write, Binding::Read])?;
    let turn = gpu.queue.turn();
    let value = value()?;
    let value: &Held = value.borrow();
    let bytes = value.buf.size().max(4 * u64::from(words) * u64::from(row) * u64::from(h));
    if bytes > limits.max_storage_buffer_binding_size {
        return Err(format!("{bytes} bytes are more than {} binds", gpu.name));
    }
    let codes = gpu.output(words as usize * row as usize * h as usize);
    let grid = gpu.upload(&[w, h, row, stride as u32, (white as f32).to_bits()]);
    gpu.dispatch(&made, &[&value.buf, &codes, &grid], &[], Groups::Fixed([w.div_ceil(8), h.div_ceil(8)]));
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * words * row), rows_per_image: None };
    let mut copy = gpu.device.create_command_encoder(&Default::default());
    copy.copy_buffer_to_texture(wgpu::TexelCopyBufferInfo { buffer: &codes, layout }, texture.as_image_copy(), size);
    let submitted = gpu.submitted([copy.finish()]);
    drop(turn);
    gpu.wait(submitted);
    Ok(texture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::shared;

    /// The texels of `texture`, of `words` words each, read back.
    fn texels(gpu: &Arc<Gpu>, texture: &wgpu::Texture, words: u32) -> Vec<Vec<u32>> {
        let (w, h) = (texture.width(), texture.height());
        let row = words * w.next_multiple_of(ROW);
        let into = gpu.output(row as usize * h as usize);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * row), rows_per_image: None };
        let mut copy = gpu.device.create_command_encoder(&Default::default());
        copy.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &into, layout }, texture.size());
        gpu.queue.submit([copy.finish()]);
        let (n, mut all) = ((row * h) as usize, [vec![]]);
        gpu.read(&[(&Held::new(gpu, into, n), n)], &mut all);
        all[0].chunks_exact(row as usize).flat_map(|r| r[..(words * w) as usize].chunks_exact(words as usize)).map(<[u32]>::to_vec).collect()
    }

    /// Of colours shared by the device programs run on, opened by a window's opened as a window
    /// opens it, the picture made there is the one made of the words, within a code: on a display
    /// of each curve, over every step of it, past both its ends, of no number, and over a grid
    /// whose rows are no multiple of what a copy asks. Skipped where no memory is shared, saying why.
    #[test]
    fn a_picture_made_on_a_windows_device_is_the_one_made_of_the_words() {
        let run = match Gpu::open(&[gpu::slots()[0].wanted()]) {
            Ok(g) => Arc::new(g),
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let extent = [77, 13];
        let odd = [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -0.0, 0.0, 1.0, 1.5, 0.003_130_8, 1e-40];
        let count = 3 * extent[0] as usize * extent[1] as usize;
        let words: Vec<u32> = (0..count).map(|k| odd.get(k).copied().unwrap_or(k as f32 / count as f32)).map(f32::to_bits).collect();
        let (_kept, text) = match shared::share(&run, &run.upload(&words), count, None) {
            Ok(shared) => shared,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let one = mr_core::backend::opening();
        let instance = gpu::instance();
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let adapter = &adapters[crate::paint::adapter(&adapters, &|_| true).unwrap()];
        assert_eq!(adapter.get_info().name, run.name, "a window is drawn by the GPU programs run on");
        let (device, queue) = pollster::block_on(adapter.request_device(&crate::paint::descriptor(adapter, Default::default()))).unwrap();
        drop(one);
        let turns = Turns::default();
        assert!(on(&device, &queue, &adapter.get_info(), &turns).is_some());
        let window = Arc::new(Gpu::over(&device, &queue, &adapter.get_info(), &turns));
        let opened = Held::new(&window, shared::open(&window, &text, count).unwrap(), count);

        // Each with the words of a texel, and a texel's three codes and its opacity.
        type Codes = fn(&[u32]) -> [u32; 4];
        let whole: [Codes; 2] = [|t| [0, 8, 16, 24].map(|s| t[0] >> s & 0xff), |t| [0, 10, 20, 30].map(|s| t[0] >> s & 0x3ff)];
        let displays: [(Display, u32, Codes, u32); 4] = [
            (Display::SDR, 1, whole[0], 0xff),
            (Display { curve: Curve::Srgb { bits: 10 }, headroom: 1 }, 1, whole[1], 3),
            (Display { curve: Curve::Pq { bits: 10 }, headroom: 2 }, 1, whole[1], 3),
            (Display { curve: Curve::Linear, headroom: 2 }, 2, |t| [t[0] & 0xffff, t[0] >> 16, t[1] & 0xffff, t[1] >> 16], 0x3c00),
        ];
        let white = 250.0;
        let mut shown = 0;
        let library = crate::library();
        let ports: Vec<_> = library.components().iter().flat_map(|(_, make)| {
            let c = make();
            c.inputs.into_iter().chain(c.outputs)
        }).collect();
        for observer in crate::observers() {
            let Some(code) = observer.code_for(super::super::NAME) else { continue };
            // The words of one element of the type it shows.
            let port = ports.iter().find(|p| p.ty == observer.ty).expect("a port of the type shown");
            let stride = port.stored.as_ref().expect("a stored type").words;
            let words = &words[..stride * extent[0] as usize * extent[1] as usize];
            for (display, words_each, codes, opaque) in &displays {
                let seen = |words| (observer.seen)(words, extent).expect("words filling the grid");
                let expected = seen(words).on::<u16>(display, white);
                let picture = picture(&window, || Ok(&opened), code, stride, extent, (display, white)).unwrap();
                let texels = texels(&window, &picture, *words_each);
                assert_eq!(texels.len(), expected.rgb.len());
                for (k, (t, e)) in texels.iter().zip(&expected.rgb).enumerate() {
                    let t = codes(t);
                    let near = t.iter().zip(e).all(|(t, e)| t.abs_diff(u32::from(*e)) <= 1);
                    assert!(near && t[3] == *opaque, "{display:?}, element {k}: {t:?} on the device, {e:?} of the words");
                }
                // The ends of the curve are met, not neared: what is no number or infinite.
                for (k, (colour, (t, e))) in seen(words).colours.zip(texels.iter().zip(&expected.rgb)).enumerate() {
                    for (j, _) in colour.iter().enumerate().filter(|(_, c)| !c.is_finite()) {
                        assert_eq!(codes(t)[j], u32::from(e[j]), "{display:?}, element {k}");
                    }
                }
            }
            shown += 1;
        }
        assert!(shown > 0, "an observer has code of this API");
        let large = picture(&window, || Ok(&opened), "", 1, [1, u32::MAX], (&Display::SDR, white)).unwrap_err();
        assert!(large.contains("larger than"), "{large}");
        let wide = Display { curve: Curve::Pq { bits: 12 }, headroom: 2 };
        let unheld = picture(&window, || Ok(&opened), "", 1, extent, (&wide, white)).unwrap_err();
        assert!(unheld.contains("codes of 12 bits"), "{unheld}");
    }
}
