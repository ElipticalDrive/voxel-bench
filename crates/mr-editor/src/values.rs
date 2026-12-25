//! A value a program gives, as what a tile shows: the picture its type's observer makes of it,
//! one field of its elements through a colour ramp (or as categories), or a table of its
//! elements; and the element at a pixel. What an element holds is what its type declares.
use mr_core::{Field, Number, Stored, compile::Output};
use mr_parts::image::Image;

/// A whole-number field with at most this many values in a frame is shown as categories.
const CATEGORIES: usize = 12;
/// Above the ramp's largest value, below 0, and no finite number.
pub const OVER: [u8; 3] = [255; 3];
pub const BELOW: [u8; 3] = [0; 3];
pub const NOT_FINITE: [u8; 3] = [255, 0, 255];

/// A number as it is written wherever values are listed.
pub fn number(v: f64) -> String {
    format!("{v}")
}

/// How a value is shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Image,
    Field(String),
    Table,
}

impl std::fmt::Display for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Look::Image => write!(f, "image"),
            Look::Field(name) => write!(f, "by {name}"),
            Look::Table => write!(f, "table"),
        }
    }
}

impl Look {
    /// The first word of each look in a script with what it is.
    pub const WORDS: [(&str, &str); 3] = [
        ("image", "a picture, one element a pixel"),
        ("by", "by FIELD: a ramp of one field of each element"),
        ("table", "the elements' fields as rows"),
    ];

    /// Reads its text form.
    pub fn parse(words: &[&str]) -> Result<Look, String> {
        match words {
            ["image"] => Ok(Look::Image),
            ["by", name] => Ok(Look::Field(name.to_string())),
            ["table"] => Ok(Look::Table),
            _ => Err(format!("`{}` is not {}", words.join(" "), Look::WORDS.map(|w| w.0).join(", "))),
        }
    }
}

/// One number of a type's elements.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub word: usize,
    pub number: Number,
}

impl From<&Field> for Column {
    fn from(f: &Field) -> Column {
        Column { name: f.name.into(), word: f.word, number: f.number }
    }
}

/// What elements of `stored` hold: the fields declared, or each word both as a whole number
/// and as a float.
pub fn columns(stored: &Stored) -> Vec<Column> {
    if !stored.fields.is_empty() {
        return stored.fields.iter().map(Column::from).collect();
    }
    let word = |word| [("u32", Number::U32), ("f32", Number::F32)].map(|(n, number)| Column { name: format!("word{word}:{n}"), word, number });
    (0..stored.words).flat_map(word).collect()
}

impl Column {
    /// Its value in `element`.
    pub fn of(&self, element: &[u32]) -> f64 {
        let word = element[self.word];
        match self.number {
            Number::F32 => f32::from_bits(word) as f64,
            Number::U32 => word as f64,
            Number::I32 => word as i32 as f64,
        }
    }

    /// `v`, one of its values, in as many digits as tell it from its others.
    pub fn said(&self, v: f64) -> String {
        match self.number {
            Number::F32 => {
                let v = v as f32;
                match v.abs() {
                    a if a != 0.0 && a.is_finite() && !(1e-4..1e7).contains(&a) => format!("{v:e}"),
                    _ => format!("{v}"),
                }
            }
            _ => format!("{v}"),
        }
    }
}

/// How many words `output` holds, in shared memory where it came without them.
fn length(output: &Output) -> usize {
    output.shared.as_ref().map_or(output.words.len(), |s| s.words)
}

/// How many elements `output` holds.
pub fn count(output: &Output, stored: &Stored) -> usize {
    length(output) / stored.words.max(1)
}

/// The element at index `i`.
pub fn element<'a>(output: &'a Output, stored: &Stored, i: usize) -> Option<&'a [u32]> {
    let at = i.checked_mul(stored.words)?;
    output.words.get(at..at.checked_add(stored.words)?)
}

/// The grid `output` was written over, if it holds an element for each place of it.
pub fn grid(output: &Output, stored: &Stored) -> Option<[u32; 2]> {
    output.extent.filter(|[w, h]| *w as usize * *h as usize * stored.words == length(output))
}

/// The element at `[x, y]` of its grid.
pub fn at<'a>(output: &'a Output, stored: &Stored, [x, y]: [u32; 2]) -> Option<&'a [u32]> {
    let [w, h] = grid(output, stored)?;
    (x < w && y < h).then(|| element(output, stored, y as usize * w as usize + x as usize))?
}

/// The colours of a field's values.
#[derive(Clone, Debug, PartialEq)]
pub enum Legend {
    /// The ramp from 0 to `max` (`auto`: found from the values), and which values beside it the
    /// frame has.
    Ramp { max: f64, auto: bool, over: bool, below: bool, not_finite: bool },
    /// Each value the frame has, in rising order.
    Categories(Vec<(f64, [u8; 3])>),
}

impl Legend {
    pub fn colour(&self, v: f64) -> [u8; 3] {
        match self {
            Legend::Categories(all) => all.iter().find(|c| c.0 == v).map_or(NOT_FINITE, |c| c.1),
            _ if !v.is_finite() => NOT_FINITE,
            Legend::Ramp { .. } if v < 0.0 => BELOW,
            Legend::Ramp { max, .. } if v > *max => OVER,
            Legend::Ramp { max, .. } => ramp((v / max) as f32),
        }
    }
}

