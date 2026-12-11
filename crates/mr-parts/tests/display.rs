//! The program's mapping to a display: the SDR display's curve is the sRGB curve by its
//! definition, white points move nothing on it, and the headroom a display states clips.
use mr_parts::display::{Curve, Display};

const WHITE: f64 = 203.0;

/// The SDR display is the sRGB one, and white points move none of its codes.
#[test]
fn sdr_is_srgb_whatever_the_white_point() {
    assert_eq!(Display::SDR, Display { curve: Curve::Srgb, headroom: 0, bits: 8 });
    for (c, white) in [(0.5, 80.0), (1.0, 1000.0), (2.0, 0.0), (f32::NAN, 203.0)] {
        assert_eq!(Display::SDR.rgb8(white, [c; 3]), Display::SDR.rgb8(WHITE, [c; 3]), "{c} at {white}");
    }
}

/// The sRGB curve by its definition (IEC 61966-2-1), in f64: every 8-bit code over a dense sweep
/// of 0..1 is the definition's, rounded, but where the definition falls within a hair of half a
/// code.
#[test]
fn srgb_is_the_definition() {
    let reference = |l: f64| if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    let display = Display { curve: Curve::Srgb, headroom: 0, bits: 8 };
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
    let display = Display { curve: Curve::Srgb, headroom: 1, bits: 10 };
    assert_eq!([0.0, 1.0, 2.0, 5.0].map(|c| display.code(WHITE, c)), [0, 752, 1023, 1023]);
}
