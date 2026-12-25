//! The node fed its own hits of the frame before over a late edge, in a shipped structure whose
//! world and view stand still: the first frame, its hint all misses, is the structure's without a
//! hint bit for bit; each frame after meets the same but for the rounding of its distances,
//! some of which it moves (the hint is read).
use mr_core::{BuiltStructure, Options, structure::EdgeSpec};
use mr_testing::{compiled, fed, frame_stored, structure, link, shown};

const SCREEN: [u32; 2] = [64, 40];

/// Per frame of `g`, the words of the hits its image is shaded from, and how many each hit has.
fn hits(mut g: BuiltStructure, fuse: bool) -> Vec<(Vec<u32>, usize)> {
    let shade = shown(&g).id.clone();
    let edge = g.edges.iter_mut().find(|e| e.to.node == shade && e.to.port == "hits").expect("shaded hits");
    edge.observe = Some("met".into());
    let p = compiled(&g, &mr_parts::library(), Options { fuse, builds: mr_core::Builds::Wait, ..Options::default() });
    let mut p = fed(p.expect("on the CPU").unwrap_or_else(|e| panic!("{e:?}")));
    let frame = |_| {
        let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
        let (_, words, _) = out.into_iter().find(|o| o.0 == "met").expect("observed");
        let each = words.len() / (SCREEN[0] * SCREEN[1]) as usize;
        (words.to_vec(), each)
    };
    (0..3).map(frame).collect()
}

#[test]
fn its_own_hits_of_the_frame_before_are_its_hint() {
    for fuse in [false, true] {
        let mut g = structure("spine prim=last_distance_rays");
        let whole = hits(g.clone(), fuse);
        g.edges.push(EdgeSpec { late: true, ..link("prim.hits", "prim.hint") });
        let hinted = hits(g, fuse);
        assert!(hinted[0] == whole[0], "the first frame has no hint");
        for (frame, ((got, each), (want, _))) in hinted.iter().zip(&whole).enumerate().skip(1) {
            let (mut met, mut moved, mut other) = (0, 0, 0);
            for (a, b) in got.chunks(*each).zip(want.chunks(*each)) {
                met += usize::from(b[each - 1] != 0);
                // The distance first, the cell after it.
                moved += usize::from(a[0] != b[0]);
                let apart = (f32::from_bits(a[0]) - f32::from_bits(b[0])).abs();
                other += usize::from(a[1..4] != b[1..4] || apart > 1e-4 * f32::from_bits(b[0]));
            }
            assert!(met > 500 && moved > 0 && other == 0, "frame {frame}: of {met} hits {moved} moved, {other} others");
        }
    }
}
