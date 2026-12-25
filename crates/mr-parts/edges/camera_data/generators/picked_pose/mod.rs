//! A generator of camera data for the checks of components: each frame one of the views picked
//! by hand ([`camera_data::poses`]), of an output of `w` by `h`, with its frame's number (given
//! where a reader reads it). `seed` chooses where in their list it starts.
use crate::edges::camera_data::{self, poses};
use crate::picked;
use mr_core::{Component, FnDecl, KnobDecl, Out};

pub type Is<'s> = crate::nodes::view_source::ViewSource<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    picked::component(
        "Camera data of poses and lenses picked by hand, one a frame.",
        camera_data::port("view").gives(camera_data::FRAME).within(camera_data::ODD, &[("w", 33.0), ("h", 33.0)]),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::One) },
        vec![whole("w", 33.0, "the output's width"), whole("h", 31.0, "the output's height")],
        |k| poses::picked(k.get("w") as u32, k.get("h") as u32),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check meets every view, none looking straight up or down; an output of odd sides gives
    /// them all in their region.
    #[test]
    fn a_check_meets_every_view() {
        let views = poses::picked(33, 33);
        picked::holds(&views);
        for (why, v) in &views {
            assert!(camera_data::ODD.contains(&(Box::new(*v) as mr_core::Value)), "{why}: not of an odd size");
            assert!((v.target[0] - v.eye[0]).hypot(v.target[2] - v.eye[2]) >= 1.0, "{why}: straight up or down");
        }
    }
}
