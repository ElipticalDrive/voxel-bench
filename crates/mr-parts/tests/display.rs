//! The program's mapping to a display: the SDR display's curve is the sRGB curve by its
//! definition, white points move nothing on it, and the headroom a display states clips. On an
//! HDR display the white point places full white and light above it has codes of its own, on the
//! curve the standards publish. The white point is the default and the offset the view a picture is
//! made for states.
use mr_core::Element;
use mr_core::compile::Output;
use mr_parts::display::{Curve, Display};

const WHITE: f64 = 203.0;

/// The SDR display is the sRGB one, and white points move none of its codes.
#[test]
fn sdr_is_srgb_whatever_the_white_point() {
    assert_eq!(Display::SDR, Display { curve: Curve::Srgb { bits: 8 }, headroom: 0 });
    for (c, white) in [(0.5, 80.0), (1.0, 1000.0), (2.0, 0.0), (f32::NAN, 203.0)] {
        assert_eq!(Display::SDR.codes::<u8>(white, [c; 3]), Display::SDR.codes::<u8>(WHITE, [c; 3]), "{c} at {white}");
    }
}

/// The sRGB curve by its definition (IEC 61966-2-1), in f64: every 8-bit code over a dense sweep
/// of 0..1 is the definition's, rounded, but where the definition falls within a hair of half a
/// code.
#[test]
fn srgb_is_the_definition() {
    let reference = |l: f64| if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    let display = Display { curve: Curve::Srgb { bits: 8 }, headroom: 0 };
    let n = 1 << 22;
    let mut close = 0;
    for i in 0..=n {
        let l = i as f64 / n as f64;
        let want = reference(l) * 255.0;
        let got = display.code(WHITE, l as f32) as f64;
        if ((want + 0.5).floor() - got).abs() > 0.0 {
            assert!((want.fract() - 0.5).abs() < 1e-4, "{l}: {got} for {want}");
            close += 1;
        }
    }
    assert!(close < 16, "{close} codes off at half a code");
    for (l, code) in [(0.0, 0), (1.0, 255), (0.218, 129), (0.5, 188), (-1.0, 0), (9.0, 255)] {
        assert_eq!(display.code(WHITE, l), code, "{l}");
    }
}

/// The headroom the display states clips, and its codes span it: one bit above white puts white
/// at the code of half the full light (the sRGB curve's 0.7354 of 1023 codes).
#[test]
fn headroom_and_codes() {
    let display = Display { curve: Curve::Srgb { bits: 10 }, headroom: 1 };
    assert_eq!([0.0, 1.0, 2.0, 5.0].map(|c| display.code(WHITE, c)), [0, 752, 1023, 1023]);
}

/// The PQ curve is the published one: the signal of a light, in percent of the full one. No light
/// and 10000 cd/m2 are its ends (Rec. ITU-R BT.2100, SMPTE ST 2084); 100 is 51 % (Rep. ITU-R
/// BT.2390-8, mapping of SDR content into PQ), 203 is 58 % (Rep. ITU-R BT.2408-7, table 1), 1000
/// is 75 % (there, maximum luminance of the primaries), and 17, 57, 140 and 425 are 34, 45, 54
/// and 66 % (there, annex 1). The 58 % signal is code 593 of 10 bits, 2375 of 12 (Rec. ITU-R
/// BT.2111-1, full range). To more digits, 100 cd/m2 is 0.508078421517399 and 400 is
/// 0.652578597563067 (the known answers of the library colour-science); 1 cd/m2 is 0.149946 by
/// the rational constants of ST 2084, worked apart from this code in double precision.
#[test]
fn pq_is_the_published_curve() {
    let display = |bits| Display { curve: Curve::Pq { bits }, headroom: 0 };
    let published = [(0.0, 0), (17.0, 34), (57.0, 45), (100.0, 51), (140.0, 54), (203.0, 58), (425.0, 66), (1000.0, 75), (10_000.0, 100)];
    for (light, percent) in published {
        let signal = f64::from(display(16).code(light, 1.0)) / 65535.0;
        assert_eq!((signal * 100.0).round() as u32, percent, "{light} cd/m2: {signal}");
    }
    for (light, signal) in [(1.0, 0.149_946), (100.0, 0.508_078_421_517_399), (400.0, 0.652_578_597_563_067)] {
        for bits in [10, 12] {
            let full = f64::from((1u32 << bits) - 1);
            assert_eq!(display(bits).code(light, 1.0), (signal * full).round() as u32, "{light} cd/m2 in {bits} bits");
        }
    }
    // The level of 58 %, whole, against the light of 203 cd/m2, which it rounds.
    for (bits, code) in [(10, 593), (12, 2375)] {
        assert!(display(bits).code(203.0, 1.0).abs_diff(code) <= 1 << (bits - 9), "{bits} bits");
    }
    let ends = [0.0, -1.0, f32::NAN, 1.0].map(|c| display(10).code(10_000.0, c));
    assert_eq!(ends, [0, 0, 0, 1023]);
}

