//! Checkerboard filling: of a view's hits, the pixels of odd x + y (one colour of a
//! checkerboard) are taken as not cast, whatever they hold (a hit has no value meaning "not
//! cast": the marker is the place), and each is filled from its cast neighbours, the ones left,
//! above, right and below inside the frame: the hit nearest the eye (a hit before a miss, the
//! first in that order among equally near ones). The cast pixels are kept. Lossy by design
//! against hits cast at every pixel, the reference of its type: half of the pixels hold a
//! neighbour's hit (another t, another cell at edges), as `half_rays` gives a quarter of them its
//! block's. Its output's type equals its input's, a filter: wired between a writer and a reader,
//! never fed back to itself. Scalar only.
mod known;

use crate::edges::ray_query::{Hit, laid};
use crate::nodes::hits_filled::{cast, filler, nearest};
use mr_core::{Access, Component};

/// The value of pixel `px` of a `screen` whose hits are `hits` (an index outside them a miss).
pub fn filled<S: Copy, H: laid::Indexed<S> + ?Sized>(hits: &H, px: [u32; 2], screen: [u32; 2]) -> Hit<S> {
    if cast(px) {
        return hits.hit((px[1] * screen[0] + px[0]) as usize);
    }
    nearest(hits, px, screen)
}

pub type Is<'s> = crate::nodes::hits_filled::HitsFilled<'s>;

pub fn component() -> Component {
    Component {
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        known: mr_core::known_maker(known::answers),
        ..filler(
            "The hits with the pixels of odd x + y filled from their neighbours: the nearest of those left, above, right and below.",
            Access::AtAny,
            vec!["scalar"],
            filled,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::Plain;

    fn hit(t: f32) -> Hit<Plain> {
        Hit::new(t, [t as i32, 0, 0], 1)
    }

    #[test]
    fn the_cast_pixels_are_kept_and_the_others_take_their_nearest_neighbour() {
        // 3 x 2:  1  -  3
        //         -  5  -     (- not cast: what they hold is ignored)
        let junk = hit(0.5);
        let hits = [hit(1.0), junk, hit(3.0), junk, hit(5.0), junk];
        let got: Vec<_> = (0..6).map(|i| filled(&hits[..], [i % 3, i / 3], [3, 2])).collect();
        assert_eq!(got, [hit(1.0), hit(1.0), hit(3.0), hit(1.0), hit(5.0), hit(3.0)]);
        // A miss loses to a hit; equally near ones: the first of left, above, right, below.
        let hits = [Hit::MISS, junk, hit(2.0)];
        assert_eq!(filled(&hits[..], [1, 0], [3, 1]), hit(2.0));
        let (a, b) = (Hit::new(2.0, [1, 0, 0], 1), Hit::new(2.0, [2, 0, 0], 1));
        assert_eq!(filled(&[a, junk, b][..], [1, 0], [3, 1]), a);
        // No neighbour inside the frame never happens for a pixel not cast; one alone is cast.
        assert_eq!(filled(&[junk][..], [0, 0], [1, 1]), junk);
    }
}
