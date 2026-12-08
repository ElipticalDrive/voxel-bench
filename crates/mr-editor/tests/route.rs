//! The wires' router on made-up boxes and wires: through no box, wherever the boxes are;
//! sections level or upright, diagonal only where shorter and free; corners rounded by one
//! radius; parallel wires apart and ordered to cross least; ways near the shortest; fast.
use std::time::Instant;

use mr_editor::layout::{self, MARGIN, RADIUS, Rect, SPACING, arcs, crossings, length, route, through};
use mr_seeded as seeded;

/// A wire from a box's right edge to a box's left edge, `a` and `b` of the way down.
fn wire(boxes: &[Rect], from: usize, a: f32, to: usize, b: f32) -> [[f32; 2]; 2] {
    let (f, t) = (boxes[from], boxes[to]);
    [[f[1][0], f[0][1] + (f[1][1] - f[0][1]) * a], [t[0][0], t[0][1] + (t[1][1] - t[0][1]) * b]]
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    [[x, y], [x + w, y + h]]
}

/// Boxes strewn anywhere, apart by at least two margins, and wires between them any way round.
fn strewn(seed: u64, count: usize, wires: usize) -> (Vec<Rect>, Vec<[[f32; 2]; 2]>) {
    scattered(seed, count, wires, true)
}

/// The same, the boxes apart or anywhere (over each other too).
fn scattered(seed: u64, count: usize, wires: usize, keep_apart: bool) -> (Vec<Rect>, Vec<[[f32; 2]; 2]>) {
    let mut s = seed;
    seeded::next(&mut s);
    let mut next = |n: f32| seeded::next(&mut s) as f32 / (1u64 << 31) as f32 * n;
    let mut boxes: Vec<Rect> = vec![];
    while boxes.len() < count {
        // More than 40 take more room, as much per box.
        let room = (count as f32 / 40.0).max(1.0).sqrt();
        let r = rect(next(900.0 * room), next(700.0 * room), 60.0 + next(140.0), 30.0 + next(120.0));
        let apart = |o: &Rect| (0..2).any(|i| r[1][i] + 2.0 * MARGIN + 1.0 < o[0][i] || o[1][i] + 2.0 * MARGIN + 1.0 < r[0][i]);
        if !keep_apart || boxes.iter().all(apart) {
            boxes.push(r);
        }
    }
    let ends = (0..wires).map(|_| {
        let (f, t) = (next(count as f32) as usize, next(count as f32) as usize);
        wire(&boxes, f, 0.1 + next(0.8), t, 0.1 + next(0.8))
    });
    (boxes.clone(), ends.collect())
}

fn manhattan(w: &[[f32; 2]; 2]) -> f32 {
    (w[1][0] - w[0][0]).abs() + (w[1][1] - w[0][1]).abs()
}

#[test]
fn no_way_passes_through_a_box() {
    for seed in 0..60 {
        let (boxes, wires) = strewn(seed, 4 + seed as usize % 12, 3 + seed as usize % 20);
        let ways = route(&boxes, &wires);
        for (way, w) in ways.iter().zip(&wires) {
            assert_eq!((way[0], way[way.len() - 1]), (w[0], w[1]), "{seed}");
            for (b, r) in boxes.iter().enumerate() {
                // Its own ends' boxes too: it leaves rightwards and enters from the left.
                let hit = way.windows(2).position(|s| through(r, s[0], s[1]));
                assert!(hit.is_none(), "seed {seed}: through box {b}: {way:?}");
            }
        }
    }
}

