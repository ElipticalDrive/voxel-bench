//! A screen field: one value per pixel of the frame. One generic type: each value type makes a
//! distinct edge type (`Field<Rgb>` and `Field<u32>` never bind to each other), and what is
//! written here is written once for all of them.
use std::sync::Arc;

use mr_core::{Image, Rgb, Screen, observer};

#[derive(Clone, Debug, PartialEq)]
pub struct Field<T> {
    pub screen: Screen,
    /// Row by row from the top left.
    pub values: Vec<T>,
}

impl<T> Field<T> {
    /// Fills a field by calling `f` for every pixel.
    pub fn from_fn(screen: Screen, mut f: impl FnMut([u32; 2]) -> T) -> Field<T> {
        let mut values = Vec::with_capacity(screen.pixels());
        for y in 0..screen.h {
            for x in 0..screen.w {
                values.push(f([x, y]));
            }
        }
        Field { screen, values }
    }
}

/// What a field edge of value type `T` carries.
pub type Value<T> = Arc<Field<T>>;

fn to_image(f: &Value<Rgb>) -> Image {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Image { w: f.screen.w, h: f.screen.h, rgb: f.values.iter().map(|c| [byte(c[0]), byte(c[1]), byte(c[2])]).collect() }
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![observer!(Value<Rgb>, to_image)]
}
