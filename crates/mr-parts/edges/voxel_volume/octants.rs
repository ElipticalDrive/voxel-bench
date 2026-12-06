//! The octants of a cube of cells: which of the eight children of a node (a cube of `2^level`
//! cells a side) holds a cell.

/// The digit of the offset `r` at `level` (of the node whose children it picks): the bits of `r`
/// at `level - 1`, z the highest.
pub fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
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