#[test]
fn sections_are_level_or_upright_or_short_diagonals() {
    let mut diagonal = 0;
    for seed in 0..60 {
        let (boxes, wires) = strewn(seed, 4 + seed as usize % 12, 3 + seed as usize % 20);
        for way in route(&boxes, &wires) {
            for (k, s) in way.windows(2).enumerate() {
                let (dx, dy) = ((s[1][0] - s[0][0]).abs(), (s[1][1] - s[0][1]).abs());
                if dx > 1e-3 && dy > 1e-3 {
                    // A diagonal: at 45°, between two level sections going the same way.
                    assert!((dx - dy).abs() < 1e-2, "{seed}: {way:?}");
                    let (a, b) = (way[k], way[k + 1]);
                    assert!(k > 0 && k + 2 < way.len() && way[k - 1][1] == a[1] && way[k + 2][1] == b[1], "{seed}: {way:?}");
                    assert!((way[k - 1][0] < a[0]) == (b[0] < way[k + 2][0]), "{seed}: {way:?}");
                    diagonal += 1;
                }
            }
        }
    }
    assert!(diagonal > 0);
    // A step across the open: diagonal, shorter. A step steeper than the room across allows
    // at 45°: upright.
    let boxes = [rect(0.0, 0.0, 80.0, 40.0), rect(400.0, 100.0, 80.0, 40.0)];
    let w = wire(&boxes, 0, 0.5, 1, 0.5);
    let open = route(&boxes, &[w]);
    assert_eq!(open[0].len(), 4, "{:?}", open[0]);
    assert!(length(&open[0]) < manhattan(&w) - 1.0, "{:?}", open[0]);
    let steep = [boxes[0], rect(200.0, 300.0, 80.0, 40.0)];
    let way = &route(&steep, &[wire(&steep, 0, 0.5, 1, 0.5)])[0];
    assert!(way.windows(2).all(|s| s[0][0] == s[1][0] || s[0][1] == s[1][1]), "{way:?}");
}

#[test]
fn corners_are_arcs_of_one_radius() {
    let way = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [200.0, 100.0], [200.0, 106.0], [300.0, 106.0], [350.0, 156.0], [400.0, 156.0]];
    let all = arcs(&way, RADIUS);
    for (k, arc) in all.iter().enumerate() {
        let arc = arc.expect("each inner point turns");
        let (a, p, b) = (way[k], way[k + 1], way[k + 2]);
        let dist = |u: [f32; 2], v: [f32; 2]| ((u[0] - v[0]).powi(2) + (u[1] - v[1]).powi(2)).sqrt();
        // Tangent to both sections: on them, as far from the corner, a radius from the centre.
        assert!((dist(a, arc.from) + dist(arc.from, p) - dist(a, p)).abs() < 1e-3, "{k}");
        assert!((dist(p, arc.to) + dist(arc.to, b) - dist(p, b)).abs() < 1e-3, "{k}");
        assert!((dist(arc.from, p) - dist(p, arc.to)).abs() < 1e-3, "{k}");
        assert!((dist(arc.centre, arc.from) - arc.radius).abs() < 1e-3 && (dist(arc.centre, arc.to) - arc.radius).abs() < 1e-3, "{k}");
    }
    // One radius, smaller only at the short section between 100 and 106.
    let radii: Vec<f32> = all.iter().map(|a| a.unwrap().radius).collect();
    assert!(radii.iter().enumerate().all(|(k, r)| if k == 2 || k == 3 { *r < RADIUS } else { *r == RADIUS }), "{radii:?}");
    let drawn = layout::rounded(&way, RADIUS);
    assert!(drawn.len() > way.len() && drawn[0] == way[0] && drawn[drawn.len() - 1] == way[way.len() - 1]);
}

