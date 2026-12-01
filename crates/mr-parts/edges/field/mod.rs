//! A screen field: one value per pixel of the frame. One generic type: each value type makes a
//! distinct edge type (`Field<Rgb>` and `Field<u32>` never bind to each other), and what is
//! written here is written once for all of them.
use std::sync::Arc;

use mr_core::{Element, Image, Port, Rgb, Screen, Stored, observer};

#[derive(Clone, Debug, PartialEq)]
pub struct Field<T> {
    pub screen: Screen,
    /// Row by row from the top left.
    pub values: Vec<T>,
}

impl<T> Field<T> {
    /// What a screen function writes over `rows` (first, one past the last; see `Io::rows`):
    /// `f` called for every pixel of those rows. Its values are those rows' only; the system
    /// joins the shares of a split node into the whole frame.
    pub fn from_fn(screen: Screen, rows: [u32; 2], mut f: impl FnMut([u32; 2]) -> T) -> Field<T> {
        let mut values = Vec::with_capacity(screen.w as usize * (rows[1] - rows[0]) as usize);
        for y in rows[0]..rows[1] {
            for x in 0..screen.w {
                values.push(f([x, y]));
            }
        }
        Field { screen, values }
    }
    /// The values of `rows` of a whole frame's field.
    pub fn rows(&self, rows: [u32; 2]) -> &[T] {
        let w = self.screen.w as usize;
        &self.values[rows[0] as usize * w..rows[1] as usize * w]
    }
}

/// What a field edge of value type `T` carries.
pub type Value<T> = Arc<Field<T>>;

/// A port carrying fields of `T`; stored, an array of `T`'s element, row by row; a grid of one
/// element per pixel for a scatter. Scalar code
/// built together reads it with [`at`] and writes it with [`collect`].
pub fn port<T: Element>(name: &'static str) -> Port {
    Port::of::<Value<T>>(name).code("scalar", concat!(module_path!(), "::{at, collect}")).stored(Stored {
        words: T::WORDS,
        types: T::TYPES,
        shared: T::SHARED,
        upload: upload::<T>,
        download: download::<T>,
        grid: Some(|s| s.w as usize * s.h as usize),
        measure: mr_core::measure_of::<T>(),
        fields: &[],
    })
}

/// The value at pixel `px` of a whole frame's field.
#[inline]
pub fn at<T>(v: &Value<T>, px: [u32; 2]) -> &T {
    &v.values[px[1] as usize * v.screen.w as usize + px[0] as usize]
}

/// What a screen function writes over `rows`, its value at each pixel given by `f`.
#[inline]
pub fn collect<T>(screen: Screen, rows: [u32; 2], f: impl FnMut([u32; 2]) -> T) -> Value<T> {
    Arc::new(Field::from_fn(screen, rows, f))
}

fn upload<T: Element>(v: &mr_core::Value) -> Vec<u32> {
    let f = v.downcast_ref::<Value<T>>().expect("a field of its type");
    let mut out = Vec::with_capacity(f.values.len() * T::WORDS);
    f.values.iter().for_each(|e| e.write(&mut out));
    out
}

fn download<T: Element>(words: &[u32], screen: Screen, reuse: Option<mr_core::Value>) -> mr_core::Value {
    let values = words.chunks_exact(T::WORDS).map(T::read);
    if let Some(mut old) = reuse
        && let Some(f) = old.downcast_mut::<Value<T>>().and_then(Arc::get_mut)
    {
        f.screen = screen;
        f.values.clear();
        f.values.extend(values);
        return old;
    }
    Box::new(Arc::new(Field { screen, values: values.collect() }) as Value<T>)
}

fn to_image(f: &Value<Rgb>) -> Image {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Image { w: f.screen.w, h: f.screen.h, rgb: f.values.iter().map(|c| [byte(c[0]), byte(c[1]), byte(c[2])]).collect() }
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![observer!(Value<Rgb>, to_image)]
}
