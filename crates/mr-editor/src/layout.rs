//! Boxes and the wires between them laid out: columns by the longest path, rows with few
//! crossings, wires led past the boxes of the columns they cross. The same for the same input.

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

/// The way of a wire.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// From left to right through these points: level across the columns it crosses.
    Across(Vec<[f32; 2]>),
    /// Back around: right to `right`, along at `lane`, left to `left`.
    Around { right: f32, lane: f32, left: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    /// Each box's top left corner.
    pub at: Vec<[f32; 2]>,
    /// Each box's column.
    pub column: Vec<usize>,
    /// Each wire's way.
    pub ways: Vec<Way>,
}

/// Between columns, between the boxes of one, around a wire crossing one.
const COLUMN_GAP: f32 = 75.0;
const ROW_GAP: f32 = 22.0;
const WIRE_GAP: f32 = 9.0;
const WIRE: f32 = 6.0;
/// How far a wire going around goes from what it goes around.
const AROUND: f32 = 15.0;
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

fn crossings(rows: &[Vec<usize>], pieces: &[Vec<Piece>], vertices: &[Vertex]) -> usize {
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
    let mut best = (crossings(&rows, pieces, vertices), rows.clone());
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
        let n = crossings(&rows, pieces, vertices);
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
                let n = crossings(&rows, pieces, vertices);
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
    // Per wire going across, its vertices between its ends.
    let mut between: Vec<Option<Vec<usize>>> = vec![];
    for w in wires {
        let (a, b) = (column[w.from.0], column[w.to.0]);
        between.push((a < b).then(|| {
            let mut mine = vec![];
            let mut last = w.from;
            for c in a + 1..b {
                vertices.push(Vertex { column: c, height: WIRE, boxed: false });
                let v = vertices.len() - 1;
                pieces[c - 1].push(Piece { from: last, to: (v, WIRE / 2.0) });
                last = (v, WIRE / 2.0);
                mine.push(v);
            }
            pieces[b - 1].push(Piece { from: last, to: w.to });
            mine
        }));
    }
    let mut rows: Vec<Vec<usize>> = vec![vec![]; count];
    for (v, vertex) in vertices.iter().enumerate() {
        rows[vertex.column].push(v);
    }
    let rows = ordered(rows, &pieces, &vertices);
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
    let mut arounds = 0;
    let mut owned = vec![0; boxes.len()];
    let ways = wires.iter().zip(&between).map(|(w, between)| {
        let start = [at[w.from.0][0] + boxes[w.from.0].size[0], at[w.from.0][1] + w.from.1];
        let end = [at[w.to.0][0], at[w.to.0][1] + w.to.1];
        let (a, b) = (column[w.from.0], column[w.to.0]);
        match between {
            Some(between) => {
                let mut points = vec![start];
                if edges[a][1] - start[0] > 1.0 {
                    points.push([edges[a][1], start[1]]);
                }
                for v in between {
                    let level = y[*v] + WIRE / 2.0;
                    points.extend(edges[vertices[*v].column].map(|x| [x, level]));
                }
                points.push(end);
                Way::Across(points)
            }
            None if own(w) => {
                let [x, y] = at[w.from.0];
                let k = owned[w.from.0] as f32;
                owned[w.from.0] += 1;
                let lane = y + boxes[w.from.0].size[1] + LANE * (k + 0.8);
                Way::Around { right: x + boxes[w.from.0].size[0] + AROUND + k * 6.0, lane, left: x - AROUND - k * 6.0 }
            }
            None => {
                let crossed = (0..vertices.len()).filter(|v| (b..=a).contains(&vertices[*v].column));
                let bottom = crossed.map(|v| y[v] + vertices[v].height).fold(0.0, f32::max);
                let k = arounds as f32;
                arounds += 1;
                Way::Around { right: edges[a][1] + AROUND + k * 6.0, lane: bottom + AROUND + k * LANE, left: edges[b][0] - AROUND - k * 6.0 }
            }
        }
    });
    let ways = ways.collect();
    Laid { at, column, ways }
}

/// The way of a wire with an end at a box moved by hand, from its way as laid out (`laid`,
/// between the ends `was`): from `start` to `end` through the levels it was led along that
/// still lie between them (those level with an end move with it), turning to the next level
/// as soon as it leaves one, as wide a turn as between columns; around what reaches down to
/// `bottom` if it goes back.
pub fn moved(laid: &Way, was: [[f32; 2]; 2], start: [f32; 2], end: [f32; 2], bottom: f32) -> Way {
    if end[0] <= start[0] + 8.0 {
        return Way::Around { right: start[0] + AROUND, lane: bottom + AROUND, left: end[0] - AROUND };
    }
    let inner = match laid {
        Way::Across(points) if points.len() > 2 => &points[1..points.len() - 1],
        _ => &[][..],
    };
    let leading = inner.iter().take_while(|p| p[1] == was[0][1]).count();
    let trailing = inner.len() - inner.iter().rev().take_while(|p| p[1] == was[1][1]).count();
    let mut points = vec![start];
    for (k, p) in inner.iter().enumerate() {
        let level = if k < leading { start[1] } else if k >= trailing { end[1] } else { p[1] };
        if start[0] < p[0] && p[0] < end[0] {
            points.push([p[0], level]);
        }
    }
    points.push(end);
    let mut out = vec![start];
    for p in &points[1..] {
        let from = out[out.len() - 1];
        if p[1] != from[1] && p[0] - from[0] > COLUMN_GAP {
            out.push([from[0] + COLUMN_GAP, p[1]]);
        }
        out.push(*p);
    }
    Way::Across(out)
}