/// Two bits of headroom: light of 2 has a code above full white's, that of twice the white
/// point, whatever that is; what is brighter than the display shows clips at its headroom, and
/// a display of none clips at full white.
#[test]
fn light_above_full_white_has_its_code() {
    let pq = Display { curve: Curve::Pq { bits: 10 }, headroom: 2 };
    for (white, codes) in [(WHITE, [594, 669, 746, 746]), (100.0, [520, 592, 668, 668])] {
        assert_eq!([1.0, 2.0, 4.0, 5.0].map(|c| pq.code(white, c)), codes, "white at {white}");
    }
    assert_eq!(pq.code(WHITE, 2.0), pq.code(2.0 * WHITE, 1.0), "the code of 406 cd/m2");
    let none = Display { headroom: 0, ..pq };
    assert_eq!([1.0, 2.0].map(|c| none.code(WHITE, c)), [594; 2]);
}

/// Linear codes are half floats of light, 1.0 at 80 cd/m2, signed: the nearest one, a tie to the
/// even, down to the smallest.
#[test]
fn linear_codes_are_half_floats() {
    let linear = Display { curve: Curve::Linear, headroom: 2 };
    let at = |c| linear.code(80.0, c);
    let known = [(0.0, 0), (-0.0, 0), (1.0, 0x3c00), (-1.0, 0xbc00), (2.0, 0x4000), (5.0, 0x4400), (-5.0, 0xc400), (0.333_333_34, 0x3555), (f32::NAN, 0)];
    for (c, code) in known {
        assert_eq!(at(c), code, "{c}");
    }
    assert_eq!(linear.code(160.0, 1.0), at(2.0));
    // Every half float up to the headroom is its own code, and halfway to the next is the even one.
    let value = |code: u32| {
        let (e, m) = (code >> 10, (code & 0x3ff) as f32);
        if e == 0 { m * 2f32.powi(-24) } else { (1024.0 + m) * 2f32.powi(e as i32 - 25) }
    };
    for code in 0..0x4400 {
        assert_eq!(at(value(code)), code);
        assert_eq!(at((value(code) + value(code + 1)) / 2.0), code + (code & 1), "halfway above {code:#x}");
    }
}

/// An output shown on an HDR display holds the wide codes of its light, and the same output shown
/// or saved without one those of SDR, clipped at full white.
#[test]
fn an_output_is_shown_on_the_display_told() {
    let mut words = vec![];
    for c in [[0.0, 1.0, 2.0], [5.0, 0.5, -1.0]] {
        mr_parts::image::Rgb(c).write(&mut words);
    }
    let ty = "field of colours".into();
    let output = Output { name: "image".into(), ty, parts: vec![], words: words.into(), extent: Some([2, 1]), lives: None, shared: None, instead: None };
    let hdr = Display { curve: Curve::Pq { bits: 10 }, headroom: 2 };
    let shown = mr_parts::seen(&output, None).expect("shown").on::<u16>(&hdr, WHITE);
    assert_eq!((shown.w, shown.h, &shown.rgb[..]), (2, 1, &[[0, 594, 669], [746, hdr.code(WHITE, 0.5) as u16, 0]][..]));
    assert_eq!(mr_parts::show(&output, None).expect("shown").rgb, [[0, 255, 255], [255, 188, 0]]);
}

/// Full white is the default white point and the offset the view states, for a picture made for
/// the view and for one made for a second view of another size; of two views handed in, each
/// picture's is its own view's.
#[test]
fn full_white_is_where_the_view_puts_it() {
    use mr_parts::display::white;
    let lib = mr_parts::library();
    let mut g = mr_testing::structure("spine");
    let image = g.outputs[0].0.clone();
    assert_eq!(white(&g, &lib, &image), WHITE);
    let view = g.inputs.iter().position(|i| i.name == "view").unwrap();
    g.inputs[view].fields.push(("white".into(), 47.0));
    assert_eq!(white(&g, &lib, &image), 250.0);
    let (with, half) = mr_testing::scaled::scaled(&g, 0.5);
    let chained = mr_parts::chain::appended(&half, &with, &[], None, None).unwrap();
    assert_eq!(chained.outputs.len(), 2);
    for (name, _) in &chained.outputs {
        assert_eq!(white(&chained, &with, name), 250.0, "{name}");
    }

    // A second picture, all its nodes again, for a view of its own.
    let mut second = g.inputs[view].clone();
    (second.name, second.fields) = ("again".into(), vec![("white".into(), -23.0)]);
    let nodes: Vec<String> = g.nodes.iter().map(|n| n.id.clone()).collect();
    let anew = |id: &mut String| match id.as_str() {
        "view" => *id = "again".into(),
        n if nodes.iter().any(|m| m == n) => *id += "_again",
        _ => {}
    };
    let mut two = g.clone();
    two.inputs.insert(0, second);
    for mut n in g.nodes.clone() {
        anew(&mut n.id);
        two.nodes.push(n);
    }
    for mut e in g.edges.clone() {
        anew(&mut e.from.node);
        anew(&mut e.to.node);
        two.edges.push(e);
    }
    let mut end = g.outputs[0].1.clone();
    anew(&mut end.node);
    two.outputs.push(("other".into(), end));
    assert_eq!([&image, "other"].map(|n| white(&two, &lib, n)), [250.0, 180.0]);
}
