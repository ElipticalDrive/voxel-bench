//! A generator of cameras for the checks of components: each frame a pinhole camera at a random
//! place within `distance` cells of the origin (now and then inside the world), looking at a
//! random point within 4 cells of it, with a field of view of 30 to 90 degrees and, one frame in
//! four, a lens shift. `seed` chooses all of it. With `level` 1 the target is at the eye's height:
//! level cameras only (`camera::level`), tilted as far as `in_plane` allows beyond its default (the
//! room rounding needs). With `between` 1 the eye is on a plane between two layers of cells along x
//! and the target in it (`camera::BETWEEN`).
use crate::edges::camera::{self, Pinhole, moving};
use crate::random::{self, hash};
use mr_core::{Component, KnobDecl, Mode};

struct Drawn {
    seed: u32,
    distance: f32,
    level: bool,
    in_plane: f32,
    between: bool,
}

impl Drawn {
    fn pose(&self, frame: u32) -> Pinhole {
        let s = random::of_frame(self.seed, frame);
        let r = |i: u32| random::unit(hash(s ^ i));
        let [mut eye, mut target] = random::eye_and_target(s, self.distance);
        if self.level {
            target[1] = eye[1];
        }
        if self.between {
            eye[0] = eye[0].round();
            target[0] = eye[0];
            // Never straight up or down.
            if (target[2] - eye[2]).abs() < 1.0 {
                target[2] = eye[2] + 1.0;
            }
        }
        let shift = if r(6) < 0.25 { 2.0 * r(7) - 1.0 } else { 0.0 };
        let fov = 30.0 + 60.0 * r(8);
        if self.level {
            // A column's rays stray from its plane by less than the sine of the tilt times the
            // height of the view at distance 1, whatever the frame's shape.
            let tilt = (self.in_plane - camera::IN_PLANE).max(0.0) / (2.0 * (fov.to_radians() / 2.0).tan());
            target[1] += (2.0 * r(9) - 1.0) * tilt * (target[0] - eye[0]).hypot(target[2] - eye[2]);
        }
        Pinhole::looking(eye, target, fov, shift)
    }
}

pub type Is<'s> = crate::nodes::camera_source::CameraSource<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    moving::component(
        "Random pinhole cameras around the origin, a new one each frame.",
        camera::port("camera").within(camera::level("in_plane"), &[("level", 1.0)]).within(camera::BETWEEN, &[("between", 1.0)]),
        vec![whole("seed", 1.0, "which cameras"), knob("distance", 30.0, "eyes within this many cells of the origin"),
            KnobDecl { name: "level", default: Some(0.0), doc: "1: level cameras only (target at the eye's height)", modes: &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "level" }], ..Default::default() },
            knob("in_plane", camera::IN_PLANE as f64, "with level 1: how far a ray may stray from the vertical plane of its screen column (camera::level); what it has beyond its default is tilt"),
            KnobDecl { name: "between", default: Some(0.0), doc: "1: eye and target in a plane between two layers of cells along x", modes: &[Mode { value: 0.0, name: "any" }, Mode { value: 1.0, name: "between" }], ..Default::default() },
        ],
        |k| {
            let drawn = Drawn { seed: k.get("seed") as u32, distance: k.get("distance") as f32, level: k.get("level") >= 0.5, in_plane: k.get("in_plane") as f32, between: k.get("between") >= 0.5 };
            Box::new(move |frame| drawn.pose(frame))
        },
    )
}
