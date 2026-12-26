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
    /// Whether every value of the type a node writes is written in a form, stated once with
    /// the type, naming no API (`None`: none): the knobs needing recompilation the form reads,
    /// in the order it is given them, each with the type's value of it where it does not reach
    /// the writer. The form's code for each API stands in that API's extension
    /// ([`crate::ApiDecl::forms`]), under the name the API knows the type by
    /// ([`Element::SHARED`]); it leaves a value already in the form unchanged. The system applies
    /// it to each value written to an output of the type, fused or not, on every device; no
    /// component writes it, and every writer of the type counts as asking its knobs.
    const FORM: Option<&'static [(&'static str, f64)]> = None;
    /// Why the form cannot be made at the values of its knobs given (in [`Element::FORM`]'s
    /// order), naming the knob, if it cannot: refused at each writer of the type when the
    /// structure is compiled, not taken as another form. By default it can at any.
    const FORM_LACKS: fn(&[f64]) -> Option<String> = |_| None;
    /// The most rounding steps, in the type's own measure ([`Element::MEASURE`]), a writer of the
    /// type may state it loses ([`crate::Loss::Rounding`]) at the values of the form's knobs given
    /// (in [`Element::FORM`]'s order): one stating more on a device it runs on is refused when the
    /// structure is compiled. `None`, by default: any.
    const FORM_LEAVES: fn(&[f64]) -> Option<u64> = |_| None;
    /// How values of the type landing on one index of a scatter combine, stated once with the
    /// type, naming no API (`None`: it states none): what a scatter combined as its element's
    /// type states ([`crate::Combine::Stated`]) does. The combine's code for each API stands in
    /// that API's extension ([`crate::ApiDecl::combines`]), under the combine's name.
    const COMBINE: Option<Combining> = None;
    /// The generators of a type holding values of it as its elements, where that type is the
    /// same for every element and so states them through its element, by name, its reference
    /// generator first ([`crate::Port::generators`](field@crate::Port::generators)); none by default.
    const GENERATORS: &'static [&'static str] = &[];
}

/// A combine stated by an element's type ([`Element::COMBINE`]): what the system sees of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combining {
    /// The name the APIs' extensions state its code under ([`crate::ApiDecl::combines`]).
    pub name: &'static str,
    /// Whether the order the values land in changes the result (an associative combine that
    /// does not commute): those of one call land in the order written, the rounds' in the order
    /// run. Where no order is kept, one that does is refused.
    pub ordered: bool,
    /// Whether it works word by word: [`Combining::name`] names a combine of one word, and two
    /// elements combine as each word of the earlier with the same word of the later by it. An
    /// API then lands an element of any number of words with its code of that one-word combine;
    /// otherwise the name's code is of the whole element.
    pub each_word: bool,
    /// The words of the element an index nothing lands on holds: combined with any value, that
    /// value.
    pub empty: &'static [u32],
}

