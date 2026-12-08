//! The optional functions of an edge type and how a reader's code is chosen by what its input
//! offers.
#[cfg(doc)]
use super::*;

/// A function of an edge type that only makes a structure faster (is this whole cube
/// empty?): optional, stated by the type with a default that is always right. A provider
/// offers it or not ([`Port::offers`]); a reader's code is chosen at compile time from what its
/// input offers ([`Use`]), never by a branch while running.
#[derive(Clone, Copy, Debug)]
pub struct TypeFn {
    /// The function's name, as providers write it and readers call it.
    pub name: &'static str,
    /// Per API whose code is text, the type's default in place of a provider's own: a
    /// function written as the provider's (`$self.PORT.NAME`, `PORT` standing for the port's
    /// name). For a native API the default is the type's own code (a trait's default method).
    pub default: &'static [(&'static str, &'static str)],
    /// Per API, the adapter: code giving the function from the type's other functions, which
    /// works for every provider but slower; given to a reader that requires the function
    /// where its provider lacks it. Text as for `default`; for a native API the entry names
    /// the type's own code (the reader's node object calls it). Empty: none, and a reader
    /// requiring it is refused with a provider lacking it.
    pub adapter: &'static [(&'static str, &'static str)],
}

impl TypeFn {
    /// An optional function stating nothing: no name, no default, no adapter (a declaration
    /// states what differs: `..TypeFn::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: TypeFn = TypeFn { name: "", default: &[], adapter: &[] };
}

impl Default for TypeFn {
    fn default() -> TypeFn {
        TypeFn::NONE
    }
}

/// How a reader uses an optional function of its input's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// It has code with the function and code without; the one built is chosen at compile
    /// time from whether the input offers it (text code: lines `$if INPUT.NAME`, `$else`,
    /// `$end`, see [`chosen_code`]; a native node object: [`Knobs::offered`]).
    Chooses,
    /// It needs the function: the provider's own where offered, else the type's adapter
    /// ([`TypeFn::adapter`]), chosen at compile time.
    Requires,
}

/// `src` with each choice resolved: a line `$if INPUT.NAME` keeps the lines up to the matching
/// `$else` (or `$end`) when `offered(INPUT, NAME)` and those after `$else` up to `$end`
/// otherwise (choices nest); the marking lines and the code not chosen are left out. A line
/// `$with FEATURE` chooses alike by whether the node is made with that feature: every feature
/// here (see [`chosen`] for a node's).
pub fn chosen_code(src: &str, offered: impl Fn(&str, &str) -> bool) -> Result<String, String> {
    chosen(src, offered, |_| true, |_, _| false)
}

/// [`chosen_code`], a line `$with FEATURE` choosing by `with(FEATURE)`: whether the node is
/// made with it ([`Knobs::with`]); a line `$holds PORT.PART` by `holds(PORT, PART)`: whether
/// the value on its input or output `PORT` holds the part `PART` of its type
/// ([`Knobs::input_holds`], [`Knobs::output_holds`]).
pub fn chosen(
    src: &str,
    offered: impl Fn(&str, &str) -> bool,
    with: impl Fn(&str) -> bool,
    holds: impl Fn(&str, &str) -> bool,
) -> Result<String, String> {
    let mut out = String::with_capacity(src.len());
    // Per open choice: whether its condition held, whether in its `$else` part.
    let mut open: Vec<(bool, bool)> = vec![];
    for line in src.lines() {
        let t = line.trim();
        if let Some(cond) = t.strip_prefix("$if ") {
            // The last word names the function; the input may be a member (`PORT.PART`).
            let (input, name) = cond.trim().rsplit_once('.').ok_or(format!("`{t}` is not `$if INPUT.NAME`"))?;
            open.push((offered(input, name), false));
        } else if let Some(feature) = t.strip_prefix("$with ") {
            open.push((with(feature.trim()), false));
        } else if let Some(cond) = t.strip_prefix("$holds ") {
            let (port, part) = cond.trim().rsplit_once('.').ok_or(format!("`{t}` is not `$holds PORT.PART`"))?;
            open.push((holds(port, part), false));
        } else if t == "$else" {
            let last = open.last_mut().ok_or("`$else` without `$if`")?;
            if last.1 {
                return Err("two `$else` in one choice".into());
            }
            last.1 = true;
        } else if t == "$end" {
            open.pop().ok_or("`$end` without `$if`")?;
        } else if open.iter().all(|&(held, other)| held != other) {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !open.is_empty() {
        return Err("`$if` without `$end`".into());
    }
    Ok(out)
}
