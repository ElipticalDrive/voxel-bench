//! Boxes and the wires between them laid out: columns by the longest path, rows with few
//! crossings, room held for the wires crossing a column; and the wires routed past the boxes
//! wherever they are (`route`), their corners rounded (`arcs`). The same for the same input.

/// Where a box belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The left margin.
    Left,
    Middle,
    /// The right margin.
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Boxed {
    pub side: Side,
    pub size: [f32; 2],
}

/// A wire from a box's right edge to a box's left edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// The box and how far below its top.
    pub from: (usize, f32),
    pub to: (usize, f32),
    /// Whether its end is to be right of its start.
    pub ahead: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    /// Each box's top left corner.
    pub at: Vec<[f32; 2]>,
    /// Each box's column.
    pub column: Vec<usize>,
    /// How often the wires going ahead cross between columns, as ordered.
    pub crossings: usize,
}

/// Between columns, between the boxes of one, around a wire crossing one.
const COLUMN_GAP: f32 = 75.0;
const ROW_GAP: f32 = 22.0;
const WIRE_GAP: f32 = 9.0;
const WIRE: f32 = 6.0;
/// The room under a box for a wire from it to itself.
const LANE: f32 = 13.0;

/// A box, or a wire where it crosses a column.
struct Vertex {
    column: usize,
    height: f32,
    boxed: bool,
}

/// A piece of a wire between two columns next to each other: vertices, how far below their
/// tops.
struct Piece {
    from: (usize, f32),
    to: (usize, f32),
}

/// The wires that close a cycle of those ahead: the rest order the boxes.
fn closing(boxes: usize, wires: &[Wire]) -> Vec<bool> {
    fn visit(b: usize, wires: &[Wire], seen: &mut [u8], closing: &mut [bool]) {
        seen[b] = 1;
        for (w, wire) in wires.iter().enumerate().filter(|(_, w)| w.ahead && w.from.0 == b) {
            match seen[wire.to.0] {
                0 => visit(wire.to.0, wires, seen, closing),
                1 => closing[w] = true,
                _ => {}
            }
        }
        seen[b] = 2;
    }
    let (mut seen, mut closing) = (vec![0; boxes], vec![false; wires.len()]);
    for b in 0..boxes {
        if seen[b] == 0 {
            visit(b, wires, &mut seen, &mut closing);
        }
    }
    closing
}

/// Each box's column.
fn columns(boxes: &[Boxed], wires: &[Wire]) -> Vec<usize> {
    let closing = closing(boxes.len(), wires);
    let mut column: Vec<usize> = boxes.iter().map(|b| (b.side != Side::Left) as usize).collect();
    let middle = |b: usize| boxes[b].side == Side::Middle;
    for _ in 0..boxes.len() {
        for (w, _) in wires.iter().zip(&closing).filter(|(w, c)| w.ahead && !**c && middle(w.to.0) && boxes[w.from.0].side != Side::Right) {
            column[w.to.0] = column[w.to.0].max(column[w.from.0] + 1);
        }
    }
    let last = (0..boxes.len()).filter(|b| middle(*b)).map(|b| column[b]).max().unwrap_or(0);
    for b in (0..boxes.len()).filter(|b| boxes[*b].side == Side::Right) {
        column[b] = last + 1;
    }
    column
}

/// The places of the vertices within their columns.
fn index(rows: &[Vec<usize>], vertices: usize) -> Vec<f32> {
    let mut at = vec![0.0; vertices];
    for row in rows {
        for (i, v) in row.iter().enumerate() {
            at[*v] = i as f32;
        }
    }
    at
}

/// Where in the order of its column an end of a piece is.
fn order((v, below): (usize, f32), at: &[f32], vertices: &[Vertex]) -> f32 {
    at[v] + (below / vertices[v].height.max(1.0)).clamp(0.0, 0.999)
}

fn crossings_in(rows: &[Vec<usize>], pieces: &[Vec<Piece>], vertices: &[Vertex]) -> usize {
    let at = index(rows, vertices.len());
    let of = |pieces: &Vec<Piece>| {
        let ends: Vec<(f32, f32)> = pieces.iter().map(|p| (order(p.from, &at, vertices), order(p.to, &at, vertices))).collect();
        let pairs = ends.iter().enumerate().flat_map(|(i, a)| ends[i + 1..].iter().map(move |b| (a, b)));
        pairs.filter(|(a, b)| (a.0 - b.0) * (a.1 - b.1) < 0.0).count()
    };
    pieces.iter().map(of).sum()
}

/// Orders each column's vertices so that few pieces cross.
fn ordered(mut rows: Vec<Vec<usize>>, pieces: &[Vec<Piece>], vertices: &[Vertex]) -> Vec<Vec<usize>> {
    let mut best = (crossings_in(&rows, pieces, vertices), rows.clone());
    for sweep in 0..24 {
        let forth = sweep % 2 == 0;
        let columns: Vec<usize> = if forth { (1..rows.len()).collect() } else { (0..rows.len().saturating_sub(1)).rev().collect() };
        for c in columns {
            let at = index(&rows, vertices.len());
            let key = |v: usize| {
                let near = if forth { &pieces[c - 1] } else { &pieces[c] };
                let ends: Vec<f32> = near
                    .iter()
                    .filter_map(|p| match forth {
                        true => (p.to.0 == v).then(|| order(p.from, &at, vertices) - 0.01 * p.to.1 / vertices[v].height.max(1.0)),
                        false => (p.from.0 == v).then(|| order(p.to, &at, vertices)),
                    })
                    .collect();
                if ends.is_empty() { at[v] } else { ends.iter().sum::<f32>() / ends.len() as f32 }
            };
            let mut keyed: Vec<(f32, usize)> = rows[c].iter().map(|v| (key(*v), *v)).collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[c] = keyed.into_iter().map(|k| k.1).collect();
        }
        let n = crossings_in(&rows, pieces, vertices);
        if n < best.0 {
            best = (n, rows.clone());
        }
    }
    // Neighbours exchanged while that takes crossings away.
    let (mut least, mut rows) = best;
    loop {
        let before = least;
        for c in 0..rows.len() {
            for i in 1..rows[c].len() {
                rows[c].swap(i - 1, i);
                let n = crossings_in(&rows, pieces, vertices);
                if n < least {
                    least = n;
                } else {
                    rows[c].swap(i - 1, i);
                }
            }
        }
        if least == before {
            return rows;
        }
    }
}

fn gap(a: &Vertex, b: &Vertex) -> f32 {
    if a.boxed && b.boxed { ROW_GAP } else { WIRE_GAP }
}

