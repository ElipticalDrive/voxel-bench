//! Stored forms: values as words, their elements, how code of an API names them and how two
//! differ.
use super::*;

/// How code of one API sees an element of a stored form: its type's name there and the
/// declarations it needs (empty for a built-in type).
#[derive(Clone, Copy, Debug)]
pub struct ApiType {
    /// The API the declarations are for.
    pub api: &'static str,
    /// The type's name in code of that API.
    pub name: &'static str,
    /// The declarations that code of it needs of the type (empty: built in).
    pub decls: &'static str,
}

/// A value type with a fixed layout of `WORDS` 32-bit words, and how code of each API that
/// holds words names it.
pub trait Element: Sized + Send + Sync + 'static {
    /// The words of one element.
    const WORDS: usize;
    /// How code of each API that holds words names the type.
    const TYPES: &'static [ApiType];
    /// For a value type of the core (shared by everything): the name under which every API
    /// part holding words declares it itself.
    const SHARED: Option<&'static str> = None;
    /// Called once per element: mark it `#[inline]` in an impl of another crate than its
    /// callers', or every element costs a call (Rust inlines across crates only so).
    fn write(&self, out: &mut Vec<u32>);
    /// As [`Element::write`]: `#[inline]`.
    fn read(words: &[u32]) -> Self;
    /// The type's own measure of how two of its elements differ (see [`Difference`]), stated
    /// with the type; `None`: compared for equality only.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = None;
    /// The numbers the element is given by (named, each one word of its `WORDS`), declared
    /// once with the type: the stored form of every container of it carries them.
    const FIELDS: &'static [Field] = &[];
    /// The category of information an element is, declared once with the type: a container
    /// of it is of that category ([`crate::Category::of`]).
    const CATEGORY: crate::Category;
    /// The form every value of the type a node writes is written in, stated once with the type
    /// (`None`: none): a function of one value and the values of [`Element::FORM_KNOBS`] reaching
    /// the writer (the type's value of one where it does not reach it). It leaves a
    /// value already in the form unchanged. The system applies it to each value written to an
    /// output of the type, fused or not, on every device; no component writes it.
    const FORM: Option<fn(Self, &[f64]) -> Self> = None;
    /// The knobs needing recompilation [`Element::FORM`] reads, in the order it is given them,
    /// each with the type's value of it where it does not reach the writer; every writer of the
    /// type counts as asking them.
    const FORM_KNOBS: &'static [(&'static str, f64)] = &[];
    /// [`Element::FORM`] in code of each API holding text: `fn $form(e: T) -> T { .. }`, its
    /// knobs as `$knob.NAME`, given as the node's own code is.
    const FORM_CODE: &'static [(&'static str, &'static str)] = &[];
}

/// `v` in the form of its type ([`Element::FORM`]), the form's knobs being `knobs`; unchanged
/// for a type stating none.
#[inline]
pub fn formed<T: Element>(v: T, knobs: &[f64]) -> T {
    match T::FORM {
        Some(form) => form(v, knobs),
        None => v,
    }
}

/// A type's form as its stored form carries it ([`Element::FORM`]): the system sees only that
/// there is one, its knobs and its code.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    /// Every element of a value put in the form, in place ([`Element::FORM`]'s knobs given).
    pub apply: fn(&mut Value, &[f64]),
    /// [`Element::FORM_KNOBS`].
    pub knobs: &'static [(&'static str, f64)],
    /// [`Element::FORM_CODE`].
    pub code: &'static [(&'static str, &'static str)],
}

impl Form {
    /// The values of its knobs reaching the node made with `k` (the type's where one does not
    /// reach it), in the order of [`Form::knobs`]; asking them makes the node one a change of
    /// them recompiles.
    pub fn values(&self, k: &crate::Knobs) -> Vec<f64> {
        self.knobs.iter().map(|&(name, none)| k.recompiled(name).unwrap_or(none)).collect()
    }
    /// Its code in `api` (none: it states none there), each `$knob.NAME` replaced by `values`
    /// as [`Form::values`] gives them, written as a number, and `$form` by `name`.
    pub fn code(&self, api: &str, values: &[f64], name: &str) -> Option<String> {
        let mut code = self.code.iter().find(|c| c.0 == api)?.1.replace("$form", name);
        for (&(knob, _), v) in self.knobs.iter().zip(values) {
            code = code.replace(&format!("$knob.{knob}"), &format!("({v:?})"));
        }
        Some(code)
    }
}

/// One way two elements of a type differ, in the type's own measure: a kind the type names
/// (a wrong cell, a component of a vector) and, for a kind counted in steps (rounding steps of a
/// float, see [`crate::math::rounding_steps`]), how many apart. No threshold goes with it:
/// the check reports how many differ in each kind and how far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The kind the type names (a wrong cell, a component of a vector).
    pub kind: &'static str,
    /// For a kind counted in steps, how many rounding steps apart; `None` for other kinds.
    pub steps: Option<u64>,
}

/// A stored type's measure over two elements' words: their differences, empty when equal.
pub type Measure = fn(&[u32], &[u32]) -> Vec<Difference>;

/// The [`Measure`] of an [`Element`] type that states one, for its stored form.
pub fn measure_of<T: Element>() -> Option<Measure> {
    fn words<T: Element>(a: &[u32], b: &[u32]) -> Vec<Difference> {
        T::MEASURE.map_or(vec![], |m| m(&T::read(a), &T::read(b)))
    }
    T::MEASURE.map(|_| words::<T> as Measure)
}