/// The colours of categories.
const DISTINCT: [[u8; 3]; CATEGORIES] = [
    [58, 64, 82],
    [78, 157, 255],
    [255, 159, 28],
    [64, 200, 110],
    [232, 72, 85],
    [174, 115, 255],
    [255, 221, 87],
    [38, 208, 206],
    [255, 130, 190],
    [166, 116, 68],
    [190, 235, 130],
    [200, 205, 215],
];

/// `values` (rising) each with a colour: the one its number has, where no smaller one took it.
fn categories(values: &[f64]) -> Legend {
    let mut free = [true; CATEGORIES];
    let mut take = |v: f64| {
        let own = v.rem_euclid(CATEGORIES as f64) as usize;
        let k = (0..CATEGORIES).map(|k| (own + k) % CATEGORIES).find(|k| free[*k]).expect("no more values than colours");
        free[k] = false;
        DISTINCT[k]
    };
    Legend::Categories(values.iter().map(|v| (*v, take(*v))).collect())
}

/// The ramp: Turbo (the polynomial fit by Anton Mikhailov, Google 2019), `t` in 0..1.
pub fn ramp(t: f32) -> [u8; 3] {
    const R: [f32; 6] = [0.135_721_38, 4.615_392_6, -42.660_32, 132.131_08, -152.942_4, 59.286_38];
    const G: [f32; 6] = [0.091_402_61, 2.194_188_4, 4.842_966_6, -14.185_033, 4.277_298_6, 2.829_566];
    const B: [f32; 6] = [0.106_673_3, 12.641_946, -60.582_05, 110.362_77, -89.903_11, 27.348_25];
    let x = t.clamp(0.0, 1.0);
    [R, G, B].map(|k| (k.iter().rev().fold(0.0, |sum, k| sum * x + k).clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The distinct values, rising, if there are few.
fn few(values: &[f64]) -> Option<Vec<f64>> {
    let mut out: Vec<f64> = vec![];
    let mut last = None;
    for v in values {
        if last == Some(*v) {
            continue;
        }
        last = Some(*v);
        if let Err(at) = out.binary_search_by(|o| o.total_cmp(v)) {
            if out.len() == CATEGORIES {
                return None;
            }
            out.insert(at, *v);
        }
    }
    Some(out)
}

/// The largest value of the ramp found from `values`: the 99th percentile of the finite ones
/// (the largest where that is not above 0; 1 where none is).
fn auto(values: &[f64]) -> f64 {
    let mut finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return 1.0;
    }
    let nth = (finite.len() as f64 * 0.99).ceil() as usize - 1;
    let max = *finite.select_nth_unstable_by(nth, f64::total_cmp).1;
    let largest = || finite.iter().copied().fold(0.0, f64::max);
    [max, largest()].into_iter().find(|m| *m > 0.0).unwrap_or(1.0)
}

/// Field `column` of `output`'s elements over their grid, in colours: up to `max` (`None`: as
/// found; a whole-number field with few values is then shown as categories).
pub fn coloured(output: &Output, stored: &Stored, column: &Column, max: Option<f64>) -> Result<(Image, Legend), String> {
    let [w, h] = grid(output, stored).ok_or("it was written over no grid: its elements are in the table")?;
    let values: Vec<f64> = output.words.chunks_exact(stored.words.max(1)).map(|e| column.of(e)).collect();
    let few = if max.is_none() && column.number != Number::F32 { few(&values) } else { None };
    let legend = few.map_or_else(
        || {
            let top = max.unwrap_or_else(|| auto(&values));
            let any = |is: &dyn Fn(f64) -> bool| values.iter().any(|v| is(*v));
            Legend::Ramp { max: top, auto: max.is_none(), over: any(&|v| v.is_finite() && v > top), below: any(&|v| v.is_finite() && v < 0.0), not_finite: any(&|v| !v.is_finite()) }
        },
        |few| categories(&few),
    );
    let image = Image { w, h, rgb: values.iter().map(|v| legend.colour(*v)).collect() };
    Ok((image, legend))
}

/// What a tile shows of a value.
#[derive(Clone, Debug)]
pub enum Shown {
    Image(Image),
    Field { image: Image, column: Column, legend: Legend },
    Table,
}

/// How `output` is shown where nothing is chosen; `image`: an observer shows its type.
pub fn usual(output: &Output, stored: &Stored, image: bool) -> Look {
    match columns(stored).first() {
        _ if image => Look::Image,
        Some(c) if grid(output, stored).is_some() => Look::Field(c.name.clone()),
        _ => Look::Table,
    }
}

/// `output` as `look` says (`max`: as in [`coloured`]), or why it cannot be; `extent`: the grid
/// where its writer stated none, for an observer.
pub fn show(output: &Output, stored: &Stored, look: &Look, max: Option<f64>, extent: Option<[u32; 2]>) -> Result<Shown, String> {
    let shown = match look {
        Look::Table => return Ok(Shown::Table),
        Look::Image => Shown::Image(mr_parts::show(output, extent).ok_or_else(|| format!("no observer of {} shows it (or it was written over no grid)", output.ty))?),
        Look::Field(name) => {
            let columns = columns(stored);
            let column = columns.into_iter().find(|c| c.name == *name).ok_or_else(|| format!("{} has no field `{name}`", output.ty))?;
            let (image, legend) = coloured(output, stored, &column, max)?;
            Shown::Field { image, column, legend }
        }
    };
    let (Shown::Image(Image { w, h, .. }) | Shown::Field { image: Image { w, h, .. }, .. }) = &shown else { return Ok(shown) };
    match *w == 0 || *h == 0 {
        true => Err(format!("nothing on a grid of {w} x {h}")),
        false => Ok(shown),
    }
}