/// The tops nearest to `wanted` (each with its weight) that keep the order and the gaps of a
/// column: neighbours wanting to pass each other are put together, at their mean.
fn spread(row: &[usize], wanted: &[(f32, f32)], vertices: &[Vertex]) -> Vec<f32> {
    let mut offset = vec![0.0f32];
    for pair in row.windows(2) {
        let (a, b) = (&vertices[pair[0]], &vertices[pair[1]]);
        offset.push(offset[offset.len() - 1] + a.height + gap(a, b));
    }
    // Blocks: their place, weight and count.
    let mut blocks: Vec<(f32, f32, usize)> = vec![];
    for (w, o) in wanted.iter().zip(&offset) {
        blocks.push((w.0 - o, w.1, 1));
        while let [.., a, b] = blocks[..]
            && a.0 > b.0
        {
            blocks.truncate(blocks.len() - 2);
            blocks.push(((a.0 * a.1 + b.0 * b.1) / (a.1 + b.1), a.1 + b.1, a.2 + b.2));
        }
    }
    let places = blocks.iter().flat_map(|b| std::iter::repeat_n(b.0, b.2));
    places.zip(&offset).map(|(p, o)| p + o).collect()
}

/// Every vertex's top.
fn tops(rows: &[Vec<usize>], pieces: &[Vec<Piece>], vertices: &[Vertex]) -> Vec<f32> {
    let mut y = vec![0.0f32; vertices.len()];
    for row in rows {
        let mut at = 0.0;
        for (i, v) in row.iter().enumerate() {
            y[*v] = at;
            at += vertices[*v].height + row.get(i + 1).map_or(0.0, |n| gap(&vertices[*v], &vertices[*n]));
        }
        row.iter().for_each(|v| y[*v] -= at / 2.0);
    }
    for pass in 0..40 {
        let forth = pass % 2 == 0;
        for k in 0..rows.len() {
            let c = if forth { k } else { rows.len() - 1 - k };
            let wanted: Vec<(f32, f32)> = rows[c]
                .iter()
                .map(|&v| {
                    let (mut sum, mut weight) = (0.0, 0.0);
                    let near = pieces.iter().skip(c.saturating_sub(1)).take(if c == 0 { 1 } else { 2 }).flatten();
                    for p in near {
                        let (own, other) = match v {
                            _ if p.from.0 == v => (p.from, p.to),
                            _ if p.to.0 == v => (p.to, p.from),
                            _ => continue,
                        };
                        // A wire across several columns is kept straight before others.
                        let w = match (vertices[own.0].boxed, vertices[other.0].boxed) {
                            (false, false) => 6.0,
                            (true, true) => 1.0,
                            _ => 2.0,
                        };
                        sum += w * (y[other.0] + other.1 - own.1);
                        weight += w;
                    }
                    if weight == 0.0 { (y[v], 0.1) } else { (sum / weight, weight) }
                })
                .collect();
            for (v, top) in rows[c].iter().zip(spread(&rows[c], &wanted, vertices)) {
                y[*v] = top;
            }
        }
    }
    y
}

/// The most crossings the routed wires may have, from the layout alone: those of the wires going
/// ahead as ordered (`Laid::crossings`; the router crosses a wire only where it must, so no
/// more than that between them), and for each wire going back (its end in a column no further
/// right than its start) one crossing with each other wire that shares a column and a stretch of
/// height with it: it goes around them once. A wire's height is that between its two ports.
pub fn crossings_allowed(laid: &Laid, wires: &[Wire]) -> usize {
    let span = |w: &Wire| {
        let (a, b) = (laid.column[w.from.0], laid.column[w.to.0]);
        (a.min(b), a.max(b))
    };
    let height = |w: &Wire| {
        let (a, b) = (laid.at[w.from.0][1] + w.from.1, laid.at[w.to.0][1] + w.to.1);
        (a.min(b), a.max(b))
    };
    let back = wires.iter().enumerate().filter(|(_, w)| laid.column[w.to.0] <= laid.column[w.from.0]);
    let around: usize = back
        .map(|(i, w)| {
            let ((a, b), (t, u)) = (span(w), height(w));
            let meets = |m: &Wire| {
                let ((c, d), (v, x)) = (span(m), height(m));
                c <= b && d >= a && v < u && x > t
            };
            wires.iter().enumerate().filter(|(j, m)| *j != i && meets(m)).count()
        })
        .sum();
    laid.crossings + around
}

/// Lays `boxes` and `wires` out.
pub fn lay(boxes: &[Boxed], wires: &[Wire]) -> Laid {
    let column = columns(boxes, wires);
    let count = column.iter().max().map_or(0, |c| c + 1);
    let mut vertices: Vec<Vertex> = boxes.iter().zip(&column).map(|(b, c)| Vertex { column: *c, height: b.size[1], boxed: true }).collect();
    let mut pieces: Vec<Vec<Piece>> = (1..count).map(|_| vec![]).collect();
    // A wire from a box to itself goes around under it: there is room for it.
    let own = |w: &Wire| w.from.0 == w.to.0;
    for w in wires.iter().filter(|w| own(w)) {
        vertices[w.from.0].height += LANE;
    }
    // A wire going across holds room for itself in the columns between its ends.
    for w in wires {
        let (a, b) = (column[w.from.0], column[w.to.0]);
        if a < b {
            let mut last = w.from;
            for c in a + 1..b {
                vertices.push(Vertex { column: c, height: WIRE, boxed: false });
                let v = vertices.len() - 1;
                pieces[c - 1].push(Piece { from: last, to: (v, WIRE / 2.0) });
                last = (v, WIRE / 2.0);
            }
            pieces[b - 1].push(Piece { from: last, to: w.to });
        }
    }
    let mut rows: Vec<Vec<usize>> = vec![vec![]; count];
    for (v, vertex) in vertices.iter().enumerate() {
        rows[vertex.column].push(v);
    }
    let rows = ordered(rows, &pieces, &vertices);
    let crossings = crossings_in(&rows, &pieces, &vertices);
    let y = tops(&rows, &pieces, &vertices);
    let top = y.iter().copied().fold(f32::INFINITY, f32::min);
    let y: Vec<f32> = y.iter().map(|y| y - top).collect();
    // The columns' left and right edges.
    let mut edges = vec![];
    let mut x = 0.0;
    for c in 0..count {
        let width = (0..boxes.len()).filter(|b| column[*b] == c).map(|b| boxes[b].size[0]).fold(0.0, f32::max);
        edges.push([x, x + width]);
        x += if width > 0.0 { width + COLUMN_GAP } else { 0.0 };
    }
    let at: Vec<[f32; 2]> = (0..boxes.len())
        .map(|b| {
            let [left, right] = edges[column[b]];
            // Against the columns they feed.
            let x = if boxes[b].side == Side::Left { right - boxes[b].size[0] } else { left };
            [x, y[b]]
        })
        .collect();
    Laid { at, column, crossings }
}

