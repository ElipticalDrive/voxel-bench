//! The axes a camera finds on the device from the camera data (`camera::aim_wgsl`), seen through
//! the orthographic camera, whose rays hold them as they are: every ray's direction is the forward
//! axis, and it starts across the view along the other two. Looking along an axis of the cells
//! they are unit vectors exactly, on the CPU and on the GPU.
use mr_core::{BuiltStructure, Options};
use mr_testing::{built, made, placed, stored_words};

/// Pixels across and down.
const SIDE: u32 = 5;

/// The rays of an orthographic camera at `eye` looking at `target`, the camera aimed and asked on
/// the GPU when `gpu`.
fn rays(eye: [f32; 3], target: [f32; 3], gpu: bool) -> BuiltStructure {
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let pose = ["x", "y", "z", "tx", "ty", "tz"].into_iter().zip(eye.into_iter().chain(target));
        let view = s.input("camera data").named("view");
        let view = view.field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = pose.fold(view, |view, (name, v)| view.field(name, f64::from(v)));
        let cam = placed(s.node("orthographic_camera").named("cam"), unit);
        let probe = placed(s.node("ray_probe").named("probe"), unit);
        cam.read("view", view);
        probe.read("camera", cam.out("camera"));
        probe.read("view", view);
        s.output(probe.out("rays")).named("rays");
    })
}

/// The numbers of those rays; `None` where the device does not open here.
fn given(eye: [f32; 3], target: [f32; 3], gpu: bool) -> Option<Vec<f32>> {
    let mut p = made(&rays(eye, target, gpu), &mr_parts::library(), Options::default())?;
    Some(stored_words(&mut p)["rays"].iter().map(|&w| f32::from_bits(w)).collect())
}

/// Of a frame's diagonals, whose pixels are as far across as up: seen from the origin, every ray
/// there starts as far along right as along up, as it does only with both of one length.
#[test]
fn looking_along_an_axis_the_axes_are_unit_vectors_exactly() {
    let _keep = mr_core::Keep::new();
    for gpu in [false, true] {
        for far in [0.37, 5.3, 15.25, 49.0, 1234.567] {
            for (a, sign) in [(0, 1.0), (0, -1.0), (2, 1.0), (2, -1.0)] {
                let mut forward = [0.0; 3];
                forward[a] = sign;
                let Some(rays) = given([0.0; 3], forward.map(|c| c * far), gpu) else {
                    eprintln!("gpu {gpu}: no device, skipped");
                    return;
                };
                let side = SIDE as usize;
                assert_eq!(rays.len(), side * side * 6);
                for (k, ray) in rays.chunks(6).enumerate() {
                    let [x, y] = [k % side, k / side];
                    let at = format!("gpu {gpu}, {far} along {forward:?}, ray {k}: {ray:?}");
                    assert_eq!(ray[3..], forward, "{at}");
                    assert_eq!(ray[a], 0.0, "{at}");
                    if x == y || x + y == side - 1 {
                        assert_eq!(ray[2 - a].abs(), ray[1].abs(), "{at}");
                    }
                }
            }
        }
    }
}
