//! The sides of a cell, numbered once for whoever needs them: hits' places on their faces, the
//! pictures on a material's sides.

/// The side of a cell a surface of orientation `n` looks most towards: 0 to 5 for +x, -x, +y,
/// -y, +z, -z (the axis of its largest component, of equal ones the first, by its sign); all
/// zero (a ray starting inside a cell) as facing up (+y).
#[inline]
pub fn side(n: [f32; 3]) -> usize {
    if n == [0.0; 3] {
        return 2;
    }
    let mut axis = 0;
    for a in 1..3 {
        if n[a].abs() > n[axis].abs() {
            axis = a;
        }
    }
    2 * axis + usize::from(n[axis] < 0.0)
}

/// How far the way `w` in the world goes across `side` of a cell and down it, as seen from outside
/// (what `ray_query::place` measures a place by). The same in WGSL: `levels_across`, of the levels.
pub fn across(side: usize, [x, y, z]: [f64; 3]) -> [f64; 2] {
    match side {
        0 => [-z, -y],
        1 => [z, -y],
        2 => [x, z],
        3 => [x, -z],
        4 => [x, -y],
        _ => [-x, -y],
    }
}

/// [`side`] in WGSL, `ray_query_side(n)`: declared by every ray query port (its WGSL draws on
/// it) and by any other port whose readers need it (a picture per side).
pub const WGSL: &str = "
// The side a surface of orientation n looks most towards, 0 to 5 (ray_query::side).
fn ray_query_side(n: vec3<f32>) -> u32 {
    if (all(n == vec3<f32>(0.0))) { return 2u; }
    let a = abs(n);
    var axis = 0u;
    if (a.y > a.x) { axis = 1u; }
    if (a.z > a[axis]) { axis = 2u; }
    return 2u * axis + select(0u, 1u, n[axis] < 0.0);
}

";
