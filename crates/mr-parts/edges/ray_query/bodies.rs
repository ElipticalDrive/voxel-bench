//! The stretches a ray crosses, from the hits met along it in turn: the space before the first
//! cell, a body of touching cells of one material as one stretch, the space behind it. What fills a
//! stretch the cells say: 0 the space, m the inside of cells of material m. A cell of no thickness (a triangle, a cell only touched) gives a stretch of no
//! length, and so none. Stated once for whoever walks a ray, step by step ([`Walk`]), and as plainly
//! for the references ([`stretches`]).
//!
//! A hit at t 0 is a cell the ray was cast from within: the eye's, or one touching the cell just
//! left (a gap below the offset a ray goes on by, 1/1024, is taken as none). So its stretch begins
//! where the last cell was left.
use super::{Exit, Full, Hit, panes::leaving};

/// How far along a ray the media are gathered, in units of its direction: the view's knob
/// `media_reach` reaching a node made with `k` (WGSL: `$knob.media_reach`). A stretch ends there,
/// whether the ray meets something beyond it or nothing.
pub(crate) fn far(k: &mr_core::Knobs) -> f32 {
    k.recompiled("media_reach").expect("a view reaches every node following a ray through media") as f32
}

/// A ray's way through bodies and the space between them, in t from its origin.
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// Where the body it is in began, and its material.
    open: f32,
    within: usize,
    /// Where it left the last cell met.
    left: f32,
    /// How far it is followed ([`far`]).
    far: f32,
}

impl Walk {
    /// At the ray's origin, followed as `far` as media are gathered.
    #[inline]
    pub fn start(far: f32) -> Walk {
        Walk { open: 0.0, within: 0, left: 0.0, far }
    }

    /// Inside the cell of `h`, the first hit of the ray, what lies before it being another's; followed as
    /// `far` as media are gathered.
    #[inline]
    pub fn behind(h: &Hit<Full>, far: f32) -> Walk {
        Walk { open: h.t, within: h.material as usize, left: h.part::<Exit>(), far }
    }

    /// The ray, cast again from `gone` on, meets `h` (a miss: nothing as far as it is followed): each stretch
    /// that ends there, from the nearest on, is given to `stretch` (from, length, which).
    #[inline]
    pub fn meets(&mut self, gone: f32, h: &Hit<Full>, mut stretch: impl FnMut(f32, f32, usize)) {
        let within = h.material as usize;
        let start = if h.material == 0 {
            self.far.max(self.left)
        } else if h.t > 0.0 {
            gone + h.t
        } else {
            self.left
        };
        if h.material == 0 || h.t > 0.0 || within != self.within {
            let mut on = |from: f32, to: f32, which| {
                let to = to.min(self.far);
                if to > from {
                    stretch(from, to - from, which);
                }
            };
            on(self.open, self.left, self.within);
            on(self.left, start, 0);
            (self.open, self.within) = (start, within);
        }
        self.left = if h.material == 0 { start } else { gone + h.part::<Exit>() };
    }

    /// The ray is followed no further: the body it is in, up to where it left the last cell met.
    #[inline]
    pub fn ends(self, mut stretch: impl FnMut(f32, f32, usize)) {
        let to = self.left.min(self.far);
        if to > self.open {
            stretch(self.open, to - self.open, self.within);
        }
    }
}

/// A stretch from `from` to `to`, inside a body of material `which` (0: the space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub which: usize,
}

/// Where the ray meeting `hits` in turn, each cast from where it left the one before
/// ([`leaving`]), is in each: the whole cell, from where it comes in to where it leaves it, in f64, none of
/// it past `far` ([`far()`]); a miss as the end of the space there.
pub fn cells<'a>(hits: impl IntoIterator<Item = &'a Hit<Full>>, far: f32) -> Vec<Stretch> {
    let far = f64::from(far);
    let (mut gone, mut out) = (0.0f64, Vec::<Stretch>::new());
    for h in hits {
        let left = out.last().map_or(0.0, |c| c.to);
        let to = gone + f64::from(h.part::<Exit>());
        let (from, to, which) = match (h.material, h.t > 0.0) {
            (0, _) => (far, far, 0),
            (m, true) => (gone + f64::from(h.t), to, m.into()),
            (m, false) => (left, to, m.into()),
        };
        out.push(Stretch { from: from.min(far), to: to.min(far), which });
        gone += f64::from(leaving(h));
    }
    out
}