#[test]
fn parallel_wires_keep_apart_and_cross_least() {
    // Four boxes stacked on the left wired to four on the right in turned order, past a wall
    // that leaves them one channel below: in the channel they run apart, crossing only as
    // often as the ends make them (each pair once, both orders being turned: six).
    let mut boxes: Vec<Rect> = (0..4).map(|i| rect(0.0, i as f32 * 60.0, 80.0, 40.0)).collect();
    boxes.extend((0..4).map(|i| rect(600.0, i as f32 * 60.0, 80.0, 40.0)));
    boxes.push(rect(250.0, -200.0, 100.0, 600.0));
    let turned: Vec<[[f32; 2]; 2]> = (0..4).map(|i| wire(&boxes, i, 0.5, 7 - i, 0.5)).collect();
    let ways = route(&boxes, &turned);
    assert!(crossings(&ways) <= 6, "{}: {ways:?}", crossings(&ways));
    // Kept order: none cross.
    let kept: Vec<[[f32; 2]; 2]> = (0..4).map(|i| wire(&boxes, i, 0.5, 4 + i, 0.5)).collect();
    let ways = route(&boxes, &kept);
    assert_eq!(crossings(&ways), 0, "{ways:?}");
    // No two inner sections of different wires on one line along one stretch; those side by
    // side are `SPACING` apart.
    for (i, a) in ways.iter().enumerate() {
        for b in &ways[i + 1..] {
            for s in a[1..a.len() - 1].windows(2) {
                for t in b[1..b.len() - 1].windows(2) {
                    let level = |s: &[[f32; 2]]| s[0][1] == s[1][1];
                    if level(s) && level(t) {
                        let over = s[0][0].max(s[1][0]).min(t[0][0].max(t[1][0])) - s[0][0].min(s[1][0]).max(t[0][0].min(t[1][0]));
                        let apart = (s[0][1] - t[0][1]).abs();
                        assert!(over <= 0.0 || apart >= SPACING - 1e-3, "{a:?} {b:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn ways_are_near_the_shortest() {
    // In the open, no longer than level and upright straight to the end.
    let boxes = [rect(0.0, 0.0, 80.0, 40.0), rect(300.0, 230.0, 80.0, 40.0)];
    let w = wire(&boxes, 0, 0.3, 1, 0.6);
    assert!(length(&route(&boxes, &[w])[0]) <= manhattan(&w) + 1e-3);
    // Past boxes: no longer than that plus going around each box (its height and margins
    // twice, and its width and margins twice for a wire that goes back) and the four margins
    // about the ends.
    let mut worst = 0.0f32;
    for seed in 0..60 {
        let (boxes, wires) = strewn(seed, 4 + seed as usize % 12, 3 + seed as usize % 20);
        let around: f32 = boxes.iter().map(|r| 2.0 * (r[1][1] - r[0][1] + r[1][0] - r[0][0]) + 8.0 * MARGIN).sum();
        for (way, w) in route(&boxes, &wires).iter().zip(&wires) {
            let free = manhattan(w) + 4.0 * MARGIN;
            assert!(length(way) <= free + around, "{seed}: {} > {} + {around}", length(way), free);
            worst = worst.max((length(way) - free) / around);
        }
    }
    println!("worst detour: {worst:.2} of the bound");
}

#[test]
fn two_tracks_crossing_twice_are_exchanged_past_a_third() {
    // From a shipped graph: three wires up through one gap between two columns of boxes (b to
    // e, c to g, d to g), one down (a to h). The wires from c and d crossed twice there: d's
    // track left of c's, b's between them, whose exchange with either changes nothing.
    let boxes = [
        rect(0.0, 63.0, 241.0, 62.0),
        rect(316.0, 116.0, 148.0, 163.0),
        rect(100.0, 237.0, 141.0, 62.0),
        rect(103.0, 321.0, 138.0, 62.0),
        rect(539.0, 8.0, 117.0, 97.0),
        rect(731.0, 73.0, 125.0, 114.0),
        rect(931.0, 59.0, 182.0, 177.0),
    ];
    let wires = [
        [[464.0, 163.75], [539.0, 73.0]],
        [[241.0, 256.5], [731.0, 155.5]],
        [[241.0, 340.5], [731.0, 173.0]],
        [[241.0, 82.5], [931.0, 142.0]],
    ];
    let ways = route(&boxes, &wires);
    assert_eq!(layout::crossings_of(&ways[1], &ways[2]), 0, "{ways:?}");
    assert!(crossings(&ways) <= 3, "{ways:?}");
}

#[test]
fn routing_is_fast() {
    let (boxes, wires) = strewn(7, 40, 60);
    // The quickest of several runs: a machine busy with other work slows any one run many
    // times over (a single run of 80 ms alone took over 500 ms beside four full checks), and
    // the quickest is the one least disturbed.
    let mut took = std::time::Duration::MAX;
    for _ in 0..8 {
        let at = Instant::now();
        let ways = route(&boxes, &wires);
        took = took.min(at.elapsed());
        assert_eq!(ways.len(), 60);
        if took.as_millis() < 500 {
            break;
        }
    }
    println!("40 boxes, 60 wires: {took:?}");
    assert!(took.as_millis() < 500, "the quickest of 8 runs: {took:?}");
}

#[test]
fn a_wire_going_back_crosses_no_wire_it_need_not() {
    // a -> c, c's upper port back to a, c's lower port on to e. Led back around below
    // everything, as before routing, the way back went down right of c across the wire to e
    // (once); routed, it goes over the top and crosses nothing.
    use layout::{Boxed, Side, Wire, lay};
    let boxed = |side| Boxed { side, size: [100.0, 60.0] };
    let boxes = [boxed(Side::Left), boxed(Side::Middle), boxed(Side::Right)];
    let wires = [
        Wire { from: (0, 30.0), to: (1, 30.0), ahead: true },
        Wire { from: (1, 15.0), to: (0, 30.0), ahead: false },
        Wire { from: (1, 45.0), to: (2, 30.0), ahead: true },
    ];
    let at = lay(&boxes, &wires).at;
    let rects: Vec<Rect> = at.iter().zip(&boxes).map(|(a, b)| [*a, [a[0] + b.size[0], a[1] + b.size[1]]]).collect();
    let ends: Vec<[[f32; 2]; 2]> = wires.iter().map(|w| [[rects[w.from.0][1][0], rects[w.from.0][0][1] + w.from.1], [rects[w.to.0][0][0], rects[w.to.0][0][1] + w.to.1]]).collect();
    let below = rects.iter().map(|r| r[1][1]).fold(0.0, f32::max) + 15.0;
    let (back, right, left) = (ends[1], rects[1][1][0] + 15.0, rects[0][0][0] - 15.0);
    let around = vec![back[0], [right, back[0][1]], [right, below], [left, below], [left, back[1][1]], back[1]];
    let before = vec![ends[0].to_vec(), around, ends[2].to_vec()];
    assert_eq!(crossings(&before), 1);
    let ways = route(&rects, &ends);
    assert_eq!(crossings(&ways), 0, "{ways:?}");
}

/// Box `k` moved by `d`, the ends of the wires at its edges with it.
fn moved(boxes: &mut [Rect], wires: &mut [[[f32; 2]; 2]], k: usize, d: [f32; 2]) {
    let r = boxes[k];
    let on = |p: [f32; 2], x: f32| p[0] == x && r[0][1] <= p[1] && p[1] <= r[1][1];
    for w in wires.iter_mut() {
        for (e, x) in [(0, r[1][0]), (1, r[0][0])] {
            if on(w[e], x) {
                w[e] = [w[e][0] + d[0], w[e][1] + d[1]];
            }
        }
    }
    boxes[k] = [[r[0][0] + d[0], r[0][1] + d[1]], [r[1][0] + d[0], r[1][1] + d[1]]];
}

#[test]
fn routed_again_only_on_a_change_and_never_long_in_a_frame() {
    use mr_editor::routing::Router;
    // Boxes dragged: no frame routes, whatever the size; what it does is copying and comparing
    // what the routing read and the ways it gives (counted by the router), and waiting
    // `routing::WAIT` at most. Once the routing has answered, the ways are the whole graph's
    // routed anew.
    for (count, wires, moves) in [(40, 60, 10), (200, 300, 1)] {
        let (mut boxes, mut ends) = strewn(11, count, wires);
        let mut router = Router::default();
        let mut s = 5u64;
        let points = |ways: &[Vec<[f32; 2]>]| ways.iter().map(Vec::len).sum::<usize>();
        let frame = |router: &mut Router, boxes: &[Rect], ends: &[[[f32; 2]; 2]]| {
            let ways = router.ways(boxes, ends);
            assert_eq!(router.routed_here, 0);
            assert!(router.work <= 6 * (count + wires) + 2 * points(&ways), "{count}: {}", router.work);
            ways
        };
        for m in 0..moves {
            for _ in 0..4 {
                seeded::next(&mut s);
                let k = (s >> 33) as usize % count;
                let d = [((s >> 20) % 41) as f32 - 20.0, ((s >> 40) % 41) as f32 - 20.0];
                moved(&mut boxes, &mut ends, k, d);
                let ways = frame(&mut router, &boxes, &ends);
                assert_eq!(ways.len(), wires);
                for (way, w) in ways.iter().zip(&ends) {
                    assert_eq!((way[0], way[way.len() - 1]), (w[0], w[1]), "{count}: move {m}");
                }
            }
            let at = Instant::now();
            while router.pending() {
                router.ways(&boxes, &ends);
                assert!(at.elapsed().as_secs() < 120, "{count}: no answer");
            }
            let full = route(&boxes, &ends);
            assert_eq!(router.ways(&boxes, &ends), full, "{count}: move {m}");
            // Nothing changed: no routing asked, the same ways at once.
            assert_eq!(frame(&mut router, &boxes, &ends), full);
            assert!(!router.pending());
        }
    }
}

/// How much of `way` lies inside `r`.
fn inside_of(r: &Rect, way: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0;
    for s in way.windows(2) {
        let l = length(s);
        let steps = (l / 0.25).ceil().max(1.0) as usize;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let p = [s[0][0] + (s[1][0] - s[0][0]) * t, s[0][1] + (s[1][1] - s[0][1]) * t];
            if r[0][0] < p[0] && p[0] < r[1][0] && r[0][1] < p[1] && p[1] < r[1][1] {
                sum += l / steps as f32;
            }
        }
    }
    sum
}

#[test]
fn a_box_over_a_port_is_left_by_the_shortest_way_out() {
    // b dragged over a's output port and over c's input port: the wire leaves b where it is
    // nearest (straight out of the port by a margin, then up: b's top is nearest) and enters
    // it again only to reach c's port, the same way.
    let a = rect(0.0, 0.0, 100.0, 60.0);
    let c = rect(400.0, 0.0, 100.0, 60.0);
    for b in [rect(80.0, 10.0, 80.0, 60.0), rect(370.0, 15.0, 60.0, 80.0)] {
        let boxes = [a, b, c];
        let w = wire(&boxes, 0, 0.5, 2, 0.5);
        let way = &route(&boxes, &[w])[0];
        assert_eq!((way[0], way[way.len() - 1]), (w[0], w[1]));
        // The nearest edge of b from the point a margin off the port inside it.
        let port = if b[0][0] < w[0][0] { [w[0][0] + MARGIN, w[0][1]] } else { [w[1][0] - MARGIN, w[1][1]] };
        let out = [port[0] - b[0][0], b[1][0] - port[0], port[1] - b[0][1], b[1][1] - port[1]];
        let nearest = out.iter().copied().fold(f32::INFINITY, f32::min);
        let inside = inside_of(&b, way);
        assert!(inside <= MARGIN + nearest + 1.0, "{inside} > {} + {nearest}: {way:?}", MARGIN);
    }
    // Boxes anywhere, over each other and over ports: no panic, every way from its start to
    // its end.
    for seed in 0..40 {
        let (boxes, wires) = scattered(seed, 4 + seed as usize % 20, 3 + seed as usize % 30, false);
        for (way, w) in route(&boxes, &wires).iter().zip(&wires) {
            assert_eq!((way[0], way[way.len() - 1]), (w[0], w[1]), "{seed}");
        }
    }
}


#[test]
fn a_routing_is_given_up_when_told() {
    use std::cell::Cell;
    let (boxes, wires) = strewn(3, 40, 60);
    let asked = Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    assert!(layout::route_unless(&boxes, &wires, &stop).is_none());
    assert_eq!(asked.get(), 4);
    assert_eq!(layout::route_unless(&boxes, &wires, &|| false), Some(route(&boxes, &wires)));
}

#[test]
fn a_large_graph_is_routed_with_bounded_work_and_ways_as_good() {
    // 200 boxes, 300 wires. Bounds measured on 2026-12-04: the router of e0e86426 did
    // 333_643_644 work (28_518_196 search states, 304_725_448 section pairs compared, the rest
    // grid points) for 11334 crossings and a length of 402326; with only the sections near
    // the other way compared, 116_209_876 work for the same ways; with spreading apart
    // comparing only the sections near what a run moves, 63_662_589; with those sections
    // indexed by position and an exchange comparing only the two tracks' wires with the rest,
    // 42_119_057 for the same ways; with a diagonal tried comparing only the three sections it
    // changes, 38_823_653; with the sections near what a run moves cut once per run, not at
    // every exchange, 35_129_548; with each state at most once among those still to take (one
    // reached cheaper moved up, not entered again), 33_112_060 for the same ways. Ways no
    // worse than those.
    let (boxes, wires) = strewn(11, 200, 300);
    let at = Instant::now();
    let (ways, work) = layout::route_counted(&boxes, &wires);
    let (crossed, long) = (crossings(&ways), ways.iter().map(|w| length(w)).sum::<f32>());
    println!("200 boxes, 300 wires: work {work}, crossings {crossed}, length {long}, {:?}", at.elapsed());
    // With a track carried past neighbours whose exchange changes nothing, to where it takes
    // crossings away (two tracks crossing twice had a third between them), 59_769_684 work for
    // 10169 crossings (a tenth fewer) and a length of 402588 (0.07 % more: tracks moved). With
    // a last pass searching again each way that passes straight through another's corner, those
    // corners counted, 133_432_094 work (measured 2026-12-07) for 7427 crossings (27 % fewer)
    // and a length of 415435.25 (3.2 % more).
    assert!(work <= 133_500_000, "{work}");
    assert!(crossed <= 7427, "{crossed}");
    assert!(long <= 415435.3, "{long}");
}