/// A stored type: values as an array of one element of `words` words per index, written once
/// per type (a generic type writes it once for all its parameters). Values cross between
/// devices in this form.
#[derive(Clone, Copy, Debug)]
pub struct Stored {
    /// The words of one element.
    pub words: usize,
    /// The element's type in code of each API that holds words.
    pub types: &'static [ApiType],
    /// For a value type of the core: its name, declared by every API part holding words.
    pub shared: Option<&'static str>,
    /// The words of a value, one element per index, in the stored form.
    pub upload: fn(&Value) -> Vec<u32>,
    /// The value from its stored form; `reuse`, when given, is an earlier value of the same
    /// port that nothing else holds, whose memory it may fill instead of allocating.
    pub download: fn(words: &[u32], reuse: Option<Value>) -> Value,
    /// The type's own measure of difference between two elements; `None`: compared for
    /// equality only.
    pub measure: Option<Measure>,
    /// The numbers one element holds, each one word of it ([`Field`]; for an element type, its
    /// [`Element::FIELDS`]): what a value of one element is given by in text, and what the
    /// program outside names in a value; empty: none (given only whole, as words).
    pub fields: &'static [Field],
    /// The knobs an input node of the type holds besides its value ([`InputKnob`]); empty: none.
    pub input_knobs: &'static [InputKnob],
    /// The form each value written to a port of the type is put in ([`Form`]); `None`: none.
    pub form: Option<Form>,
}

/// A knob of an input node of a stored type, stated once by the type (`input NAME : TYPE
/// KNOB=V`): no part of the value the node hands in. A knob that does not recompile is read only
/// by the node's code outside the graph, never received by the graph's nodes: at a value other
/// than its default the node hands on every value it is given as `apply` makes it, its value in
/// the graph text and those its caller sets alike; at its default, as given. A knob that
/// recompiles ([`InputKnob::recompiles`]) changes no value: its value is known when the graph
/// is compiled to every node its value reaches ([`crate::Knobs::recompiled`]).
#[derive(Clone, Copy, Debug)]
pub struct InputKnob {
    /// The knob's name.
    pub name: &'static str,
    /// Its value where nothing is said.
    pub default: f64,
    /// What it does, in one sentence (the knob's hint).
    pub doc: &'static str,
    /// Makes one element in its stored form what the node hands on at the values `knobs` of
    /// every knob of its node (each by name), in place; one already so made is unchanged. It runs
    /// when any of them is off its default, so it reads its own value to know whether to act.
    pub apply: fn(element: &mut [u32], knobs: &[(&str, f64)]),
    /// The member it acts on, by its path (`PART.SUB`), for a knob a type of members states
    /// ([`crate::Parts::input_knobs`]): `apply` is given that member's elements. Empty: the
    /// type's own elements.
    pub member: &'static str,
    /// Whether it is a knob needing recompilation: its value reaches, at compile time, every
    /// node fed the value through the edges of its type, and a change of it is complete only
    /// once every node whose code asked it is compiled again ([`crate::Program::incomplete`]).
    pub recompiles: bool,
    /// Its largest value: a value above it is refused when the graph is compiled, naming the
    /// knob, not taken as another (`f64::INFINITY`: no limit).
    pub most: f64,
}

impl InputKnob {
    /// Its value in the checks (the guards' graphs and the known answers), wherever they leave
    /// it unsaid: its largest where it has one, else its default. So a check's code is made
    /// with the least a knob trading range takes away.
    pub fn checked(&self) -> f64 {
        if self.most.is_finite() { self.most } else { self.default }
    }
}

impl PartialEq for InputKnob {
    /// The same knob: all but `apply`, which a name and a member tell apart.
    fn eq(&self, o: &InputKnob) -> bool {
        (self.name, self.default, self.doc, self.member, self.recompiles, self.most) == (o.name, o.default, o.doc, o.member, o.recompiles, o.most)
    }
}

/// One number of a stored type's element, named for text (an input node's value given in the
/// graph or by its caller): the word it is, and how the number is written there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// The number's name in text.
    pub name: &'static str,
    /// Which word of the element holds it.
    pub word: usize,
    /// How it is written in text.
    pub number: Number,
}

/// How a number given in text is written as one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// The bits of an `f32`.
    F32,
    /// A whole number from 0.
    U32,
    /// A whole number, two's complement.
    I32,
}

impl Field {
    /// `value` as this field's word, or why it cannot be one.
    pub fn word_of(&self, value: f64) -> Result<u32, String> {
        let whole = |lo: f64, hi: f64| {
            if value.fract() == 0.0 && (lo..=hi).contains(&value) {
                Ok(())
            } else {
                Err(format!("field `{}`: {value} is not a whole number in {lo}..={hi}", self.name))
            }
        };
        match self.number {
            Number::F32 => Ok((value as f32).to_bits()),
            Number::U32 => whole(0.0, u32::MAX as f64).map(|_| value as u32),
            Number::I32 => whole(i32::MIN as f64, i32::MAX as f64).map(|_| value as i32 as u32),
        }
    }
}

impl Stored {
    /// The stored form of `words` words per element, crossing by `upload` and `download`,
    /// stating nothing else: no type in any API's code, no shared name, compared by equality
    /// only, no fields (`..Stored::new(words, upload, download)`).
    pub fn new(
        words: usize,
        upload: fn(&Value) -> Vec<u32>,
        download: fn(&[u32], Option<Value>) -> Value,
    ) -> Stored {
        Stored { words, types: &[], shared: None, upload, download, measure: None, fields: &[], input_knobs: &[], form: None }
    }
    /// How code of `api` sees an element.
    pub fn element(&self, api: &'static str) -> Option<ApiType> {
        let shared = self.shared.map(|name| ApiType {
            api,
            name,
            decls: "",
        });
        self.types.iter().find(|t| t.api == api).copied().or(shared)
    }
}
