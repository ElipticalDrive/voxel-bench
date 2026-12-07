use super::*;

#[test]
fn its_pictures_survive_their_stored_form_and_give_known_texels() {
    let p = Shape::pictures();
    assert_eq!(Pictures::of(&p.words()), p);
    // Material 1, any side: the checker, (0, 0) white, (1, 0) dark red.
    assert_eq!(p.texel(1, 3, [0.1, 0.1]), Some([1.0, 1.0, 1.0]));
    assert_eq!(p.texel(1, 0, [0.3, 0.1]), Some([0.5, 0.1, 0.1]));
    // Material 2 on +z: the quarters, bottom right yellow (the edge kept inside).
    assert_eq!(p.texel(2, 4, [1.0, 1.0]), Some([1.0, 1.0, 0.0]));
    // Material 2 on -x: the strip, column 2 of row 1.
    assert_eq!(p.texel(2, 1, [0.9, 0.6]), Some([1.0, 0.5, 0.0]));
    // Material 3 on -x, and a material past the end: none.
    assert_eq!(p.texel(3, 1, [0.5, 0.5]), None);
    assert_eq!(p.texel(9, 0, [0.5, 0.5]), None);
    assert_eq!(world_changes::feed::<Edited<Shape>>(&[3.0, 0.0, 0.0])().len(), 12);
}
