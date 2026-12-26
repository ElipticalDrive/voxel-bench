//! The module a shader's text becomes for its device: a function that loops, itself or in what it
//! calls, is called from one place of each entry point, every further place calling a copy of its
//! own ([`apart`]). Called from several, shaders never ended on NVIDIA that end on other devices (a
//! view's rays and those to a light cast in one shader): its driver builds such a function
//! otherwise than one called once. It is one query's code compiled into each function asking it,
//! so where nodes are compiled together no component can see to it. The words given are the same.
use std::collections::HashMap;

use naga::{Arena, Block, Expression, Function, Handle, Module, Span, Statement as S};

use crate::folding::Removed;

/// The module of `src` for a device, folded where `fold` says so ([`super::fold`]), its looping
/// functions called from one place each; with what folding removed. An error as
/// [`super::fold::folded`]'s, or where the text does not parse.
pub fn module(src: &str, fold: bool) -> Result<(Module, Removed), String> {
    let (mut module, removed) = match fold {
        true => super::fold::folded(src)?,
        false => (naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?, Removed::NONE),
    };
    apart(&mut module);
    Ok((module, removed))
}

/// The functions of `module` made anew from its entry points: one that loops copied for each place
/// calling it, any other once for all. (naga lists a function after those it calls, and so do the
/// ones made; one nothing calls is not made again.)
fn apart(module: &mut Module) {
    let old = std::mem::take(&mut module.functions);
    let mut looping: HashMap<Handle<Function>, bool> = HashMap::new();
    for (h, f) in old.iter() {
        let loops = any(&f.body, &mut |s| match s {
            S::Loop { .. } => true,
            S::Call { function, .. } => looping[function],
            _ => false,
        });
        looping.insert(h, loops);
    }
    let mut made = Made { old: &old, looping, shared: HashMap::new(), new: Arena::new() };
    for e in &mut module.entry_points {
        made.calls_of(&mut e.function);
    }
    module.functions = made.new;
}

struct Made<'a> {
    old: &'a Arena<Function>,
    looping: HashMap<Handle<Function>, bool>,
    /// Those made that do not loop, by what they were.
    shared: HashMap<Handle<Function>, Handle<Function>>,
    new: Arena<Function>,
}

impl Made<'_> {
    /// What one place calling `was` calls.
    fn called(&mut self, was: Handle<Function>) -> Handle<Function> {
        if let Some(&made) = self.shared.get(&was) {
            return made;
        }
        let mut f = self.old[was].clone();
        self.calls_of(&mut f);
        let made = self.new.append(f, Span::UNDEFINED);
        if !self.looping[&was] {
            self.shared.insert(was, made);
        }
        made
    }

    /// `f`, of the functions as they were, calling those made.
    fn calls_of(&mut self, f: &mut Function) {
        let mut body = std::mem::take(&mut f.body);
        each_call(&mut body, &mut |function, result| {
            *function = self.called(*function);
            if let Some(r) = result {
                f.expressions[r] = Expression::CallResult(*function);
            }
        });
        f.body = body;
    }
}

/// Whether `is` holds of a statement of `b`, those inside others among them.
fn any(b: &Block, is: &mut impl FnMut(&S) -> bool) -> bool {
    let mut found = false;
    super::fold::walk(b, &mut |s| found |= is(s));
    found
}

/// `visit` called on the function and the result of every call in `b`, those inside other
/// statements among them.
fn each_call(b: &mut Block, visit: &mut impl FnMut(&mut Handle<Function>, Option<Handle<Expression>>)) {
    for s in b.iter_mut() {
        match s {
            S::Call { function, result, .. } => visit(function, *result),
            S::Block(b) => each_call(b, visit),
            S::If { accept, reject, .. } => {
                each_call(accept, visit);
                each_call(reject, visit);
            }
            S::Switch { cases, .. } => cases.iter_mut().for_each(|c| each_call(&mut c.body, visit)),
            S::Loop { body, continuing, .. } => {
                each_call(body, visit);
                each_call(continuing, visit);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    /// `walked` loops, `asked` calls it, and both are called from several places, inside a loop, a
    /// branch and a switch among them; `plain` does not loop.
    const SHADER: &str = "
@group(0) @binding(0) var<storage, read_write> out: array<u32>;
fn plain(x: u32) -> u32 { return x * 3u + 1u; }
fn walked(x: u32) -> u32 {
    var s = plain(x);
    for (var i = 0u; i < x; i++) { s += plain(i); }
    return s;
}
fn asked(x: u32) -> u32 { return walked(x) + walked(x + 1u); }
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    var s = asked(id.x) + plain(id.y);
    for (var i = 0u; i < 3u; i++) { s += asked(i); }
    if (s > 7u) { s += walked(s & 7u); }
    switch (id.y) {
        case 1u: { s += walked(2u); }
        default: { s += plain(s); }
    }
    out[id.x] = s;
}
@compute @workgroup_size(1) fn other() { out[0] = walked(5u); }
";

    /// Folded and not, each looping function of the module is called from one place, one that does
    /// not loop stays one function, and the module is valid.
    #[test]
    fn a_function_that_loops_is_called_from_one_place() {
        for fold in [false, true] {
            let (mut module, _) = module(SHADER, fold).unwrap();
            Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).expect("valid");
            let mut places: HashMap<Handle<Function>, usize> = HashMap::new();
            let bodies = module.functions.iter_mut().map(|(_, f)| &mut f.body).chain(module.entry_points.iter_mut().map(|e| &mut e.function.body));
            for body in bodies {
                each_call(body, &mut |f, _| *places.entry(*f).or_default() += 1);
            }
            let named = |name: &str| -> Vec<usize> {
                module.functions.iter().filter(|(_, f)| f.name.as_deref() == Some(name)).map(|(h, _)| places[&h]).collect()
            };
            // Two in each of two of `asked`, two of the entry point's own and the other's one.
            assert_eq!(named("walked"), [1; 7], "folded {fold}");
            assert_eq!(named("asked"), [1; 2], "folded {fold}");
            assert_eq!(named("plain").len(), 1, "folded {fold}");
        }
    }
}
