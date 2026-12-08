//! Known answers, derived by hand at exposure 1. 0.5 0.25 0.125: the smallest channel 0.125 is
//! past 0.08, so the offset is 0.04; the peak 0.46 is below 0.76: 0.46 0.21 0.085. A grey
//! 0.0625: the offset 0.0625 - 6.25 / 256 leaves 6.25 / 256 = 0.0244140625 in each channel.
//! A grey 1000: offset 0.04, peak 999.96, new peak 1 - 0.0576 / 999.44; scaled to it every
//! channel is the new peak, and mixing a grey with itself leaves it. Black and a negative
//! colour: black. In f32 each channel less the offset is one rounding (0.25 - 0.04 one step
//! above 0.21 read as f32); the bright grey's new peak worked in f32 step by step is the f64
//! value rounded once.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, toned: Vec<impl Into<Rgb>>,
) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let toned: Vec<Rgb> = toned.into_iter().map(Into::into).collect();
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, toned)
}

pub fn answers() -> Vec<Known> {
    let bright = (1.0 - 0.0576 / 999.44_f64) as f32;
    let low = [0.5_f32 - 0.04, 0.25_f32 - 0.04, 0.125_f32 - 0.04];
    vec![
        case(
            "below the compression, a dark grey, a bright grey, black, negative",
            2,
            2,
            vec![[0.5, 0.25, 0.125], [0.0625; 3], [1000.0; 3], [-1.0, 0.0, -0.5]],
            vec![low, [25.0 / 1024.0; 3], [bright; 3], [0.0; 3]],
        ),
        case("one pixel", 1, 1, vec![[0.0; 3]], vec![[0.0; 3]]),
    ]
}
