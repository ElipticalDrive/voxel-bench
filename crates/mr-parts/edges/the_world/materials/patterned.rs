//! Textures made by a rule from a world's flat colours, the shared way a world states its
//! textures where it keeps none by hand: material `k` gets one texture of 16 by 16 texels on all
//! six faces, the textures side by side in the world's one map (material 1 leftmost), a pattern chosen by `k` (bricks, a checker, diagonal bands, tiles) with a grain
//! of its own, whose mean is the material's flat colour, so a world looks alike with and without
//! textures. Each channel strays from the flat colour by at most half its distance to 0 or 1,
//! the nearer; a channel at 0 or 1 (or outside) stays flat.
use super::{
    Coloured,
    pictures::{Picture, Textures},
};
use mr_core::Vec3;

/// The pictures' width and height in texels.
pub(crate) const SIZE: u32 = 16;

/// How far a channel strays, as a part of its distance to the nearer of 0 and 1.
const DEPTH: f32 = 0.5;

/// The textures of materials coloured `colours` (material 1 and up at index 0 and up).
pub fn of(colours: &[Vec3]) -> Textures {
    let pictures: Vec<Picture> = colours.iter().enumerate().map(|(k, &c)| picture(k as u32 + 1, c)).collect();
    Textures::packed(&pictures, &(0..colours.len() as u32).map(|k| [Some(k); 6]).collect::<Vec<_>>())
}

/// The picture of material `material` coloured `colour`.
pub fn picture(material: u32, colour: Vec3) -> Picture {
    let n = SIZE;
    let raw: Vec<f32> = (0..n * n).map(|i| pattern(material, i % n, i / n) + 0.5 * grain(material, i % n, i / n)).collect();
    let mean = raw.iter().sum::<f32>() / raw.len() as f32;
    let span = raw.iter().map(|r| (r - mean).abs()).fold(0.0, f32::max).max(f32::EPSILON);
    let texels = raw
        .iter()
        .map(|r| {
            let p = (r - mean) / span;
            colour.map(|c| c + p * DEPTH * c.min(1.0 - c).max(0.0))
        })
        .collect();
    Picture { size: [n, n], texels }
}

/// The pattern of `material` at texel (x, y), 0 or -1 (lines) or ±1 (cells).
fn pattern(material: u32, x: u32, y: u32) -> f32 {
    match material % 4 {
        // Bricks 8 wide and 4 high, every other row shifted by half, their joints dark.
        1 => -((y.is_multiple_of(4) || (x + 4 * (y / 4 % 2)).is_multiple_of(8)) as u32 as f32),
        // A checker of 4 by 4 cells.
        2 => if (x / 4 + y / 4).is_multiple_of(2) { 1.0 } else { -1.0 },
        // Diagonal bands 4 wide.
        3 => if ((x + y) / 4).is_multiple_of(2) { 1.0 } else { -1.0 },
        // Tiles 8 by 8, their joints dark.
        _ => -((x.is_multiple_of(8) || y.is_multiple_of(8)) as u32 as f32),
    }
}

/// A grain of `material` at texel (x, y): -0.5 to 0.5, the same every time.
fn grain(material: u32, x: u32, y: u32) -> f32 {
    let mut h = material.wrapping_mul(0x9E37_79B9) ^ x.wrapping_mul(0x85EB_CA6B) ^ y.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0 - 0.5
}

/// The textures of a [`Coloured`] world made by the rule from its colours, each value.
pub fn feed<C: Coloured>(values: &[f64]) -> crate::Feed {
    let words = of(&C::colours(values)).words();
    Box::new(move || words.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_is_16_by_16_its_mean_the_flat_colour_inside_0_to_1() {
        let colours = [[0.6, 0.55, 0.5], [0.7; 3], [0.0, 1.0, 0.95], [0.2, 0.3, 0.8], [0.5; 3]];
        let p = of(&colours);
        assert_eq!(p.map.size, [5 * SIZE, SIZE]);
        for (k, c) in colours.iter().enumerate() {
            use super::super::pictures::{Face, Rect, SQUARE};
            assert_eq!(p.rects[k], Rect { at: [k as u32 * SIZE, 0], size: [SIZE, SIZE] });
            assert_eq!(p.faces[k], [Some(Face::of(k as u32, SQUARE)); 6]);
            let pic = picture(k as u32 + 1, *c);
            assert_eq!(pic.size, [SIZE, SIZE]);
            let n = SIZE as usize;
            let mapped = (0..n * n).map(|i| p.map.texels[i / n * 5 * n + k * n + i % n]);
            assert!(mapped.eq(pic.texels.iter().copied()), "material {}: its texture in the map", k + 1);
            let mut mean = [0.0f32; 3];
            for t in &pic.texels {
                (0..3).for_each(|i| mean[i] += t[i] / pic.texels.len() as f32);
                assert!(t.iter().all(|&v| (0.0..=1.0).contains(&v)), "material {}: {t:?}", k + 1);
            }
            (0..3).for_each(|i| assert!((mean[i] - c[i]).abs() < 1e-4, "material {}: {mean:?}", k + 1));
            assert!(pic.texels.iter().any(|t| t != c), "material {}: flat", k + 1);
        }
    }
}
