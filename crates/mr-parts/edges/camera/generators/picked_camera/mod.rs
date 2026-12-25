//! A generator of cameras for the checks of components: each frame the pinhole camera of one of
//! the views picked by hand (`camera_data::poses`). `seed` chooses where in their list it
//! starts. With `level` 1 it gives those alone that are level within `in_plane`
//! (`camera::level`), with `between` 1 those in a plane between two layers of cells along x
//! (`camera::BETWEEN`).
use crate::edges::camera::{self, Pinhole, moving};
use crate::edges::camera_data::{View, poses};
use crate::picked::{self, which};
use mr_core::{Component, KnobDecl, Knobs, Mode, Region};

fn pinhole(v: &View) -> Pinhole {
    Pinhole::looking(v.eye, v.target, v.fov, v.shift)
}

/// The views whose cameras lie in each of `regions`.
fn views(regions: &[Region]) -> picked::Cases<View> {
    // The size of the output is no part of a pinhole camera.
    let mut views = poses::picked(1, 1);
    views.retain(|(_, v)| {
        let camera: camera::Value = std::sync::Arc::new(pinhole(v));
        let value: mr_core::Value = Box::new(camera);
        regions.iter().all(|r| r.contains(&value))
    });
    views
}

/// The regions the knobs keep it in.
fn regions(k: &Knobs) -> Vec<Region> {
    let level = (k.get("level") >= 0.5).then(|| camera::level("in_plane").at(|n| k.get(n)));
    level.into_iter().chain((k.get("between") >= 0.5).then_some(camera::BETWEEN)).collect()
}

pub type Is<'s> = crate::nodes::camera_source::CameraSource<'s>;

pub fn component() -> Component {
    let either = |name, doc, modes| KnobDecl { name, default: Some(0.0), doc, modes, ..Default::default() };
    moving::component(
        "Pinhole cameras of poses and lenses picked by hand, one a frame.",
        camera::port("camera").within(camera::level("in_plane"), &[("level", 1.0)]).within(camera::BETWEEN, &[("between", 1.0)]),
        vec![
            picked::seed(),
            either("level", "1: level cameras only", &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "level" }]),
            KnobDecl { name: "in_plane", default: Some(camera::IN_PLANE as f64), doc: "with level 1: how far a ray may stray from the vertical plane of its screen column (camera::level)", ..Default::default() },
            either("between", "1: cameras in a plane between two layers of cells along x only", &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "between" }]),
        ],
        |k| {
            let (views, seed) = (views(&regions(k)), k.get("seed") as u32);
            Box::new(move |frame| pinhole(&views[which(seed, frame, views.len())].1))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check meets every camera, and within a region, of each number a knob gives it, every one
    /// that lies there: those level but for a slope where that much is allowed.
    #[test]
    fn a_check_meets_every_camera_and_every_one_of_each_region() {
        let level = |in_plane: f32| camera::level("in_plane").at(|_| in_plane.into());
        picked::holds(&views(&[]));
        picked::holds(&views(&[level(camera::IN_PLANE)]));
        picked::holds(&views(&[level(1e-3)]));
        picked::holds(&views(&[camera::BETWEEN]));
        assert!(views(&[level(1e-3)]).len() > views(&[level(camera::IN_PLANE)]).len());
    }
}