/// How far wires keep from the boxes they pass, how far apart parallel wires run, how round
/// their corners are.
pub const MARGIN: f32 = 12.0;
pub const SPACING: f32 = 6.0;
pub const RADIUS: f32 = 8.0;
/// What a corner and a crossing cost, as lengths; a length inside a box's margin, inside a box,
/// costs this many times its own (taken only where nothing else is free).
const BEND: f32 = 30.0;
const CROSS: f32 = 60.0;
const IN_MARGIN: f32 = 50.0;
const IN_BOX: f32 = 50000.0;

/// A box's corners: top left, bottom right.
pub type Rect = [[f32; 2]; 2];

fn inflated(r: &Rect, by: f32) -> Rect {
    [[r[0][0] - by, r[0][1] - by], [r[1][0] + by, r[1][1] + by]]
}

fn inside(r: &Rect, p: [f32; 2]) -> bool {
    r[0][0] < p[0] && p[0] < r[1][0] && r[0][1] < p[1] && p[1] < r[1][1]
}

/// Whether the section from `a` to `b` passes through the inside of `r` (its edge is not
/// inside).
pub fn through(r: &Rect, a: [f32; 2], b: [f32; 2]) -> bool {
    // Clipped to the slabs of the rectangle, open at their edges.
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for i in 0..2 {
        let d = b[i] - a[i];
        if d.abs() < 1e-6 {
            if a[i] <= r[0][i] || a[i] >= r[1][i] {
                return false;
            }
            continue;
        }
        let (u, v) = ((r[0][i] - a[i]) / d, (r[1][i] - a[i]) / d);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    t1 - t0 > 1e-4 && inside(r, lerp(a, b, (t0 + t1) / 2.0))
}

fn lerp(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn crosses(a: [[f32; 2]; 2], b: [[f32; 2]; 2]) -> bool {
    let o = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let (d1, d2) = (o(a[0], a[1], b[0]), o(a[0], a[1], b[1]));
    let (d3, d4) = (o(b[0], b[1], a[0]), o(b[0], b[1], a[1]));
    d1 * d2 < -1e-3 && d3 * d4 < -1e-3
}

/// The corners about a way.
fn bounds(w: &[[f32; 2]]) -> Rect {
    w.iter().fold([[f32::INFINITY; 2], [f32::NEG_INFINITY; 2]], |r, p| [[r[0][0].min(p[0]), r[0][1].min(p[1])], [r[1][0].max(p[0]), r[1][1].max(p[1])]])
}

/// Whether two rectangles have no point in common.
fn apart(p: &Rect, q: &Rect) -> bool {
    p[1][0] < q[0][0] || q[1][0] < p[0][0] || p[1][1] < q[0][1] || q[1][1] < p[0][1]
}

/// How often two ways cross; none for ways from one port or to one port.
pub fn crossings_of(a: &[[f32; 2]], b: &[[f32; 2]]) -> usize {
    if !can_cross(a, b) {
        return 0;
    }
    sections_crossing(a, b)
}

/// Whether two ways can cross: not from one port, not to one port.
fn can_cross(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    a.first() != b.first() && a.last() != b.last()
}

/// How often sections of `a` cross sections of `b`, ports or not.
fn sections_crossing(a: &[[f32; 2]], b: &[[f32; 2]]) -> usize {
    if apart(&bounds(a), &bounds(b)) {
        return 0;
    }
    // Only sections each near the other way can cross.
    let (pa, pb) = (bounds(a), bounds(b));
    let near = |w: &[[f32; 2]], about: &Rect| -> Vec<[[f32; 2]; 2]> {
        w.windows(2).map(|s| [s[0], s[1]]).filter(|s| !apart(&bounds(s), about)).collect()
    };
    let (sa, sb) = (near(a, &pb), near(b, &pa));
    count(a.len() + b.len() + sa.len() * sb.len());
    sa.iter().map(|s| sb.iter().filter(|t| crosses(*s, **t)).count()).sum()
}

/// How often the ways cross each other.
pub fn crossings(ways: &[Vec<[f32; 2]>]) -> usize {
    (0..ways.len()).map(|i| ways[i + 1..].iter().map(|b| crossings_of(&ways[i], b)).sum::<usize>()).sum()
}

pub fn length(way: &[[f32; 2]]) -> f32 {
    way.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt()).sum()
}

thread_local! {
    static WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Work counted: grid points made, search states taken, sections compared.
fn count(n: usize) {
    WORK.with(|w| w.set(w.get() + n as u64));
}

/// `route`, and the work it did on this thread, counted: grid points made, search states
/// taken, pairs of sections compared for crossings. Steady where wall time is not.
pub fn route_counted(boxes: &[Rect], wires: &[[[f32; 2]; 2]]) -> (Vec<Vec<[f32; 2]>>, u64) {
    let was = WORK.with(|w| w.replace(0));
    let ways = route(boxes, wires);
    (ways, WORK.with(|w| w.replace(was)))
}

/// The grid the ways run on: lines along the boxes' margins and through the wires' ends.
struct Grid {
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// Per point, what the step to the next point right, down, costs per length.
    right: Vec<f32>,
    down: Vec<f32>,
}

fn lines(mut all: Vec<f32>) -> Vec<f32> {
    all.retain(|v| v.is_finite());
    all.sort_by(f32::total_cmp);
    all.dedup();
    all
}

impl Grid {
    fn new(boxes: &[Rect], around: &[Rect], wires: &[[[f32; 2]; 2]], leads: &[[f32; 2]]) -> Grid {
        let edges = |i: usize| around.iter().flat_map(move |r| [r[0][i], r[1][i]]);
        let xs = lines(edges(0).chain(wires.iter().zip(leads).flat_map(|(w, l)| [w[0][0] + l[0], w[1][0] - l[1]])).collect());
        let ys = lines(edges(1).chain(wires.iter().flat_map(|w| [w[0][1], w[1][1]])).collect());
        let (nx, ny) = (xs.len(), ys.len());
        count(nx * ny);
        // A step lies wholly inside a margin or outside: the margins' edges are lines. Along a
        // line only the margins it crosses are looked at.
        let blocked = |near: &[usize], a: [f32; 2], b: [f32; 2]| match () {
            _ if !near.iter().any(|r| inside(&around[*r], lerp(a, b, 0.5))) => 1.0,
            _ if near.iter().any(|r| through(&boxes[*r], a, b)) => IN_BOX,
            _ => IN_MARGIN,
        };
        let crossing = |i: usize, v: f32| -> Vec<usize> { (0..around.len()).filter(|r| around[*r][0][i] <= v && v <= around[*r][1][i]).collect() };
        let mut right = vec![IN_BOX; nx * ny];
        let mut down = vec![IN_BOX; nx * ny];
        for iy in 0..ny {
            let near = crossing(1, ys[iy]);
            for ix in 0..nx.saturating_sub(1) {
                right[iy * nx + ix] = blocked(&near, [xs[ix], ys[iy]], [xs[ix + 1], ys[iy]]);
            }
        }
        for ix in 0..nx {
            let near = crossing(0, xs[ix]);
            for iy in 0..ny.saturating_sub(1) {
                down[iy * nx + ix] = blocked(&near, [xs[ix], ys[iy]], [xs[ix], ys[iy + 1]]);
            }
        }
        Grid { xs, ys, right, down }
    }

    fn at(&self, p: [f32; 2]) -> usize {
        let find = |all: &[f32], v: f32| all.iter().position(|a| *a == v).unwrap_or(0);
        find(&self.ys, p[1]) * self.xs.len() + find(&self.xs, p[0])
    }

    fn point(&self, n: usize) -> [f32; 2] {
        [self.xs[n % self.xs.len()], self.ys[n / self.xs.len()]]
    }

    /// The point a step in direction `d` (right, left, down, up) away, the step's cost per
    /// length.
    fn step(&self, n: usize, d: usize) -> Option<(usize, f32)> {
        let nx = self.xs.len();
        let (ix, iy) = (n % nx, n / nx);
        Some(match d {
            0 if ix + 1 < nx => (n + 1, self.right[n]),
            1 if ix > 0 => (n - 1, self.right[n - 1]),
            2 if iy + 1 < self.ys.len() => (n + nx, self.down[n]),
            3 if iy > 0 => (n - nx, self.down[n - nx]),
            _ => return None,
        })
    }
}

/// The cheapest way on the grid from `from` (left going right) to `to` (entered going right):
/// length, corners, crossings of the ways of other wires (`through[n]`: the wires passing
/// straight through point n across, along).
/// A search's costs and steps per state (point and direction), kept between searches: only
/// those it touched are put back.
struct Search {
    best: Vec<f32>,
    came: Vec<usize>,
    touched: Vec<usize>,
    open: Open,
}

/// The states still to take, cheapest first, each at most once: one reached cheaper moves up
/// where it stands (no second entry is left behind to be taken and dropped).
struct Open {
    /// (estimate, cost reversed, state), a heap with the least on top.
    heap: Vec<(u64, std::cmp::Reverse<u64>, usize)>,
    /// Per state, where it stands in `heap` (`u32::MAX`: not there).
    at: Vec<u32>,
}

impl Open {
    fn set(&mut self, i: usize) {
        self.at[self.heap[i].2] = i as u32;
    }

    fn up(&mut self, mut i: usize) {
        while i > 0 && self.heap[i] < self.heap[(i - 1) / 2] {
            self.heap.swap(i, (i - 1) / 2);
            self.set(i);
            i = (i - 1) / 2;
        }
        self.set(i);
    }

    /// Puts `e` in, or moves its state's entry to it (never dearer than before).
    fn put(&mut self, e: (u64, std::cmp::Reverse<u64>, usize)) {
        let i = match self.at[e.2] {
            u32::MAX => {
                self.heap.push(e);
                self.heap.len() - 1
            }
            i => {
                self.heap[i as usize] = e;
                i as usize
            }
        };
        self.up(i);
    }

    fn take(&mut self) -> Option<(u64, std::cmp::Reverse<u64>, usize)> {
        let last = self.heap.pop()?;
        let top = if self.heap.is_empty() { last } else { std::mem::replace(&mut self.heap[0], last) };
        self.at[top.2] = u32::MAX;
        let (mut i, n) = (0, self.heap.len());
        while 2 * i + 1 < n {
            let c = if 2 * i + 2 < n && self.heap[2 * i + 2] < self.heap[2 * i + 1] { 2 * i + 2 } else { 2 * i + 1 };
            if self.heap[i] <= self.heap[c] {
                break;
            }
            self.heap.swap(i, c);
            self.set(i);
            i = c;
        }
        if n > 0 {
            self.set(i);
        }
        Some(top)
    }
}

impl Search {
    fn new(grid: &Grid) -> Search {
        let states = grid.xs.len() * grid.ys.len() * 4;
        let open = Open { heap: vec![], at: vec![u32::MAX; states] };
        Search { best: vec![f32::INFINITY; states], came: vec![usize::MAX; states], touched: vec![], open }
    }

    fn clear(&mut self) {
        for s in self.touched.drain(..) {
            (self.best[s], self.came[s], self.open.at[s]) = (f32::INFINITY, usize::MAX, u32::MAX);
        }
        self.open.heap.clear();
    }
}

/// `corners[n]`, where given (none: empty), the wires turning at point n: one passed straight
/// through there is counted as crossed too.
fn cheapest(grid: &Grid, search: &mut Search, (from, to): (usize, usize), net: usize, through: &[[Vec<usize>; 2]], corners: &[Vec<usize>], stop: Stop) -> Option<Vec<usize>> {
    use std::cmp::Reverse;
    search.clear();
    let Search { best, came, touched, open } = search;
    let goal = grid.point(to);
    // What is left at least: the length level and upright, and the corners still to turn to
    // enter going right (a way entering otherwise counts two more, as two corners).
    let guess = |n: usize, d: usize| {
        let p = grid.point(n);
        let (dx, dy) = (goal[0] - p[0], goal[1] - p[1]);
        let corners = match d {
            0 if dy == 0.0 && dx >= 0.0 => 0.0,
            0 | 1 => 2.0,
            _ => 1.0,
        };
        dx.abs() + dy.abs() + corners * BEND
    };
    // Costs kept as whole hundredths, for the heap's order; of two as cheap, the one further
    // on first.
    let key = |c: f32| (c * 100.0) as u64;
    best[from * 4] = 0.0;
    touched.push(from * 4);
    open.put((key(guess(from, 0)), Reverse(0), from * 4));
    let mut end = None;
    let mut popped = 0u32;
    while let Some((f, _, s)) = open.take() {
        popped = popped.wrapping_add(1);
        count(1);
        if popped.is_multiple_of(4096) && stop() {
            return None;
        }
        let (n, d) = (s / 4, s % 4);
        let here = best[s];
        if let Some((_, c)) = end
            && f >= key(c)
        {
            break;
        }
        if n == to {
            // Entered other than going right, it turns twice more.
            let total = here + if d == 0 { 0.0 } else { 2.0 * BEND };
            if end.is_none_or(|(_, c)| total < c) {
                end = Some((s, total));
            }
            continue;
        }
        for e in 0..4 {
            // Never straight back.
            if e ^ 1 == d {
                continue;
            }
            let Some((m, per)) = grid.step(n, e) else { continue };
            let (a, b) = (grid.point(n), grid.point(m));
            let mut cost = here + per * ((a[0] - b[0]).abs() + (a[1] - b[1]).abs());
            if e != d {
                cost += BEND;
            } else if n != from {
                let across = e / 2;
                let turning = corners.get(n).map_or(0, |c| c.iter().filter(|w| **w != net).count());
                cost += CROSS * (through[n][1 - across].iter().filter(|w| **w != net).count() + turning) as f32;
            }
            let t = m * 4 + e;
            if cost < best[t] {
                if best[t] == f32::INFINITY {
                    touched.push(t);
                }
                best[t] = cost;
                came[t] = s;
                open.put((key(cost + guess(m, e)), Reverse(key(cost)), t));
            }
        }
    }
    let Some((mut s, _)) = end else { return Some(vec![from, to]) };
    let mut out = vec![s / 4];
    while came[s] != usize::MAX {
        s = came[s];
        out.push(s / 4);
    }
    out.reverse();
    Some(out)
}

/// The points where a way turns: those in a line with their neighbours dropped.
fn turns(points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = vec![];
    for p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let level = (a[1] - b[1]).abs() < 1e-3 && (b[1] - p[1]).abs() < 1e-3;
            let upright = (a[0] - b[0]).abs() < 1e-3 && (b[0] - p[0]).abs() < 1e-3;
            if level || upright {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Sections of several ways, each with its way, indexed by position: `[0]` the level ones
/// (y, from x, to x, way) in the order of y, `[1]` the upright ones (x, from y, to y, way) in
/// the order of x; the rest (diagonal) as they come.
struct Sections([Vec<(f32, f32, f32, usize)>; 2], Vec<([[f32; 2]; 2], usize)>);

impl Sections {
    /// Per way of `of`, its sections meeting `about` (each by the index of its first point).
    fn meeting(ways: &[Vec<[f32; 2]>], of: &[usize], about: &Rect) -> Vec<(usize, Vec<usize>)> {
        let near = |w: usize| {
            count(ways[w].len());
            (0..ways[w].len().saturating_sub(1)).filter(|k| !apart(&bounds(&ways[w][*k..*k + 2]), about)).collect()
        };
        of.iter().map(|&w| (w, near(w))).collect()
    }

    /// The sections listed (as `meeting` gives them), as they stand in `ways`.
    fn cut(ways: &[Vec<[f32; 2]>], listed: &[(usize, Vec<usize>)]) -> Sections {
        let mut out = Sections([vec![], vec![]], vec![]);
        for (w, ks) in listed {
            let w = *w;
            count(ks.len());
            for s in ks.iter().map(|k| &ways[w][*k..*k + 2]) {
                match (0..2).find(|c| s[0][*c] == s[1][*c] && s[0][1 - c] != s[1][1 - c]) {
                    Some(c) => out.0[c].push((s[0][c], s[0][1 - c].min(s[1][1 - c]), s[0][1 - c].max(s[1][1 - c]), w)),
                    None => out.1.push(([s[0], s[1]], w)),
                }
            }
        }
        out.0.iter_mut().for_each(|l| l.sort_by(|a, b| a.0.total_cmp(&b.0)));
        out
    }

    fn section(c: usize, l: &(f32, f32, f32, usize)) -> [[f32; 2]; 2] {
        if c == 0 { [[l.1, l.0], [l.2, l.0]] } else { [[l.0, l.1], [l.0, l.2]] }
    }

    /// How often sections of these (lines `c`) cross those of `other` (lines `1 - c`): only
    /// those whose line lies within a section's stretch are compared.
    fn crossed(&self, c: usize, other: &Sections, keep: &dyn Fn(usize, usize) -> bool) -> usize {
        let them = &other.0[1 - c];
        let mut n = 0;
        for l in &self.0[c] {
            let first = them.partition_point(|t| t.0 <= l.1);
            let near = them[first..].iter().take_while(|t| t.0 < l.2);
            for t in near {
                count(1);
                n += usize::from(keep(l.3, t.3) && crosses(Self::section(c, l), Self::section(1 - c, t)));
            }
        }
        n
    }

    /// The diagonal sections of these against the level and upright ones of `other`.
    fn slanted(&self, other: &Sections, keep: &dyn Fn(usize, usize) -> bool) -> usize {
        let them = || other.0[0].iter().map(|l| (Self::section(0, l), l.3)).chain(other.0[1].iter().map(|l| (Self::section(1, l), l.3)));
        count(self.1.len() * (other.0[0].len() + other.0[1].len()));
        self.1.iter().map(|(s, a)| them().filter(|(t, b)| keep(*a, *b) && crosses(*s, *t)).count()).sum()
    }

    /// How often sections of these cross those of `other` (`keep`: of which two ways).
    fn between(&self, other: &Sections, keep: &dyn Fn(usize, usize) -> bool) -> usize {
        count(self.1.len() * other.1.len());
        let diagonal: usize = self.1.iter().map(|(s, a)| other.1.iter().filter(|(t, b)| keep(*a, *b) && crosses(*s, *t)).count()).sum();
        let straight = self.crossed(0, other, keep) + self.crossed(1, other, keep);
        straight + diagonal + self.slanted(other, keep) + other.slanted(self, &|a, b| keep(b, a))
    }

    /// How often sections of these cross each other (`keep`: of which two ways, either order).
    fn within(&self, keep: &dyn Fn(usize, usize) -> bool) -> usize {
        // A level and an upright section cross once; a diagonal one against all the rest.
        let diagonal = self.1.iter().enumerate().map(|(k, (s, a))| {
            count(self.1.len() - k - 1);
            self.1[k + 1..].iter().filter(|(t, b)| keep(*a, *b) && crosses(*s, *t)).count()
        });
        self.crossed(0, self, keep) + diagonal.sum::<usize>() + self.slanted(self, keep)
    }
}

/// Parallel sections on one line, of different wires, along overlapping stretches: spread
/// apart by `SPACING` (less where the room between the margins is less), in the order that
/// crosses least. `c`: the coordinate the sections keep (1 for level ones).
fn spread_apart(ways: &mut [Vec<[f32; 2]>], nets: &[usize], boxes: &[Rect], around: &[Rect], c: usize, stop: Stop) -> Option<()> {
    let s = 1 - c;
    // The corners about each way, as they stand outside the run being spread.
    let mut about: Vec<Rect> = ways.iter().map(|w| bounds(w)).collect();
    // Inner sections: the first and last are held by their ports.
    let mut all: Vec<(f32, f32, f32, usize, usize)> = vec![];
    for (w, way) in ways.iter().enumerate() {
        for k in 1..way.len().saturating_sub(2) {
            let (a, b) = (way[k], way[k + 1]);
            if (a[c] - b[c]).abs() < 1e-3 && (a[s] - b[s]).abs() > 1e-3 {
                all.push((a[c], a[s].min(b[s]), a[s].max(b[s]), w, k));
            }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut i = 0;
    while i < all.len() {
        // A run of sections on one line, each overlapping the run so far.
        let mut j = i + 1;
        let mut reach = all[i].2;
        while j < all.len() && (all[j].0 - all[i].0).abs() < 1e-3 && all[j].1 <= reach {
            reach = reach.max(all[j].2);
            j += 1;
        }
        let run = &all[i..j];
        i = j;
        if stop() {
            return None;
        }
        // A section through a box (one over a port leaves it so) stays where it was routed:
        // the shortest way out.
        let held = |r: &(f32, f32, f32, usize, usize)| boxes.iter().any(|b| through(b, ways[r.3][r.4], ways[r.3][r.4 + 1]));
        if run.iter().any(held) {
            continue;
        }
        let mut tracks: Vec<usize> = run.iter().map(|r| nets[r.3]).collect();
        tracks.sort();
        tracks.dedup();
        let (line, from, to) = (run[0].0, run[0].1, reach);
        // The room between the margins on either side.
        let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
        // A margin the line lies in leaves the box itself.
        let near = around.iter().zip(boxes).map(|(a, b)| if a[0][c] < line && line < a[1][c] { b } else { a });
        for r in near.filter(|r| r[0][s] < to && r[1][s] > from) {
            if r[1][c] <= line {
                lo = lo.max(r[1][c]);
            } else if r[0][c] >= line {
                hi = hi.min(r[0][c]);
            }
        }
        // A step (the sections before and after going on opposite ways) may go anywhere
        // between where they come from: in the middle of that.
        let beside = |r: &(f32, f32, f32, usize, usize)| (ways[r.3][r.4 - 1][c], ways[r.3][r.4 + 2][c]);
        let steps = run.iter().all(|r| (beside(r).0 - line) * (beside(r).1 - line) < 0.0);
        let room = run.iter().map(beside).fold((lo, hi), |(a, b), (u, v)| (a.max(u.min(v)), b.min(u.max(v))));
        let middle = if steps && room.0 < room.1 { (room.0 + room.1) / 2.0 } else { line };
        // First by where the wires come from and go to.
        let key = |t: usize| {
            let mine = run.iter().filter(|r| nets[r.3] == t);
            let ends: Vec<f32> = mine.flat_map(|r| [ways[r.3][r.4 - 1][c], ways[r.3][r.4 + 2][c]]).collect();
            ends.iter().sum::<f32>() / ends.len() as f32
        };
        let mut keyed: Vec<(f32, usize)> = tracks.iter().map(|t| (key(*t), *t)).collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut order: Vec<usize> = keyed.into_iter().map(|k| k.1).collect();
        let n = order.len() as f32 - 1.0;
        let gap = if n > 0.0 && hi - lo < SPACING * n { (hi - lo) / n } else { SPACING };
        let first = |middle: f32| (middle - gap * n / 2.0).clamp(lo, (hi - gap * n).max(lo));
        let wires: Vec<usize> = {
            let mut w: Vec<usize> = run.iter().map(|r| r.3).collect();
            w.sort();
            w.dedup();
            w
        };
        let place = |ways: &mut [Vec<[f32; 2]>], order: &[usize], first: f32| {
            for r in run {
                let at = first + gap * order.iter().position(|t| *t == nets[r.3]).unwrap_or(0) as f32;
                ways[r.3][r.4][c] = at;
                ways[r.3][r.4 + 1][c] = at;
            }
        };
        // Where anything moves in this run, whichever order and start are tried: crossings
        // elsewhere stay as they are, so only those of sections near it are compared.
        let mut moving = [[f32::INFINITY; 2], [f32::NEG_INFINITY; 2]];
        let ends = run.iter().flat_map(|r| [beside(r).0, beside(r).1]);
        let starts = [middle, line].map(first);
        for v in ends.chain([line]).chain(starts).chain(starts.map(|f| f + gap * n)) {
            (moving[0][c], moving[1][c]) = (moving[0][c].min(v), moving[1][c].max(v));
        }
        (moving[0][s], moving[1][s]) = (from, to);
        let moving = inflated(&moving, 1e-3);
        // Two wires' ways can cross: not the same, not from one port or to one port.
        let distinct = |a: usize, b: usize, ways: &[Vec<[f32; 2]>]| a != b && ways[a].first() != ways[b].first() && ways[a].last() != ways[b].last();
        // The sections meeting where things move stay the same in a run, whichever moves: a
        // section moved or touching one moved stays within it; so they are cut once.
        let listed = Sections::meeting(ways, &wires, &moving);
        let count = |ways: &[Vec<[f32; 2]>]| -> usize { Sections::cut(ways, &listed).within(&|a, b| distinct(a, b, ways)) };
        // The crossings among the run's wires of pairs with a wire of the tracks `two`.
        let involving = |ways: &[Vec<[f32; 2]>], two: [usize; 2]| -> usize {
            let (mine, rest): (Vec<_>, Vec<_>) = listed.iter().cloned().partition(|(w, _)| two.contains(&nets[*w]));
            let keep = |a: usize, b: usize| distinct(a, b, ways);
            let mine = Sections::cut(ways, &mine);
            mine.within(&keep) + mine.between(&Sections::cut(ways, &rest), &keep)
        };
        // Of the other wires only those near can cross: about them nothing changes in a run.
        let close: Vec<usize> = (0..ways.len()).filter(|b| !apart(&moving, &about[*b]) && !wires.contains(b)).collect();
        self::count(ways.len());
        let close = Sections::meeting(ways, &close, &moving);
        let others = |ways: &[Vec<[f32; 2]>]| -> usize {
            Sections::cut(ways, &listed).between(&Sections::cut(ways, &close), &|a, b| distinct(a, b, ways))
        };
        // Moved to the middle only where that crosses no more of the other wires.
        let before = others(ways);
        let mut start = first(middle);
        place(ways, &order, start);
        if middle != line && others(ways) > before {
            start = first(line);
            place(ways, &order, start);
        }
        if tracks.len() < 2 {
            wires.iter().for_each(|w| about[*w] = bounds(&ways[*w]));
            continue;
        }
        // Then each track carried past its neighbours, one at a time, while that takes crossings
        // away: past neighbours whose exchange changes nothing too (two tracks that cross twice
        // may have a third between them), as far as the run crosses no more than before.
        let mut least = count(ways);
        let mut better = true;
        while better && least > 0 {
            better = false;
            for k in 0..order.len() {
                for back in [false, true] {
                    let (mut at, mut now, mut best) = (k, least, (least, k));
                    while if back { at > 0 } else { at + 1 < order.len() } {
                        let other = if back { at - 1 } else { at + 1 };
                        // Only the crossings of the two tracks exchanged change.
                        let two = [order[at], order[other]];
                        let was = involving(ways, two);
                        order.swap(at, other);
                        place(ways, &order, start);
                        now = now - was + involving(ways, two);
                        at = other;
                        if now < best.0 {
                            best = (now, at);
                        } else if now > least {
                            break;
                        }
                    }
                    let t = order.remove(at);
                    order.insert(if best.0 < least { best.1 } else { k }, t);
                    place(ways, &order, start);
                    if best.0 < least {
                        least = best.0;
                        better = true;
                        break;
                    }
                }
            }
        }
        wires.iter().for_each(|w| about[*w] = bounds(&ways[*w]));
    }
    Some(())
}

/// A step across between two level sections going on the same way, made a diagonal where
/// that is free and crosses nothing more.
fn diagonals(ways: &mut [Vec<[f32; 2]>], around: &[Rect]) {
    for w in 0..ways.len() {
        let mut k = 0;
        while k + 3 < ways[w].len() {
            let p = &ways[w];
            let (a, b, c, d) = (p[k], p[k + 1], p[k + 2], p[k + 3]);
            let rise = (c[1] - b[1]).abs();
            let (dir, along) = ((b[0] - a[0]).signum(), (d[0] - c[0]).signum());
            let fits = (b[0] - a[0]).abs() >= rise / 2.0 + MARGIN && (d[0] - c[0]).abs() >= rise / 2.0 + MARGIN;
            let step = a[1] == b[1] && c[1] == d[1] && b[0] == c[0] && rise > 1e-3 && dir == along && dir != 0.0;
            if step && fits {
                let (q, r) = ([b[0] - dir * rise / 2.0, b[1]], [c[0] + dir * rise / 2.0, c[1]]);
                let free = !around.iter().any(|o| through(o, q, r));
                // Only the three sections changed cross otherwise: those compared.
                let others = |piece: &[[f32; 2]]| (0..ways.len()).filter(|o| *o != w && can_cross(&ways[w], &ways[*o])).map(|o| sections_crossing(piece, &ways[o])).sum::<usize>();
                if free && others(&[a, q, r, d]) <= others(&[a, b, c, d]) {
                    (ways[w][k + 1], ways[w][k + 2]) = (q, r);
                }
            }
            k += 1;
        }
    }
}

/// The ways of `wires` (each from a point on a box's right edge to a point on a box's left
/// edge) past `boxes`: sections level or upright, or diagonal where that is shorter and free,
/// kept `MARGIN` from every box, through none; the cheapest by length, corners and crossings;
/// parallel ones `SPACING` apart, ordered to cross least. Wires from one point share their
/// way where it is one. The same for the same input.
pub fn route(boxes: &[Rect], wires: &[[[f32; 2]; 2]]) -> Vec<Vec<[f32; 2]>> {
    route_unless(boxes, wires, &|| false).expect("never stopped")
}

/// Whether a routing is to be given up (a newer one is asked).
pub(crate) type Stop<'a> = &'a dyn Fn() -> bool;

/// The same, given up (`None`) once `stop` says so.
pub fn route_unless(boxes: &[Rect], wires: &[[[f32; 2]; 2]], stop: Stop) -> Option<Vec<Vec<[f32; 2]>>> {
    let around: Vec<Rect> = boxes.iter().map(|r| inflated(r, MARGIN)).collect();
    let leads: Vec<[f32; 2]> = wires.iter().map(|w| [lead(boxes, w[0], 1.0), lead(boxes, w[1], -1.0)]).collect();
    let grid = Grid::new(boxes, &around, wires, &leads);
    let nets: Vec<usize> = wires.iter().map(|w| wires.iter().position(|v| v[0] == w[0]).unwrap_or(0)).collect();
    // Routed one after another, each around those before: the shortest first.
    let span = |w: usize| (wires[w][1][0] - wires[w][0][0]).abs() + (wires[w][1][1] - wires[w][0][1]).abs();
    let mut order: Vec<usize> = (0..wires.len()).collect();
    order.sort_by(|a, b| span(*a).total_cmp(&span(*b)).then(a.cmp(b)));
    routed(&grid, boxes, wires, &leads, &nets, &order, stop)
}

/// How far a wire runs straight from its port at `p` (`dir` 1 going right, -1 going left)
/// before it may turn: `MARGIN`, or half the way to a box standing nearer in front of the port,
/// where the margin would end inside it.
fn lead(boxes: &[Rect], p: [f32; 2], dir: f32) -> f32 {
    let gap = |r: &Rect| match dir > 0.0 {
        true => r[0][0] - p[0],
        false => p[0] - r[1][0],
    };
    boxes.iter().filter(|r| r[0][1] < p[1] && p[1] < r[1][1]).map(gap).filter(|g| *g > 0.0 && *g < 2.0 * MARGIN).fold(MARGIN, |m, g| m.min(g / 2.0))
}

/// Where a way on the grid is held: `through[n]` the wires passing straight through point n
/// across and along, `corners[n]` those turning there; put there or taken away.
fn hold(grid: &Grid, nodes: &[usize], net: usize, through: &mut [[Vec<usize>; 2]], corners: &mut [Vec<usize>], put: bool) {
    // Its ends go on across to their ports.
    let across = |k: usize| k == 0 || k == nodes.len() || nodes[k - 1] / grid.xs.len() == nodes[k] / grid.xs.len();
    for (k, n) in nodes.iter().copied().enumerate() {
        let list = match (across(k), across(k + 1)) {
            (true, true) => &mut through[n][0],
            (false, false) => &mut through[n][1],
            _ => &mut corners[n],
        };
        if put {
            list.push(net);
        } else if let Some(i) = list.iter().position(|w| *w == net) {
            list.swap_remove(i);
        }
    }
}

/// Whether a way on the grid passes straight through a point where another wire turns: a
/// crossing its search did not count.
fn passes_corner(grid: &Grid, nodes: &[usize], net: usize, corners: &[Vec<usize>]) -> bool {
    let row = |n: usize| n / grid.xs.len();
    nodes.windows(3).any(|t| (row(t[0]) == row(t[1])) == (row(t[1]) == row(t[2])) && corners[t[1]].iter().any(|w| *w != net))
}

fn way_of(grid: &Grid, wire: [[f32; 2]; 2], nodes: &[usize]) -> Vec<[f32; 2]> {
    turns(std::iter::once(wire[0]).chain(nodes.iter().map(|n| grid.point(*n))).chain([wire[1]]).collect())
}

fn routed(grid: &Grid, boxes: &[Rect], wires: &[[[f32; 2]; 2]], leads: &[[f32; 2]], nets: &[usize], order: &[usize], stop: Stop) -> Option<Vec<Vec<[f32; 2]>>> {
    let around: Vec<Rect> = boxes.iter().map(|r| inflated(r, MARGIN)).collect();
    let around = &around[..];
    let points = grid.xs.len() * grid.ys.len();
    let mut through: Vec<[Vec<usize>; 2]> = vec![[vec![], vec![]]; points];
    let mut corners: Vec<Vec<usize>> = vec![vec![]; points];
    let mut ways = vec![vec![]; wires.len()];
    let mut paths = vec![vec![]; wires.len()];
    let mut search = Search::new(grid);
    let ends = |w: usize| (grid.at([wires[w][0][0] + leads[w][0], wires[w][0][1]]), grid.at([wires[w][1][0] - leads[w][1], wires[w][1][1]]));
    for &w in order {
        paths[w] = cheapest(grid, &mut search, ends(w), nets[w], &through, &[], stop)?;
        hold(grid, &paths[w], nets[w], &mut through, &mut corners, true);
        ways[w] = way_of(grid, wires[w], &paths[w]);
    }
    spread_apart(&mut ways, nets, boxes, around, 1, stop)?;
    spread_apart(&mut ways, nets, boxes, around, 0, stop)?;
    // Last, each way passing straight through another's corner (which its search did not count
    // as crossed) searched again among all the others, corners counted, and kept where it
    // crosses fewer of them.
    let mut moved = false;
    for &w in order {
        if !passes_corner(grid, &paths[w], nets[w], &corners) {
            continue;
        }
        hold(grid, &paths[w], nets[w], &mut through, &mut corners, false);
        let again = cheapest(grid, &mut search, ends(w), nets[w], &through, &corners, stop)?;
        let way = way_of(grid, wires[w], &again);
        let crossed = |way: &[[f32; 2]]| (0..ways.len()).filter(|v| *v != w).map(|v| crossings_of(way, &ways[v])).sum::<usize>();
        // Priced as the search prices, the crossings counted as they are.
        let priced = |way: &[[f32; 2]], crossed: usize| length(way) + BEND * way.len() as f32 + CROSS * crossed as f32;
        let (now, was) = (crossed(&way), crossed(&ways[w]));
        if again != paths[w] && now < was && priced(&way, now) < priced(&ways[w], was) {
            (paths[w], ways[w], moved) = (again, way, true);
        }
        hold(grid, &paths[w], nets[w], &mut through, &mut corners, true);
    }
    if moved {
        spread_apart(&mut ways, nets, boxes, around, 1, stop)?;
        spread_apart(&mut ways, nets, boxes, around, 0, stop)?;
    }
    diagonals(&mut ways, around);
    Some(ways)
}

/// A rounded corner: the arc from `from` to `to` about `centre`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub centre: [f32; 2],
    pub radius: f32,
    pub from: [f32; 2],
    pub to: [f32; 2],
}

/// Per inner point of `way`, the arc rounding its corner: of `radius`, smaller where a
/// section is too short to hold it (an arc takes at most half of an inner section); none
/// where the way goes straight on.
pub fn arcs(way: &[[f32; 2]], radius: f32) -> Vec<Option<Arc>> {
    let unit = |a: [f32; 2], b: [f32; 2]| {
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        (if l > 0.0 { [(b[0] - a[0]) / l, (b[1] - a[1]) / l] } else { [0.0; 2] }, l)
    };
    (1..way.len().saturating_sub(1))
        .map(|k| {
            let (a, p, b) = (way[k - 1], way[k], way[k + 1]);
            let ((i, li), (o, lo)) = (unit(a, p), unit(p, b));
            let turn = (i[0] * o[0] + i[1] * o[1]).clamp(-1.0, 1.0).acos();
            if turn < 1e-3 || li == 0.0 || lo == 0.0 {
                return None;
            }
            let half = |l: f32, end: bool| if end { l } else { l / 2.0 };
            let room = half(li, k == 1).min(half(lo, k + 2 == way.len()));
            let tan = (turn / 2.0).tan();
            let r = radius.min(room / tan);
            let t = r * tan;
            let (from, to) = ([p[0] - i[0] * t, p[1] - i[1] * t], [p[0] + o[0] * t, p[1] + o[1] * t]);
            // Towards the inside of the turn.
            let side = (i[0] * o[1] - i[1] * o[0]).signum();
            let centre = [from[0] - i[1] * side * r, from[1] + i[0] * side * r];
            Some(Arc { centre, radius: r, from, to })
        })
        .collect()
}

/// `way` with its corners rounded by `arcs`, as points close enough to draw.
pub fn rounded(way: &[[f32; 2]], radius: f32) -> Vec<[f32; 2]> {
    let mut out = way.iter().take(1).copied().collect::<Vec<_>>();
    for (k, arc) in arcs(way, radius).into_iter().enumerate() {
        let Some(Arc { centre, radius, from, to }) = arc else {
            out.push(way[k + 1]);
            continue;
        };
        let angle = |p: [f32; 2]| (p[1] - centre[1]).atan2(p[0] - centre[0]);
        let (a, mut b) = (angle(from), angle(to));
        let pi = std::f32::consts::PI;
        while b - a > pi {
            b -= 2.0 * pi;
        }
        while a - b > pi {
            b += 2.0 * pi;
        }
        out.extend((0..=8).map(|s| {
            let t = a + (b - a) * s as f32 / 8.0;
            [centre[0] + radius * t.cos(), centre[1] + radius * t.sin()]
        }));
    }
    out.extend(way.last().filter(|_| way.len() > 1));
    out
}
