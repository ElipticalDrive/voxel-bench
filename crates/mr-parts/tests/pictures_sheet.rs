//! The observer of pictures: the sheet of the world feeding pictures holds its known texels
//! at their known cells (a row per material, a cell per side, each picture enlarged by nearest
//! texel to the largest one's size, the cells a pixel apart), and a side of none is marked.
use mr_parts::image::Image;

/// The pictures the one world feeding them gives, as the observer of their type shows them.
fn sheet() -> Image {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "Arc<Pictures>").expect("pictures").ty;
    // The one world feeding pictures (named by no test).
    let mut feeding = mr_parts::worlds().into_iter().filter(|w| w.1.feeds.iter().any(|f| f.0 == ty));
    let world = feeding.next().expect("a world feeding pictures").1;
    assert!(feeding.next().is_none(), "one world feeds pictures");
    let defaults: Vec<f64> = world.settings.iter().map(|s| s.1).collect();
    let feed = world.feeds.iter().find(|f| f.0 == ty).expect("pictures fed").1;
    let words = feed(&defaults)();
    let observer = mr_parts::observers().into_iter().find(|o| o.ty == ty).expect("an observer of pictures");
    (observer.image)(&words, [1, 1]).expect("a sheet")
}

fn byte(c: [f32; 3]) -> [u8; 3] {
    c.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
}

fn at(image: &Image, x: u32, y: u32) -> [u8; 3] {
    image.rgb[(y * image.w + x) as usize]
}

#[test]
fn the_sheet_of_the_world_feeding_pictures_holds_its_texels_at_their_cells() {
    let s = sheet();
    // Cells of 4 by 4 (the checker), six a row, three materials, a pixel between.
    assert_eq!((s.w, s.h), (6 * 4 + 5, 3 * 4 + 2));
    let cell = |side: u32, material: u32, i: u32, j: u32| at(&s, side * 5 + i, (material - 1) * 5 + j);
    let (white, red) = (byte([1.0; 3]), byte([0.5, 0.1, 0.1]));
    // Material 1: the checker on every side, texel for pixel.
    for side in 0..6 {
        for (i, j) in (0..4).flat_map(|i| (0..4).map(move |j| (i, j))) {
            assert_eq!(cell(side, 1, i, j), if (i + j) % 2 == 0 { white } else { red }, "side {side} at {i} {j}");
        }
    }
    // Material 2: the strip (3 by 2) on +x and -x, the checker on +y and -y, the quarters on +z
    // and -z, each enlarged by nearest texel.
    let strip = |k: u32| byte([k as f32 / 5.0, 0.5, 1.0 - k as f32 / 5.0]);
    for side in [0, 1] {
        // Columns at 1/8, 3/8, 5/8, 7/8 of 3: 0, 1, 1, 2; rows at 1/8 .. 7/8 of 2: 0, 0, 1, 1.
        for (i, x) in [0, 1, 1, 2].into_iter().enumerate() {
            for (j, y) in [0, 0, 1, 1].into_iter().enumerate() {
                assert_eq!(cell(side, 2, i as u32, j as u32), strip(y * 3 + x), "side {side} at {i} {j}");
            }
        }
    }
    assert_eq!((cell(2, 2, 0, 0), cell(3, 2, 1, 0)), (white, red));
    let quarters = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]].map(byte);
    for side in [4, 5] {
        for (i, j) in (0..4).flat_map(|i| (0..4).map(move |j| (i, j))) {
            assert_eq!(cell(side, 2, i, j), quarters[(j / 2 * 2 + i / 2) as usize], "side {side} at {i} {j}");
        }
    }
    // Material 3: no picture anywhere, every side marked: grey, its diagonals darker.
    let (grey, dark) = (byte([0.5; 3]), byte([0.25; 3]));
    for side in 0..6 {
        assert_eq!([cell(side, 3, 0, 0), cell(side, 3, 3, 0), cell(side, 3, 1, 0), cell(side, 3, 0, 2)], [dark, dark, grey, grey]);
    }
    // The lines between the cells.
    assert!((0..s.h).all(|y| at(&s, 4, y) == [0; 3]) && (0..s.w).all(|x| at(&s, x, 9) == [0; 3]));
}

#[test]
fn no_pictures_are_one_row_of_sides_of_none() {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "Arc<Pictures>").expect("pictures").ty;
    let observer = mr_parts::observers().into_iter().find(|o| o.ty == ty).expect("an observer of pictures");
    for words in [vec![], vec![0, 0]] {
        let s = (observer.image)(&words, [1, 1]).expect("a sheet");
        assert_eq!((s.w, s.h), (6 * 4 + 5, 4));
        assert_eq!([at(&s, 0, 0), at(&s, 1, 0)], [byte([0.25; 3]), byte([0.5; 3])]);
    }
}
