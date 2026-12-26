//! Pictures made on the device a window is drawn by ([`crate::paint`]): shared memory opened
//! there ([`super::shared`]), one compute pass turning each element into the display's codes, and
//! these copied into a texture.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use mr_core::compile::Shared;

use super::gpu::{self, Binding, Gpu, Groups, Held};
use crate::display::{Curve, Display};
use crate::paint::{Painter, Painting};

pub(super) const PAINTING: Painting = Painting { adapter: gpu::for_a_window, features: gpu::shares_memory, on };

/// This API on a window's device.
struct OnWindow(Arc<Gpu>);

fn on(device: &wgpu::Device, queue: &wgpu::Queue, info: &wgpu::AdapterInfo) -> Option<Box<dyn Painter>> {
    let gpu = Gpu::over(device, queue, info);
    super::shared::opens(&gpu).then(|| Box::new(OnWindow(Arc::new(gpu))) as Box<dyn Painter>)
}

impl Painter for OnWindow {
    fn paint(&self, shared: &Shared, code: &str, stride: usize, extent: [u32; 2]) -> Result<wgpu::Texture, String> {
        // Held until the device has read it: its maker writes nothing else into it before.
        self.contained(|gpu| picture(gpu, &Held::opened(gpu, shared)?, code, stride, extent))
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
/// many bytes, four a texel.
const ROW: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT / 4;

/// One element's colour is `shown`, given with the pass; `grid`: width, height, the texels of a row
/// of `codes`, the words of an element.
const PASS: &str = "
@group(0) @binding(0) var<storage, read> words: array<u32>;
@group(0) @binding(1) var<storage, read_write> codes: array<u32>;
@group(0) @binding(2) var<storage, read> grid: array<u32>;
fn code(c: f32) -> u32 {
    if (bitcast<u32>(c) & 0x7fffffffu) > 0x7f800000u { return 0u; }
    return u32(encode(clamp(c, 0.0, $top) / $top) * $full + 0.5);
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x >= grid[0] || g.y >= grid[1] { return; }
    let c = shown((g.y * grid[0] + g.x) * grid[3]);
    codes[g.y * grid[2] + g.x] = code(c.x) | (code(c.y) << 8u) | (code(c.z) << 16u) | 0xff000000u;
}
";

/// The pass showing elements coloured by `code` on `display`, whose codes fit a byte: its mapping
/// ([`Display::code`]) in this API's language.
fn pass(code: &str, display: Display) -> String {
    let encode = match display.curve {
        Curve::Srgb => "fn encode(light: f32) -> f32 {\n    if light <= 0.0031308 { return 12.92 * light; }\n    return 1.055 * pow(light, 1.0 / 2.4) - 0.055;\n}\n",
    };
    let top = format!("{:?}", (1u32 << display.headroom) as f32);
    let full = format!("{:?}", ((1u32 << display.bits) - 1) as f32);
    format!("{code}{encode}{}", PASS.replace("$top", &top).replace("$full", &full))
}

/// The picture of `value`, elements of `stride` words over a grid of `extent`, each coloured by
/// `code`, there when this returns; or why there is none.
fn picture(gpu: &Arc<Gpu>, value: &Held, code: &str, stride: usize, [w, h]: [u32; 2]) -> Result<wgpu::Texture, String> {
    let (limits, row) = (gpu.device.limits(), w.next_multiple_of(ROW));
    let most = limits.max_texture_dimension_2d;
    if w.max(h) > most {
        return Err(format!("a picture of {w} x {h} is larger than {} takes, {most}", gpu.name));
    }
    let bytes = value.buf.size().max(4 * u64::from(row) * u64::from(h));
    if bytes > limits.max_storage_buffer_binding_size {
        return Err(format!("{bytes} bytes are more than {} binds", gpu.name));
    }
    let made = gpu.pipeline(&pass(code, Display::SDR), &[Binding::Read, Binding::Write, Binding::Read])?;
    let codes = gpu.output(row as usize * h as usize);
    let grid = gpu.upload(&[w, h, row, stride as u32]);
    gpu.dispatch(&made, &[&value.buf, &codes, &grid], &[], Groups::Fixed([w.div_ceil(8), h.div_ceil(8)]));
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * row), rows_per_image: None };
    let mut copy = gpu.device.create_command_encoder(&Default::default());
    copy.copy_buffer_to_texture(wgpu::TexelCopyBufferInfo { buffer: &codes, layout }, texture.as_image_copy(), size);
    gpu.wait(gpu.submitted([copy.finish()]));
    Ok(texture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::shared;

    /// The texels of `texture`, read back.
    fn texels(gpu: &Arc<Gpu>, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
        let (w, h) = (texture.width(), texture.height());
        let row = w.next_multiple_of(ROW);
        let into = gpu.output(row as usize * h as usize);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * row), rows_per_image: None };
        let mut copy = gpu.device.create_command_encoder(&Default::default());
        copy.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &into, layout }, texture.size());
        gpu.queue.submit([copy.finish()]);
        let (n, mut words) = ((row * h) as usize, [vec![]]);
        gpu.read(&[(&Held::new(gpu, into, n), n)], &mut words);
        words[0].chunks_exact(row as usize).flat_map(|r| &r[..w as usize]).map(|t| t.to_le_bytes()).collect()
    }

    /// Of colours shared by the device programs run on, opened by a window's opened as a window
    /// opens it, the picture made there is the one made of the words, within a code: over every
    /// step of the curve, past both its ends, of no number, and over a grid whose rows are no
    /// multiple of what a copy asks. Skipped where no memory is shared, saying why.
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
        assert!(on(&device, &queue, &adapter.get_info()).is_some());
        let window = Arc::new(Gpu::over(&device, &queue, &adapter.get_info()));
        let opened = Held::new(&window, shared::open(&window, &text, count).unwrap(), count);

        let mut shown = 0;
        for observer in crate::observers() {
            let Some(code) = observer.code_for(super::super::NAME) else { continue };
            let expected = (observer.image)(&words, extent).expect("an element of three words");
            let texels = texels(&window, &picture(&window, &opened, code, 3, extent).unwrap());
            assert_eq!(texels.len(), expected.rgb.len());
            for (k, (t, e)) in texels.iter().zip(&expected.rgb).enumerate() {
                let near = t.iter().zip(e).all(|(t, e)| t.abs_diff(*e) <= 1);
                assert!(near && t[3] == 255, "element {k}: {t:?} on the device, {e:?} of the words");
            }
            // The ends of the curve are met, not neared.
            assert_eq!(texels[..3], [[0, 0, 255, 255], [0, 0, 0, 255], [0, 255, 255, 255]]);
            shown += 1;
        }
        assert!(shown > 0, "an observer has code of this API");
        let large = picture(&window, &opened, "", 1, [1, u32::MAX]).unwrap_err();
        assert!(large.contains("larger than"), "{large}");
    }
}