/// An API's code of a combine ([`Combining`]), in the API's extension.
#[derive(Clone, Copy, Debug)]
pub enum CombineCode {
    /// Text, in the API's own terms.
    Text(&'static str),
    /// A function combining into one element's words (the earlier value) another's (the later).
    Native(NativeCombine),
}

/// A native combine's code: combines into one element's words (the earlier value) another's
/// (the later one landing on the same index).
pub type NativeCombine = fn(&mut [u32], &[u32]);

impl Combining {
    /// The code of it in `combines` (an API's extension, [`crate::ApiDecl::combines`]), if
    /// stated.
    pub fn in_api(&self, combines: &[(&'static str, CombineCode)]) -> Option<CombineCode> {
        combines.iter().find(|c| c.0 == self.name).map(|c| c.1)
    }
}

/// An API's code of the form of a type ([`Element::FORM`]), in the API's extension.
#[derive(Clone, Copy, Debug)]
pub enum FormCode {
    /// Text: `fn $form(e: T) -> T { .. }`, its knobs as `$knob.NAME` ([`Form::code`]).
    Text(&'static str),
    /// A function putting one element (the `&mut` of it) in the form, the knobs' values given.
    Native(NativeForm),
}

/// A native form's code: puts one element (the `&mut` of it) in the form, the knobs' values given.
pub type NativeForm = fn(&mut dyn std::any::Any, &[f64]);

/// A type's form as its stored form carries it ([`Element::FORM`]): the system sees only that
/// there is one, the name APIs know the type by, and its knobs.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    /// The name the APIs' extensions state the form's code under.
    pub name: &'static str,
    /// Every element of a value put in the form, in place, by an API's native code of it
    /// ([`FormCode::Native`]), the knobs' values given.
    pub apply: fn(&mut Value, &[f64], NativeForm),
    /// [`Element::FORM`]'s knobs.
    pub knobs: &'static [(&'static str, f64)],
    /// [`Element::FORM_LACKS`].
    pub lacks: fn(&[f64]) -> Option<String>,
    /// [`Element::FORM_LEAVES`].
    pub leaves: fn(&[f64]) -> Option<u64>,
}

impl Form {
    /// The values of its knobs reaching the node made with `k` (the type's where one does not
    /// reach it), in the order of [`Form::knobs`]; asking them makes the node one a change of
    /// them recompiles.
    pub fn values(&self, k: &crate::Knobs) -> Vec<f64> {
        self.knobs.iter().map(|&(name, none)| k.recompiled(name).unwrap_or(none)).collect()
    }
    /// Why a writer stating `loss`, run on `devices`, loses more than the form leaves it at
    /// `values` ([`Form::values`]), if so, the node departing from its defaults by `departs`. One
    /// lossy by design states no rounding, so nothing is held against it.
    pub(crate) fn loses(&self, values: &[f64], loss: crate::Loss, departs: &[crate::Departs], devices: &[&str]) -> Option<String> {
        let most = (self.leaves)(values)?;
        let (device, lost) = devices.iter().map(|d| (d, loss.rounding_on(d, departs))).find(|(_, lost)| *lost > most)?;
        let asked: Vec<String> = self.knobs.iter().zip(values).map(|((name, _), v)| format!("`{name}` {v}")).collect();
        let asked = asked.join(", ");
        Some(format!("it states a loss of {lost} rounding steps on `{device}`, where its form ({asked}) leaves at most {most}"))
    }
    /// The code of it in `forms` (an API's extension, [`crate::ApiDecl::forms`]), if stated.
    pub fn in_api(&self, forms: &[(&'static str, FormCode)]) -> Option<FormCode> {
        forms.iter().find(|f| f.0 == self.name).map(|f| f.1)
    }
    /// `text`, a form's code as text ([`FormCode::Text`]), each `$knob.NAME` replaced by
    /// `values` as [`Form::values`] gives them, written as a number, and `$form` by `name`.
    pub fn code(&self, text: &str, values: &[f64], name: &str) -> String {
        let mut code = text.replace("$form", name);
        for (&(knob, _), v) in self.knobs.iter().zip(values) {
            code = code.replace(&format!("$knob.{knob}"), &format!("({v:?})"));
        }
        code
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

/// A stored type's measure over two elements' words: their differences, empty when equal; `held`
/// the parts they hold ([`Stored::held`]).
pub type Measure = fn(&[u32], &[u32], held: u32) -> Vec<Difference>;

/// The [`Measure`] of an [`Element`] type that states one, for its stored form.
pub fn measure_of<T: Element>() -> Option<Measure> {
    fn words<T: Element>(a: &[u32], b: &[u32], _: u32) -> Vec<Difference> {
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
    /// port that nothing else holds, whose memory it may fill instead of allocating; `held` the
    /// parts its elements hold ([`Stored::held`]).
    pub download: fn(words: &[u32], reuse: Option<Value>, held: u32) -> Value,
    /// For a type stating parts given on demand ([`crate::Parts`]): the bits of those its
    /// elements hold, handed to `download` and `measure`, so one stored form serves every set of
    /// them; 0 for any other type.
    pub held: u32,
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
    /// How values of the type landing on one index of a scatter combine where it says
    /// ([`Element::COMBINE`]); `None`: the type states none.
    pub combine: Option<Combining>,
}

/// How an [`InputKnob`] makes one element, the `at`th the node hands on, at its node's knobs.
pub type Apply = fn(element: &mut [u32], at: usize, knobs: &[(&str, f64)]);

/// A knob of an input node of a stored type, stated once by the type (given as
/// a field is): no part of the value the node hands in. A knob that does not recompile is read only
/// by the node's code outside the structure, never received by the structure's nodes: at a value
/// other than its default the node hands on every value it is given as `apply` makes it, its value
/// in the structure and those its caller sets alike; at its default, as given. A knob that
/// recompiles ([`InputKnob::recompiles`]) changes no value: its value is known when the structure
/// is compiled to every node its value reaches ([`crate::Knobs::recompiled`]).
#[derive(Clone, Copy, Debug)]
pub struct InputKnob {
    /// The knob as any other is declared: its value where nothing is said is its default, its
    /// doc one sentence (the knob's hint).
    pub knob: crate::KnobDecl,
    /// Makes one element in its stored form, the `at`th of those the node hands on (0 the
    /// first), what the node hands on at the values `knobs` of every knob of its node (each by
    /// name), in place; one already so made is unchanged. It runs when any of them is off its
    /// default, so it reads its own value to know whether to act.
    pub apply: Apply,
    /// The member it acts on, by its path (`PART.SUB`), for a knob a type of members states
    /// ([`crate::Parts::input_knobs`]): `apply` is given that member's elements. Empty: the
    /// type's own elements.
    pub member: &'static str,
    /// Whether it is a knob needing recompilation: its value reaches, at compile time, every
    /// node fed the value through the edges of its type, and a change of it is complete only
    /// once every node whose code asked it is compiled again ([`crate::Program::incomplete`]).
    pub recompiles: bool,
    /// Whether a higher value lets more of the values through (the light above white, the faint
    /// lights), so that the checks, leaving it unsaid, are made at its range's high end
    /// ([`InputKnob::checked`]).
    pub widens: bool,
}

impl InputKnob {
    /// Its value in the checks (the guards' structures and the known answers), wherever they leave
    /// it unsaid: its range's high end where it widens what passes, else its default. So a
    /// check's code is made with the least a knob trading range takes away.
    pub fn checked(&self) -> f64 {
        self.knob.range.filter(|_| self.widens).map_or(self.knob.default_value(), |(_, high)| high)
    }
}

impl PartialEq for InputKnob {
    /// The same knob: all but `apply`, which a name and a member tell apart.
    fn eq(&self, o: &InputKnob) -> bool {
        (self.knob, self.member, self.recompiles, self.widens) == (o.knob, o.member, o.recompiles, o.widens)
    }
}

/// One number of a stored type's element, named for text (an input node's value given in the
/// structure or by its caller): the word it is, and how the number is written there.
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
        download: fn(&[u32], Option<Value>, u32) -> Value,
    ) -> Stored {
        Stored { words, types: &[], shared: None, upload, download, held: 0, measure: None, fields: &[], input_knobs: &[], form: None, combine: None }
    }
    /// `words`, whole elements of this form, in the form `to` of the same type holding fewer
    /// parts: each element's words those of the fields `to` names, taken from this form's of
    /// those names; `None` where either names no field for a word of `to`.
    pub(crate) fn narrowed(&self, to: &Stored, words: &[u32]) -> Option<Vec<u32>> {
        let word = |f: &Field| self.fields.iter().find(|g| g.name == f.name).map(|g| g.word);
        let at: Vec<usize> = to.fields.iter().map(word).collect::<Option<_>>()?;
        (at.len() == to.words).then(|| words.chunks(self.words).flat_map(|e| at.iter().map(|&w| e[w])).collect())
    }
    /// The value `v` of this form as one of the form `to` of the same type, whose elements may hold
    /// fewer parts; none where it holds the same.
    pub(crate) fn handed_as(&self, to: &Stored, v: &Value) -> Option<Value> {
        (self.held != to.held).then(|| {
            let words = self.narrowed(to, &(self.upload)(v));
            let words = words.expect("a type whose values hold parts names the fields of its elements, to be handed on without some");
            (to.download)(&words, None, to.held)
        })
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
