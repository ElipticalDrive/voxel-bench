//! Views picked by hand: where an eye stands to the grid of cells and how it looks, for the
//! generators of camera data and of cameras alike, so that a pose added is met by the readers
//! of both. None looks straight up or down (a view has no right there).
use super::View;

/// The views, of an output of `w` by `h`, each with why it is there.
pub(crate) fn picked(w: u32, h: u32) -> Vec<(&'static str, View)> {
    let view = |eye, target, fov, shift, frame| View { eye, target, w, h, fov, shift, frame, ..View::EMPTY };
    vec![
        ("the eye on a corner of cells", view([2.0, 3.0, -4.0], [0.3, 0.7, 0.2], 60.0, 0.0, 1)),
        ("the eye on a face, looking level but for a slope of a thousandth", view([-6.0, 2.37, 3.61], [1.2, 2.3784, -0.7], 50.0, 0.0, 2)),
        ("the eye inside a cell near the origin, a wide lens", view([0.41, 0.53, 0.37], [5.3, 1.9, -2.6], 90.0, 0.0, 3)),
        ("level along z, from the middle of a cell", view([0.5, 1.5, -12.25], [0.5, 1.5, 3.0], 60.0, 0.0, 4)),
        ("level, in the plane between two layers of cells along x", view([1.0, 2.5, -9.7], [1.0, 2.5, 4.3], 70.0, 0.0, 0)),
        ("in the plane between two layers along x, looking down", view([-2.0, 8.0, 7.0], [-2.0, 0.5, -1.0], 55.0, 0.0, 7)),
        ("level along an edge of cells", view([0.0, 3.0, 11.0], [0.0, 3.0, 0.0], 60.0, 0.0, 8)),
        ("level along x, from the middle of a cell", view([-14.25, 0.5, 0.5], [4.0, 0.5, 0.5], 45.0, 0.0, 63)),
        ("far off, a narrow lens", view([160.3, 90.7, -210.9], [0.2, 1.1, -0.4], 30.0, 0.0, 64)),
        ("level, the largest lens shift up, a wide lens", view([4.3, 1.7, 6.2], [-1.6, 1.7, -2.4], 90.0, 1.0, 1000)),
        ("from below, the largest lens shift down, a narrow lens", view([7.9, -3.4, -5.1], [0.6, 1.2, 0.9], 30.0, -1.0, (1 << 24) + 1)),
        ("along the diagonal of cells, corner to corner", view([8.0, 8.0, 8.0], [0.0, 0.0, 0.0], 60.0, 0.0, u32::MAX)),
    ]
}
