//! The optional functions of an edge type and how a reader's code is chosen by what its input
//! offers.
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
    /// Per API whose code is text, the adapter: code giving the function from the type's other
    /// functions, which works for every provider but slower; compiled in for a reader that
    /// requires the function where its provider lacks it. Text as for `default`. A reader
    /// requiring it of a provider lacking it is refused in an API with no adapter. Of a native API
    /// that builds code together, the item of its code making what `native` makes, for the build
    /// to compile in (scalar: `MODULE::{giving_NAME}`); with none here such a reader is not
    /// built and is given `native`'s value.
    pub adapter: &'static [(&'static str, &'static str)],
    /// The adapter for native APIs, as `adapter`: a value of the type giving the function so, every
    /// other function being that of the value taken (of several functions lacking, one's
    /// adapter is put around another's). Given to the reader requiring the function alone: the
    /// provider's other readers call its own value.
    pub native: Option<fn(&Value) -> Value>,
}

impl TypeFn {
    /// An optional function stating nothing: no name, no default, no adapter (a declaration
    /// states what differs: `..TypeFn::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: TypeFn = TypeFn { name: "", default: &[], adapter: &[], native: None };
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

/// The item `code` (`MODULE::{a, b}`, over any lines) names `name`, as a full path, if it names
/// it: a name may be a path in MODULE ending in it (`TYPE::<A, B>::name`).
pub fn code_item(code: Option<&str>, name: &str) -> Option<String> {
    let code: String = code?.split_whitespace().collect();
    let (module, names) = code.split_once("::{")?;
    let names = names.strip_suffix('}')?;
    // The names are split at the commas outside `<>`.
    let (mut depth, mut start, mut found) = (0, 0, vec![]);
    for (i, c) in names.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                found.push(&names[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    found.push(&names[start..]);
    let named = |n: &&str| n.rsplit("::").next() == Some(name);
    found.into_iter().find(named).map(|n| format!("::{module}::{n}"))
}

/// `src` with each choice resolved: a line `$if INPUT.NAME` keeps the lines up to the matching
/// `$else` (or `$end`) when `offered(INPUT, NAME)` and those after `$else` up to `$end`
/// otherwise (choices nest); the marking lines and the code not chosen are left out. A line
/// `$with FEATURE` chooses alike by whether the node is made with that feature: every feature
/// here (see [`chosen`] for a node's). No list has members, no knob needing recompilation
/// reaches it.
pub fn chosen_code(src: &str, offered: impl Fn(&str, &str) -> bool) -> Result<String, String> {
    chosen(src, offered, |_| true, |_, _| false, |_| vec![], |_| None)
}

/// [`chosen_code`], a line `$with FEATURE` choosing by `with(FEATURE)`: whether the node is
/// made with it ([`Knobs::with`]); a line `$holds PORT.PART` by `holds(PORT, PART)`: whether
/// the value on its input or output `PORT` holds the part `PART` of its type
/// ([`Knobs::input_holds`], [`Knobs::output_holds`]). A line `$each LIST` repeats the lines up to
/// its `$end` once per member of the list input `LIST` ([`crate::Port::list`](fn@crate::Port::list)),
/// in the order of the numbers `each(LIST)` gives, `#` in them being the member's number: `LIST.#`
/// is the member's port. Choices nest in it by what its member is; it stands in no other, and
/// has no `$else`. In the lines kept, each `$knob.NAME`
/// where `knob(NAME)` is a value is replaced by it: the value of the knob needing recompilation
/// `NAME` reaching the node ([`Knobs::recompiled`]), written as a number (a whole one without a
/// point); one of another name is left for the API (a knob of the node's own).
pub fn chosen(
    src: &str,
    offered: impl Fn(&str, &str) -> bool,
    with: impl Fn(&str) -> bool,
    holds: impl Fn(&str, &str) -> bool,
    each: impl Fn(&str) -> Vec<usize>,
    knob: impl Fn(&str) -> Option<f64>,
) -> Result<String, String> {
    let src = &repeated(src, each)?;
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
            out.push_str(&valued(line, &knob)?);
            out.push('\n');
        }
    }
    if !open.is_empty() {
        return Err("`$if` without `$end`".into());
    }
    Ok(out)
}

/// `src` with each block `$each LIST` repeated per number `each(LIST)` gives ([`chosen`]).
fn repeated(src: &str, each: impl Fn(&str) -> Vec<usize>) -> Result<std::borrow::Cow<'_, str>, String> {
    if !src.lines().any(|l| l.trim().starts_with("$each ")) {
        return Ok(src.into());
    }
    let opens = |t: &str| ["$if ", "$with ", "$holds "].iter().any(|c| t.starts_with(c));
    let mut out = String::with_capacity(src.len());
    // The list and lines of the block open, and how many choices are open: in it, or outside.
    let mut block: Option<(&str, String)> = None;
    let mut open = 0;
    for line in src.lines() {
        let t = line.trim();
        if let Some(list) = t.strip_prefix("$each ") {
            if block.is_some() || open > 0 {
                return Err(format!("`{t}` stands in another block"));
            }
            block = Some((list.trim(), String::new()));
            continue;
        }
        if t == "$end" && open == 0 && let Some((list, lines)) = block.take() {
            each(list).iter().for_each(|k| out.push_str(&lines.replace('#', &k.to_string())));
            continue;
        }
        open = if opens(t) { open + 1 } else if t == "$end" { open.max(1) - 1 } else { open };
        let into = block.as_mut().map_or(&mut out, |b| &mut b.1);
        into.push_str(line);
        into.push('\n');
    }
    match block {
        Some((list, _)) => Err(format!("`$each {list}` without `$end`")),
        None => Ok(out.into()),
    }
}

/// `line` with each `$knob.NAME` replaced by the value `knob(NAME)` where it is one ([`chosen`]).
fn valued(line: &str, knob: &impl Fn(&str) -> Option<f64>) -> Result<String, String> {
    const MARK: &str = "$knob.";
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at]);
        let after = &rest[at + MARK.len()..];
        let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len());
        let name = &after[..end];
        match knob(name) {
            Some(v) if v.fract() == 0.0 && v.abs() < 1e15 => out.push_str(&format!("{}", v as i64)),
            Some(v) => out.push_str(&format!("{v:?}")),
            None => out.push_str(&rest[at..at + MARK.len() + end]),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    Ok(out)
}
