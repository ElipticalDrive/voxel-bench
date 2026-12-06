//! The octants of a cube of cells: which of the eight children of a node (a cube of `2^level`
//! cells a side) holds a cell.

/// The digit of the offset `r` at `level` (of the node whose children it picks): the bits of `r`
/// at `level - 1`, z the highest.
pub fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
}

/// Every octant of the tree (`nodes`: eight words a node, 0 an empty child, else the child's
/// node + 1; `levels` of them from the root cube at `org`) that the box `lo .. hi` meets is
/// empty, found by going down where one is not.
pub fn empty(nodes: &[u32], org: [i32; 3], levels: u32, lo: [i32; 3], hi: [i32; 3]) -> bool {
    if levels == 0 {
        return true;
    }
    let mut stack = vec![(org, 0usize, levels)];
    while let Some((org, node, level)) = stack.pop() {
        let half = 1 << (level - 1);
        for i in 0..8 {
            let at = [0, 1, 2].map(|a| org[a] + if i >> a & 1 == 1 { half } else { 0 });
            if (0..3).any(|a| at[a] >= hi[a] || at[a] + half <= lo[a]) {
                continue;
            }
            let e = nodes[node * 8 + i];
            if e == 0 {
                continue;
            }
            if level == 1 {
                return false;
            }
            stack.push((at, e as usize - 1, level - 1));
        }
    }
    true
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