/// The stretches from the start of the first of `cells` to `end`, the nearest first: touching
/// cells of one material joined, the space between bodies 0, none of no length.
pub fn stretches(cells: &[Stretch], end: f64) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = vec![];
    for &c in cells {
        match out.last_mut() {
            Some(last) if last.which == c.which && last.to == c.from => last.to = c.to,
            last => {
                let from = last.map_or(c.from, |l| l.to);
                out.push(Stretch { from, to: c.from, which: 0 });
                out.push(c);
            }
        }
    }
    let from = out.last().map_or(end, |l| l.to);
    out.push(Stretch { from, to: end, which: 0 });
    out.retain(|s| s.to > s.from);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::axis_hit;

    /// How far media are gathered here.
    const FAR: f32 = 128.0;

    /// The hits of a ray from x `from` along +x of the cells `row` (x, material), nearest first, each
    /// cast from where the one before was left, a miss last; and where each was cast from.
    fn met(row: &[(i32, u16)], from: f32) -> Vec<(f32, Hit<Full>)> {
        let (mut gone, mut out) = (0.0, vec![]);
        loop {
            let x = from + gone;
            let Some(&(c, m)) = row.iter().find(|(c, _)| (c + 1) as f32 > x) else {
                out.push((gone, Hit::MISS));
                return out;
            };
            let h = axis_hit((c as f32 - x).max(0.0), [c, 0, 0], [-1, 0, 0], m).with::<Exit>(|| (c + 1) as f32 - x);
            out.push((gone, h));
            gone += leaving(&h);
        }
    }

    /// Both forms' stretches of that ray, [`Walk`]'s first.
    fn both(row: &[(i32, u16)], from: f32) -> [Vec<(f32, f32, usize)>; 2] {
        let met = met(row, from);
        let (mut walk, mut steps) = (Walk::start(FAR), vec![]);
        met.iter().for_each(|(gone, h)| walk.meets(*gone, h, |from, length, which| steps.push((from, length, which))));
        let cells = cells(met.iter().map(|(_, h)| h), FAR);
        let eye = Stretch { from: 0.0, to: 0.0, which: 0 };
        let all: Vec<Stretch> = [eye].into_iter().chain(cells).collect();
        let end = all.last().expect("a miss").from;
        let plain = stretches(&all, end).iter().map(|s| (s.from as f32, (s.to - s.from) as f32, s.which)).collect();
        [steps, plain]
    }

    /// Derived by hand, rays along +x from x = -2 unless said: a body of nine cells of one material
    /// is one stretch; two materials side by side are two with nothing between; one with a gap
    /// two bodies; the eye inside one starts in it; a body across the distance media are gathered
    /// to ends there, one beyond it is none; a wall's own inside is a stretch too, where
    /// anyone goes on through it.
    #[test]
    fn a_body_is_one_stretch_and_a_border_ends_it() {
        let nine: Vec<(i32, u16)> = (0..9).map(|x| (x, 2)).collect();
        type Case<'a> = (&'a [(i32, u16)], f32, &'a [(f32, f32, usize)]);
        let cases: [Case; 8] = [
            (&[], -2.0, &[(0.0, 128.0, 0)]),
            (&nine, -2.0, &[(0.0, 2.0, 0), (2.0, 9.0, 2), (11.0, 117.0, 0)]),
            (&[(0, 2), (1, 3)], -2.0, &[(0.0, 2.0, 0), (2.0, 1.0, 2), (3.0, 1.0, 3), (4.0, 124.0, 0)]),
            (&[(0, 2), (2, 2)], -2.0, &[(0.0, 2.0, 0), (2.0, 1.0, 2), (3.0, 1.0, 0), (4.0, 1.0, 2), (5.0, 123.0, 0)]),
            (&[(0, 2), (1, 2)], 0.5, &[(0.0, 1.5, 2), (1.5, 126.5, 0)]),
            (&[(126, 2), (127, 2)], -2.0, &[(0.0, 128.0, 0)]),
            (&[(125, 2), (126, 2), (127, 3)], -2.0, &[(0.0, 127.0, 0), (127.0, 1.0, 2)]),
            (&[(300, 2)], -2.0, &[(0.0, 128.0, 0)]),
        ];
        for (row, from, want) in cases {
            let [steps, plain] = both(row, from);
            assert_eq!(steps, want, "step by step: {row:?} from {from}");
            assert_eq!(plain, want, "plainly: {row:?} from {from}");
        }
    }
}
