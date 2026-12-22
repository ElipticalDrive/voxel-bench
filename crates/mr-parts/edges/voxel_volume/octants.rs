//! The octants of a cube of cells: which of the eight children of a node (a cube of `2^level`
//! cells a side) holds a cell.

/// The digit of the offset `r` at `level` (of the node whose children it picks): the bits of `r`
/// at `level - 1`, z the highest.
pub(crate) fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
}

/// Every octant of the tree (`nodes`: eight words a node, 0 an empty child, else the child's
/// node + 1; `levels` of them from the root cube at `org`) that the box `lo .. hi` meets is
/// empty, found by going down where one is not.
pub fn empty(nodes: &[u32], org: [i32; 3], levels: u32, lo: [i32; 3], hi: [i32; 3]) -> bool {
    let child = |node: usize, d: usize| (nodes[node * 8 + d] as usize).checked_sub(1);
    empty_with(org, 0, levels, 1, child, lo, hi)
}

/// The same for any tree whose nodes have `2^bits` children a side (`bits` 1: eight children,
/// 2: sixty-four) in the order x lowest: `child(node, d)` is the node child `d` of `node` names,
/// `None` for an empty one; the root is `root`, a cube of `levels` levels at `org`.
pub(crate) fn empty_with(
    org: [i32; 3],
    root: usize,
    levels: u32,
    bits: u32,
    child: impl Fn(usize, usize) -> Option<usize>,
    lo: [i32; 3],
    hi: [i32; 3],
) -> bool {
    if levels == 0 {
        return true;
    }
    let mut stack = vec![(org, root, levels)];
    while let Some((org, node, level)) = stack.pop() {
        let side = 1i64 << (bits * (level - 1));
        for d in 0..1usize << (3 * bits) {
            let Some(c) = child(node, d) else { continue };
            let at = [0, 1, 2]
                .map(|a| org[a] as i64 + side * ((d >> (bits * a as u32)) & ((1 << bits) - 1)) as i64);
            if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                continue;
            }
            if level == 1 {
                return false;
            }
            stack.push((at.map(|v| v as i32), c, level - 1));
        }
    }
    true
}

/// A tree of eight-word nodes made from cells (see [`empty`] for the form): the lowest cell,
/// the size of the box holding them all, the levels of the root cube (the least that holds the
/// box), the nodes, the root first. `None` for no cells.
pub struct Built {
    pub min: [i32; 3],
    pub size: [i32; 3],
    pub levels: u32,
    pub nodes: Vec<u32>,
}

/// The tree of eight-word nodes holding `cells` (material at the cell), the root cube's
/// origin the lowest cell.
pub fn build(cells: impl Iterator<Item = ([i32; 3], u16)>) -> Option<Built> {
    let mut cells: Vec<_> = cells.collect();
    cells.sort_unstable();
    let lo = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])))?;
    let hi = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])))?;
    let size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
    let mut levels = 1;
    while (0..3).any(|a| size[a] as i64 > 1 << levels) {
        levels += 1;
    }
    let mut nodes = vec![0; 8];
    for (c, m) in cells {
        let c = [0, 1, 2].map(|a| c[a] - lo[a]);
        let mut node = 0;
        for level in (2..=levels).rev() {
            let slot = node * 8 + digit(c, level);
            if nodes[slot] == 0 {
                nodes.extend([0; 8]);
                nodes[slot] = (nodes.len() / 8) as u32;
            }
            node = nodes[slot] as usize - 1;
        }
        nodes[node * 8 + digit(c, 1)] = m as u32;
    }
    Some(Built { min: lo, size, levels, nodes })
}

/// [`digit`] in WGSL, for a component's storage: `fn $self.digit(r, level) -> u32`.
macro_rules! digit_wgsl {
    () => {
        concat!(
            "fn $self.digit(r: vec3<i32>, level: u32) -> u32 {\n",
            "    let d = (vec3<u32>(r) >> vec3<u32>(level - 1u)) & vec3<u32>(1u);\n",
            "    return (d.z * 2u + d.y) * 2u + d.x;\n",
            "}\n"
        )
    };
}
pub(crate) use digit_wgsl;
