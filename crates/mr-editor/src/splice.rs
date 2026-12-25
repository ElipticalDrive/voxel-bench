//! A program's source edited at the calls its structure recorded: the text read as Rust (`syn`,
//! its spans by line and column), the call found at its place, and text spliced there, every
//! other byte kept (formatting and comments). It speaks of [`mr_core::structure::Structure`]'s
//! calls as the API has them: `node`, `named`, `knob`, `read`, `out`; and of a node placed as a
//! Rust value (`add`), whose inputs are methods and outputs fields, an edge's marks on the
//! value read.
//!
//! What it cannot write plainly it refuses, at the line in question: a value that is no
//! literal, a call in a loop or a closure, an object bound to no name of its own, a statement
//! that makes more than what is taken out.
//!
//! Source lines copied from a program are pasted at the end of the function building the
//! structure ([`Source::paste`]): on its structure, under names of their own.
use std::ops::Range;

use proc_macro2::{LineColumn, Span};
use mr_core::{NodeType, source::Call as Api};
use syn::{Expr, Lit, Pat, Stmt as SynStmt, UnOp, spanned::Spanned, visit::Visit};

/// Text put in place of a range of a text (bytes), all else kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    pub at: Range<usize>,
    pub with: String,
}

impl Splice {
    /// `text` with it made.
    pub fn on(&self, text: &str) -> String {
        format!("{}{}{}", &text[..self.at.start], self.with, &text[self.at.end..])
    }

    /// Where the byte `at` of the text before is in the text after; `None`: in what it replaced.
    pub fn moved(&self, at: usize) -> Option<usize> {
        match at {
            _ if at < self.at.start => Some(at),
            _ if at >= self.at.end => Some(at - self.at.len() + self.with.len()),
            _ => None,
        }
    }

    /// Where the byte `at` of the text after is in the text before; in what it put there, where
    /// what it replaced began.
    pub fn before(&self, at: usize) -> usize {
        match at {
            _ if at < self.at.start => at,
            _ if at >= self.at.start + self.with.len() => at - self.with.len() + self.at.len(),
            _ => self.at.start,
        }
    }

    /// The one splice making `from` into `to`: what lies between their common start and end.
    pub fn between(from: &str, to: &str) -> Option<Splice> {
        if from == to {
            return None;
        }
        let start = from.bytes().zip(to.bytes()).take_while(|(a, b)| a == b).count();
        let start = (0..=start).rev().find(|&i| from.is_char_boundary(i) && to.is_char_boundary(i)).unwrap_or(0);
        let most = from.len().min(to.len()) - start;
        let end = from.bytes().rev().zip(to.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
        let end = (0..=end).rev().find(|&i| from.is_char_boundary(from.len() - i) && to.is_char_boundary(to.len() - i)).unwrap_or(0);
        Some(Splice { at: start..from.len() - end, with: to[start..to.len() - end].into() })
    }
}

/// `splices` (of one text, none overlapping) made on `text`, the last first; they are given
/// back in the order made, each of the text the one before made.
pub fn made(text: &str, mut splices: Vec<Splice>) -> (String, Vec<Splice>) {
    splices.sort_by_key(|s| std::cmp::Reverse((s.at.start, s.at.end)));
    let text = splices.iter().fold(text.to_string(), |t, s| s.on(&t));
    (text, splices)
}

/// A value written into a call: a number, one of a knob's modes by name, words, the object
/// made by the call at a byte (by the name it is bound to), or nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Word(String),
    /// Words in a list (`&["a", "b"]`).
    Words(Vec<String>),
    Bound(usize),
    /// No argument: the call stated is all it says (a mark).
    Nothing,
}

/// A literal the source states.
#[derive(Clone, Debug, PartialEq)]
enum Literal {
    Int,
    Float,
    Str,
    /// Words in a list: `&["a", "b"]`.
    Words,
}

/// An argument of a call.
#[derive(Clone, Debug)]
struct Arg {
    at: Range<usize>,
    literal: Option<Literal>,
    /// A string literal's value.
    words: Option<String>,
}

/// A call `receiver.method(args)`.
#[derive(Clone, Debug)]
struct Call {
    method: String,
    /// Where its method's name begins (the place Rust records of it).
    name: usize,
    at: Range<usize>,
    receiver: Range<usize>,
    /// The receiver, where it is a plain name.
    receiver_name: Option<String>,
    args: Vec<Arg>,
    looped: bool,
}

/// A statement of a block.
#[derive(Clone, Debug)]
struct Stmt {
    at: Range<usize>,
    /// Its expression (of a `let`, what it is bound to).
    expr: Range<usize>,
    /// The name a `let` binds, where it binds one plain name, and where it is.
    binds: Option<String>,
    bound: Option<Range<usize>>,
    looped: bool,
}

/// A program's source read as Rust.
pub struct Source<'t> {
    text: &'t str,
    /// Where each line begins.
    lines: Vec<usize>,
    calls: Vec<Call>,
    stmts: Vec<Stmt>,
    /// Each plain name used as an expression.
    names: Vec<(String, Range<usize>)>,
    /// Each field read of a value: the value, and the field's name.
    fields: Vec<(Range<usize>, String)>,
    /// The bodies of its functions.
    bodies: Vec<Range<usize>>,
    /// The names of its functions, constants and statics.
    items: Vec<String>,
    /// Of each function taking a structure (`&Structure`), the name of that parameter and
    /// the function's body.
    structures: Vec<(String, Range<usize>)>,
}

/// The methods of an object made (a node, an input, a unit, a group) that give another: every
/// other one gives it back.
const GIVE_ANOTHER: [&str; 2] = ["out", "read"];

/// The methods of a structure making an object.
const MAKES: [&str; 8] = ["node", "own_node", "add", "input", "unit", "work_group", "output", "group"];

/// The methods saying how an edge is read.
const SAYS_HOW: [&str; 8] = ["fuse", "apart", "iterated", "late", "asynchronous", "knob", "observe", "gate"];

/// Whether `call`, one that made something, made an edge as an input's method of a node placed as
/// a Rust value.
fn typed_edge(call: &Call) -> bool {
    call.method != "read" && !MAKES.contains(&call.method.as_str())
}

/// The path of `component` as a Rust value, where it is one.
fn part(component: &str) -> Option<String> {
    let found = mr_parts::PLACED.iter().find(|(n, _)| *n == component);
    found.map(|(_, value)| format!("mr_parts::parts::{value}"))
}

/// The methods every node has, whatever its type: any other of a node placed as a Rust value is
/// an input of its type.
const OF_ANY_NODE: [&str; 7] = ["named", "knob", "within", "api", "on", "read", "out"];

/// The node type `component` of the library states, and its name.
fn node_type(component: &str) -> Option<(&'static str, NodeType)> {
    let library = mr_parts::library();
    mr_core::meta::type_of(&library, &library.component(component)?)
}

/// Whether the method `m` of an object made gives it back.
fn gives_back(m: &str) -> bool {
    !GIVE_ANOTHER.contains(&m)
}

/// A refusal: the line in question and why.
pub type Refused = (u32, String);

impl<'t> Source<'t> {
    /// `text` read; refused where it does not read as Rust.
    pub fn read(text: &'t str) -> Result<Source<'t>, String> {
        let file = syn::parse_file(text).map_err(|e| format!("line {}: it does not read as Rust: {e}", e.span().start().line))?;
        let lines = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let mut s = Source { text, lines, calls: vec![], stmts: vec![], names: vec![], fields: vec![], bodies: vec![], items: vec![], structures: vec![] };
        let mut walk = Walk { s: &mut s, looped: 0 };
        walk.visit_file(&file);
        Ok(s)
    }

    /// The byte of line `line`, column `column` (both from 1, the column in characters).
    pub fn offset(&self, line: u32, column: u32) -> Option<usize> {
        offset(self.text, &self.lines, line, column.checked_sub(1)?)
    }

    /// The line (from 1) of byte `at`.
    pub fn line(&self, at: usize) -> u32 {
        self.lines.partition_point(|&l| l <= at) as u32
    }

    fn range(&self, span: Span) -> Range<usize> {
        let (a, b) = (span.start(), span.end());
        let at = |lc: LineColumn| offset(self.text, &self.lines, lc.line as u32, lc.column as u32).unwrap_or(self.text.len());
        at(a)..at(b)
    }

    /// The call whose method's name begins at `at`.
    fn call(&self, at: usize) -> Result<&Call, Refused> {
        self.calls.iter().find(|c| c.name == at).ok_or((self.line(at), "no call of the structure is there in the text".into()))
    }

    /// The calls on what `call` gives that give the same object back (`says` tells them), in
    /// order: `call` first.
    fn chain(&self, call: &'t Call, says: impl Fn(&str) -> bool) -> Vec<&Call> {
        let mut chain = vec![call];
        while let Some(next) = self.calls.iter().find(|c| c.receiver == chain.last().unwrap().at && says(&c.method)) {
            chain.push(next);
        }
        chain
    }

    /// The calls stating something of what the call at `made` made, in order, and where one more
    /// goes: after it, on what it gives; of an edge that is an input's method, on the value read.
    fn stating(&self, made: usize) -> Result<(Vec<&Call>, usize), Refused> {
        let call = self.call(made)?;
        let Some(read) = call.args.first().filter(|_| typed_edge(call)) else {
            let chain = self.chain(call, gives_back);
            let end = chain.last().unwrap().at.end;
            return Ok((chain, end));
        };
        let (mut on, mut at) = (vec![], &read.at);
        while let Some(c) = self.calls.iter().find(|c| c.at == *at && SAYS_HOW.contains(&c.method.as_str())) {
            on.insert(0, c);
            at = &c.receiver;
        }
        Ok((on, read.at.end))
    }

    /// Whether the call at `made` placed a node as a Rust value.
    fn typed_node(&self, made: usize) -> Result<bool, Refused> {
        self.call(made).map(|c| c.method == "add")
    }

    /// Whether the call at `made`, of a node of `component`, defines that component as the
    /// program's own: by `own_node`, or by `add` of a value whose component is not the library's.
    pub fn defines(&self, made: usize, component: &str) -> Result<bool, Refused> {
        let method = &self.call(made)?.method;
        Ok(method == "own_node" || method == "add" && mr_parts::library().component(component).is_none())
    }

    /// The component of the library the call at `made` placed as a Rust value, if it did.
    fn placed(&self, made: usize) -> Result<Option<&'static str>, Refused> {
        let value = self.call(made)?.args.first().filter(|_| self.typed_node(made).is_ok_and(|t| t));
        let value = value.and_then(|a| self.text[a.at.clone()].rsplit("::").next()).map(str::trim);
        Ok(mr_parts::PLACED.iter().find(|(_, v)| Some(*v) == value).map(|(n, _)| *n))
    }

    /// Whether the node made at `made` was placed as a Rust value whose node type names `port`
    /// among the ports `of` gives: a method of it (an input) or a field (an output).
    fn names(&self, made: usize, port: &str, of: fn(&mr_core::structure::Typed) -> &[&'static str]) -> Result<bool, Refused> {
        let typed = self.placed(made)?.and_then(|c| mr_parts::typed(&mr_parts::library(), c));
        Ok(typed.is_some_and(|t| of(&t).contains(&port)))
    }

    /// Refuses, at the line in question, a node placed as a Rust value by the call at `made`
    /// becoming one of component `to`, where what the source does with it would then not build:
    /// it gives an input, or reads an output, that `to`'s node type does not have by that name
    /// and edge type, or hands the node itself on.
    fn fits(&self, made: usize, to: &str) -> Result<(), Refused> {
        let (was, is) = (self.placed(made)?.and_then(node_type), node_type(to));
        if was.as_ref().zip(is.as_ref()).is_some_and(|(a, b)| a.0 == b.0) {
            return Ok(());
        }
        let (was, is) = (was.map(|t| t.1).unwrap_or_default(), is.map(|t| t.1).unwrap_or_default());
        let has = |t: &NodeType, output: bool, port: &str| {
            match output {
                true => t.outputs.iter().find(|o| o.name == port).map(|o| o.edge.ty),
                false => t.inputs.iter().find(|i| i.name == port).map(|i| i.edge.ty),
            }
        };
        let (name, stmt) = self.statement(made)?;
        // The node, by the call placing it and by its name after: each with what is called on it.
        let body = self.bodies.iter().filter(|b| b.contains(&stmt.at.start)).min_by_key(|b| b.len()).cloned().unwrap_or(0..self.text.len());
        let named = self.names.iter().filter(|(n, at)| Some(n.as_str()) == name && body.contains(&at.start) && at.start >= stmt.at.end);
        for start in std::iter::once(&self.call(made)?.at).chain(named.map(|n| &n.1)) {
            let mut at = start;
            while let Some(c) = self.calls.iter().find(|c| c.receiver == *at && gives_back(&c.method)) {
                let (input, takes) = (c.method.as_str(), has(&is, false, &c.method));
                if !OF_ANY_NODE.contains(&input) && (takes.is_none() || takes != has(&was, false, input)) {
                    return Err((self.line(c.name), format!("its input `{input}` is given there, and `{to}` has none of that name and edge type: edited in the source")));
                }
                at = &c.at;
            }
            if let Some((_, output)) = self.fields.iter().find(|f| f.0 == *at) {
                let gives = has(&is, true, output);
                // Any output is handed to these, whatever its type.
                let any = |c: &Call| ["output", "read", "member"].contains(&c.method.as_str()) && c.args.iter().any(|a| a.at.start == at.start);
                if gives.is_none() || gives != has(&was, true, output) && !self.calls.iter().any(any) {
                    return Err((self.line(at.end), format!("its output `{output}` is read there, and `{to}` gives none of that name and edge type: edited in the source")));
                }
                continue;
            }
            let ends = |s: &Stmt| if s.at == stmt.at && name.is_some() { true } else { !self.text[s.at.clone()].starts_with("let") && self.text[s.at.clone()].ends_with(';') };
            if !self.calls.iter().any(|c| c.receiver == *at) && !self.stmt_of(at).is_some_and(ends) {
                return Err((self.line(at.start), "the node itself is handed on there, as one of its node type: edited in the source".into()));
            }
        }
        Ok(())
    }

    /// The statement whose expression is `expr`.
    fn stmt_of(&self, expr: &Range<usize>) -> Option<&Stmt> {
        self.stmts.iter().find(|s| s.expr == *expr)
    }

    /// The name the object made by the call at `made` is bound to, by a `let` of its own.
    fn binding(&self, made: usize) -> Result<(&str, &Stmt), Refused> {
        match self.statement(made)? {
            (Some(name), stmt) => Ok((name, stmt)),
            _ => Err((self.line(made), "bound to no name of its own (`let name = ...;`): edited in the source".into())),
        }
    }

    /// The statement of its own making the object made by the call at `made`, and the name it
    /// binds it to, if any.
    fn statement(&self, made: usize) -> Result<(Option<&str>, &Stmt), Refused> {
        let call = self.call(made)?;
        let top = self.chain(call, gives_back).last().unwrap().at.clone();
        let line = self.line(made);
        match self.stmt_of(&top) {
            Some(s) if s.looped || call.looped => Err((line, "made in a loop or a closure: edited in the source".into())),
            Some(s) => Ok((s.binds.as_deref(), s)),
            None => Err((line, "made by no statement of its own: edited in the source".into())),
        }
    }

    /// The splices setting what the API's call `call` states on the object made at `made` (of
    /// `key`, its first argument, where it has one: a knob's or a field's name) to `value`
    /// (`None`: the call taken out, its default), where `said` is the call that states it now
    /// (else the last of the calls on the object there stating it, if any; else one is added
    /// after them).
    pub fn set(&self, made: usize, said: Option<usize>, call: Api, key: Option<&str>, value: Option<&Value>) -> Result<Vec<Splice>, Refused> {
        let method = method(call);
        let method = method.as_str();
        let what = key.map_or(method.to_string(), |k| format!("{method} {k}"));
        let sets = |c: &&Call| c.method == method && key.is_none_or(|k| c.args.first().and_then(|a| a.words.as_deref()) == Some(k));
        let on = || self.stating(made).ok().and_then(|(on, _)| on.into_iter().rev().find(sets).map(|c| c.name));
        let text = |v: &Value, was: Option<&Literal>| match v {
            Value::Bound(at) => self.binding(*at).map(|b| b.0.to_string()),
            v => written(v, was),
        };
        if let Some(said) = said.or_else(on) {
            let call = self.call(said)?;
            let line = self.line(said);
            if call.looped {
                return Err((line, format!("{what} is stated in a loop or a closure: not written")));
            }
            let Some(value) = value else { return Ok(vec![Splice { at: call.receiver.end..call.at.end, with: String::new() }]) };
            if *value == Value::Nothing {
                return Ok(vec![]);
            }
            let arg = call.args.get(usize::from(key.is_some())).filter(|_| call.method == method);
            let arg = arg.filter(|a| a.literal.is_some() || matches!(value, Value::Bound(_)));
            let Some(arg) = arg else {
                return Err((line, format!("{what} is computed there, no literal: not written")));
            };
            return Ok(vec![Splice { at: arg.at.clone(), with: text(value, arg.literal.as_ref())? }]);
        }
        let Some(value) = value else { return Ok(vec![]) };
        let call = self.call(made)?;
        if call.looped {
            return Err((self.line(made), format!("made in a loop or a closure: its {what} is not written")));
        }
        let last = self.stating(made)?.1;
        let value = text(value, None)?;
        Ok(vec![Splice { at: last..last, with: format!(".{method}({})", key.map_or(value.clone(), |k| format!("{k:?}, {value}"))) }])
    }

    /// The splices stating the devices of the unit made at `made` `devices`, in its call.
    pub fn devices(&self, made: usize, devices: &[String]) -> Result<Vec<Splice>, Refused> {
        let call = self.call(made)?;
        let arg = call.args.first().filter(|a| a.literal == Some(Literal::Words) && !call.looped);
        let Some(arg) = arg else { return Err((self.line(made), "its devices are computed there, no literal: not written".into())) };
        Ok(vec![Splice { at: arg.at.clone(), with: written(&Value::Words(devices.to_vec()), None)? }])
    }

    /// The splices putting a gate, its knobs at their defaults, on the edge made at `made`, after
    /// those it has.
    pub fn add_gate(&self, made: usize) -> Result<Vec<Splice>, Refused> {
        let call = self.call(made)?;
        if call.looped {
            return Err((self.line(made), "made in a loop or a closure: its gates are not written".into()));
        }
        let last = self.stating(made)?.1;
        Ok(vec![Splice { at: last..last, with: format!(".{}(mr_core::structure::Gate::default())", method(Api::Gate)) }])
    }

    /// The `gate`th call stating a gate on the edge made at `made`.
    fn gate_call(&self, made: usize, gate: usize) -> Result<&Call, Refused> {
        let gates = method(Api::Gate);
        let on = self.stating(made)?.0.into_iter().filter(|c| c.method == gates).nth(gate);
        on.ok_or((self.line(made), format!("no gate {gate} is stated there: set in the source")))
    }

    /// The splices taking out the `gate`th gate on the edge made at `made`, the others kept.
    pub fn remove_gate(&self, made: usize, gate: usize) -> Result<Vec<Splice>, Refused> {
        let c = self.gate_call(made, gate)?;
        if c.looped || self.call(made)?.looped {
            return Err((self.line(made), "made in a loop or a closure: its gates are not written".into()));
        }
        Ok(vec![Splice { at: c.receiver.end..c.at.end, with: String::new() }])
    }

    /// The splices setting knob `knob` of the `gate`th gate on the edge made at `made` to
    /// `value` (`None`: its default, the call setting it taken out).
    pub fn gate_knob(&self, made: usize, gate: usize, knob: &str, value: Option<&Value>) -> Result<Vec<Splice>, Refused> {
        let Some(arg) = self.gate_call(made, gate)?.args.first() else { return Err((self.line(made), format!("gate {gate} is given no value there: set in the source"))) };
        let knobs = method(Api::Knob);
        let sets = |c: &&Call| c.method == knobs && arg.at.contains(&c.at.start) && c.args.first().and_then(|a| a.words.as_deref()) == Some(knob);
        let line = self.line(arg.at.start);
        match (self.calls.iter().rfind(sets), value) {
            (Some(c), None) => Ok(vec![Splice { at: c.receiver.end..c.at.end, with: String::new() }]),
            (Some(c), Some(v)) => match c.args.get(1).filter(|a| a.literal.is_some()) {
                Some(a) => Ok(vec![Splice { at: a.at.clone(), with: written(v, a.literal.as_ref())? }]),
                None => Err((line, format!("knob {knob} of the gate is computed there, no literal: not written"))),
            },
            (None, None) => Ok(vec![]),
            (None, Some(v)) => Ok(vec![Splice { at: arg.at.end..arg.at.end, with: format!(".{knobs}({knob:?}, {})", written(v, None)?) }]),
        }
    }

    /// The splices naming the object made at `made` `to`, where `said` is the call that names
    /// it now (else the one on it there, if any).
    pub fn rename(&self, made: usize, said: Option<usize>, to: &str) -> Result<Vec<Splice>, Refused> {
        let call = self.call(made)?;
        if call.looped {
            return Err((self.line(made), "made in a loop or a closure: renamed in the source".into()));
        }
        let on = || self.chain(call, gives_back).into_iter().rev().find(|c| c.method == "named").map(|c| c.name);
        if let Some(said) = said.or_else(on) {
            let named = self.call(said)?;
            let arg = named.args.first().filter(|a| named.method == "named" && a.literal == Some(Literal::Str));
            let Some(arg) = arg.filter(|_| !named.looped) else {
                return Err((self.line(said), "its name is computed there, no literal: renamed in the source".into()));
            };
            return Ok(vec![Splice { at: arg.at.clone(), with: format!("{to:?}") }]);
        }
        Ok(vec![Splice { at: call.at.end..call.at.end, with: format!(".named({to:?})") }])
    }

    /// The splice making what the call at `made` states by its one argument, a literal (a node's
    /// component, an input's type), `to`; of a node placed as a Rust value, the component's,
    /// refused where the source would not build with it.
    pub fn argument(&self, made: usize, to: &str) -> Result<Vec<Splice>, Refused> {
        let call = self.call(made)?;
        match &call.args[..] {
            [arg] if self.typed_node(made)? && !call.looped => match part(to) {
                Some(part) => self.fits(made, to).map(|()| vec![Splice { at: arg.at.clone(), with: part }]),
                None => Err((self.line(made), format!("`{to}` states no node type of its own to be placed as a Rust value: edited in the source"))),
            },
            [arg] if arg.literal == Some(Literal::Str) && !call.looped => Ok(vec![Splice { at: arg.at.clone(), with: format!("{to:?}") }]),
            _ => Err((self.line(made), "stated by no literal of its own there: edited in the source".into())),
        }
    }

    /// The splice adding `line`, one statement calling on the structure (`s`) as a program
    /// written by hand states it, by the rule of [`Source::paste`].
    fn add(&self, line: &str) -> Result<Vec<Splice>, Refused> {
        self.paste(line, |_| false).map(|s| vec![s])
    }

    /// The call placing a node of `component`: as a Rust value where the source places nodes so
    /// and the component is one, else by name.
    pub fn placing(&self, component: &str) -> String {
        let part = part(component).filter(|_| self.calls.iter().any(|c| c.method == "add"));
        part.map_or_else(|| format!("node({component:?})"), |part| format!("add({part})"))
    }

    /// The splices adding a node of `component` named `name`, bound to a name of its own.
    pub fn add_node(&self, component: &str, name: &str) -> Result<Vec<Splice>, Refused> {
        self.add(&format!("let {} = s.{}.named({name:?});", ident(name), self.placing(component)))
    }

    /// The splices adding an input node of the type `ty` named `name`, given `fields`.
    pub fn add_input(&self, ty: &str, name: &str, fields: &[(String, f64)]) -> Result<Vec<Splice>, Refused> {
        let fields: String = fields.iter().map(|(f, v)| Ok(format!(".field({f:?}, {})", written(&Value::Number(*v), None)?))).collect::<Result<_, Refused>>()?;
        self.add(&format!("let {} = s.input({ty:?}).named({name:?}){fields};", ident(name)))
    }

    /// The splices adding a unit of `devices` named `name`, bound to a name of its own, before
    /// every statement of the function: whatever is put on it comes after.
    pub fn add_unit(&self, devices: &[String], name: &str) -> Result<Vec<Splice>, Refused> {
        let devices = devices.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>().join(", ");
        self.put(&format!("let {} = s.unit(&[{devices}]).named({name:?});", ident(name)), |_| false, true).map(|s| vec![s])
    }

    /// The splices adding an output named `name` of what the call at `from` made (a node's
    /// output `out`, or an input's value where `out` is `None`).
    pub fn add_output(&self, from: usize, out: Option<&str>, name: &str) -> Result<Vec<Splice>, Refused> {
        self.add(&format!("s.output({}).named({name:?});", self.value(from, out)?))
    }

    /// How the call binding port `port` of the node made at `to` begins, up to the value read.
    pub fn reading(&self, to: usize, port: &str) -> Result<String, Refused> {
        Ok(if self.names(to, port, |t| &t.inputs)? { format!("{port}(") } else { format!("read({port:?}, ") })
    }

    /// The splices binding port `port` of the node made at `to` to what the call at `from`
    /// made (a node's output `out`, or an input's value where `out` is `None`).
    pub fn bind(&self, to: usize, port: &str, from: usize, out: Option<&str>) -> Result<Vec<Splice>, Refused> {
        let (target, _) = self.binding(to)?;
        self.add(&format!("{target}.{}{});", self.reading(to, port)?, self.value(from, out)?))
    }

    /// What the call at `made` made, as a value read: a node's output `out`, or an input's
    /// value where `out` is `None`.
    fn value(&self, made: usize, out: Option<&str>) -> Result<String, Refused> {
        let (source, _) = self.binding(made)?;
        Ok(match out {
            Some(out) if self.names(made, out, |t| &t.outputs)? => format!("{source}.{out}"),
            Some(out) => format!("{source}.out({out:?})"),
            None => source.to_string(),
        })
    }

    /// The splices making the output of the call at `made` show what the call at `from` made
    /// (a node's output `out`, or an input's value where `out` is `None`), in place of its
    /// argument; refused where that is not bound before it, in the same function.
    pub fn output_from(&self, made: usize, from: usize, out: Option<&str>) -> Result<Vec<Splice>, Refused> {
        let call = self.call(made)?;
        let line = self.line(made);
        let Some(arg) = call.args.first().filter(|_| !call.looped) else {
            return Err((line, "made in a loop or a closure: what it shows is set in the source".into()));
        };
        let (name, bound) = self.binding(from)?;
        let body = self.bodies.iter().filter(|b| b.contains(&call.at.start)).min_by_key(|b| b.len());
        if !body.is_some_and(|b| b.contains(&bound.at.start)) || bound.at.end > call.at.start {
            return Err((line, format!("`{name}` is not bound before that line: shown in the source")));
        }
        Ok(vec![Splice { at: arg.at.clone(), with: self.value(from, out)? }])
    }

    /// The splice making the head comment (the `//!` lines the text begins with) say `words`.
    pub fn describe(&self, words: &str) -> Splice {
        let head = self.text.split_inclusive('\n').take_while(|l| l.starts_with("//!")).map(str::len).sum();
        let line = |l: &str| format!("//! {l}").trim_end().to_string() + "\n";
        Splice { at: 0..head, with: words.trim().lines().map(line).collect() }
    }

    /// The statement of the edge made by the call at `made`: one of its own, whose expression
    /// is that call and the calls marking the edge it gives.
    fn edge_stmt(&self, made: usize) -> Result<(&Stmt, &Call), Refused> {
        let call = self.call(made)?;
        let line = self.line(made);
        let top = self.chain(call, |m| SAYS_HOW.contains(&m)).last().unwrap().at.clone();
        match self.stmt_of(&top) {
            Some(s) if s.looped || call.looped => Err((line, "made in a loop or a closure: unbound in the source".into())),
            Some(s) if s.binds.is_none() && call.method == "read" => Ok((s, call)),
            _ => Err((line, "it is no statement of its own: unbound in the source".into())),
        }
    }

    /// What takes out the edge made at `made`, one of those `gone`: its statement; of one that is
    /// an input's method, that call alone, unless its statement holds nothing but edges gone.
    fn edge_cut(&self, made: usize, gone: &[usize]) -> Result<Range<usize>, Refused> {
        let call = self.call(made)?;
        if !typed_edge(call) {
            return Ok(self.edge_stmt(made)?.0.at.clone());
        }
        let mut first = call;
        while let Some(c) = self.calls.iter().find(|c| c.at == first.receiver) {
            first = c;
        }
        let chain = self.chain(first, gives_back);
        let stmt = self.stmt_of(&chain.last().unwrap().at).filter(|s| !s.looped && !call.looped);
        let stmt = stmt.ok_or((self.line(made), "made in no plain statement: unbound in the source".into()))?;
        let whole = stmt.binds.is_none() && first.receiver_name.is_some() && chain.iter().all(|c| gone.contains(&c.name));
        Ok(if whole { stmt.at.clone() } else { call.receiver.end..call.at.end })
    }

    /// The splices taking out the edge made at `made`.
    pub fn unbind(&self, made: usize) -> Result<Vec<Splice>, Refused> {
        Ok(vec![self.cut(self.edge_cut(made, &[made])?)])
    }

    /// The splices taking out the node made at `made` and the edges `edges` at it; refused where
    /// its name is used anywhere else.
    pub fn remove(&self, made: usize, edges: &[usize]) -> Result<Vec<Splice>, Refused> {
        let (name, stmt) = self.statement(made)?;
        let mut cut = vec![stmt.at.clone()];
        for &e in edges {
            cut.push(self.edge_cut(e, edges)?);
        }
        let body = self.bodies.iter().filter(|b| b.contains(&stmt.at.start)).min_by_key(|b| b.len()).cloned().unwrap_or(0..self.text.len());
        let used = self.names.iter().find(|(n, at)| Some(n.as_str()) == name && body.contains(&at.start) && !cut.iter().any(|c| c.contains(&at.start)));
        if let Some((_, at)) = used {
            return Err((self.line(at.start), format!("`{}` is used there: removed in the source", name.unwrap_or_default())));
        }
        // Each once, one inside another with it.
        cut.sort_by_key(|c| (c.start, std::cmp::Reverse(c.end)));
        cut.dedup_by(|c, before| c.end <= before.end);
        Ok(cut.into_iter().map(|c| self.cut(c)).collect())
    }

    /// The splice taking out `at`: with its lines (and a comment after it there) where nothing
    /// else stands on them.
    fn cut(&self, at: Range<usize>) -> Splice {
        let start = self.text[..at.start].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[at.end..].find('\n').map_or(self.text.len(), |i| at.end + i + 1);
        let rest = self.text[at.end..end].trim();
        let alone = self.text[start..at.start].trim().is_empty() && (rest.is_empty() || rest.starts_with("//"));
        Splice { at: if alone { start..end } else { at }, with: String::new() }
    }

    /// The splice pasting `lines` (statements calling on a structure, as copied from a
    /// program) on lines of their own at the end of the first function here taking a
    /// structure: they call on its structure; a name they bind that is used there already is
    /// bound under a free one (`cam2`), and a name they give (`named`) that `taken` says is
    /// taken, or that they give twice, is made free so too. Refused at the line of `lines` in
    /// question: where they do not read as Rust statements, or use a plain name (not a type's or
    /// a constant's) that neither they nor that function bind.
    pub fn paste(&self, lines: &str, taken: impl Fn(&str) -> bool) -> Result<Splice, Refused> {
        self.put(lines, taken, false)
    }

    /// [`Source::paste`], or (`first`) before the function's first statement, not after its last.
    fn put(&self, lines: &str, taken: impl Fn(&str) -> bool, first: bool) -> Result<Splice, Refused> {
        let Some((structure, body)) = self.structures.first().cloned() else {
            return Err((1, "no function of the program takes a structure (`s: &Structure`): pasted in the source".into()));
        };
        let wrapped = format!("fn pasted() {{\n{lines}\n}}\n");
        let line = |e: syn::Error| (e.span().start().line.saturating_sub(1).max(1) as u32, format!("it does not read as Rust statements: {e}"));
        syn::parse_file(&wrapped).map_err(line)?;
        let pasted = Source::read(&wrapped).map_err(|e| (1, e))?;
        let at = |b: usize| pasted.line(b) - 1;
        let within = |r: &Range<usize>| body.contains(&r.start);
        let bound_here = |n: &str| n == structure || self.stmts.iter().any(|s| s.binds.as_deref() == Some(n) && within(&s.at));
        let used_here = |n: &str| bound_here(n) || self.names.iter().any(|(m, r)| m == n && within(r)) || self.items.iter().any(|i| i == n);
        let binds: Vec<(&str, &Range<usize>)> = pasted.stmts.iter().filter_map(|s| Some((s.binds.as_deref()?, s.bound.as_ref()?))).collect();
        let mut splices = vec![];
        // Its own names, bound under free ones.
        let mut given: Vec<String> = vec![];
        for (name, r) in &binds {
            let free = |n: &str| !used_here(n) && !binds.iter().any(|b| b.0 == n && b.0 != *name) && !given.iter().any(|g| g == n);
            let to = (1..).map(|i| if i == 1 { name.to_string() } else { format!("{name}{i}") }).find(|n| free(n)).unwrap();
            if to != *name {
                splices.push(Splice { at: (*r).clone(), with: to.clone() });
                let uses = pasted.names.iter().filter(|(n, _)| n == name);
                splices.extend(uses.map(|(_, r)| Splice { at: r.clone(), with: to.clone() }));
            }
            given.push(to);
        }
        // The names it uses and does not bind: its structure, or what that function binds.
        for (name, r) in pasted.names.iter().filter(|(n, _)| !binds.iter().any(|b| b.0 == n)) {
            let calls = pasted.calls.iter().any(|c| c.receiver_name.as_deref() == Some(name) && c.receiver == *r && MAKES.contains(&c.method.as_str()));
            if calls {
                splices.push(Splice { at: r.clone(), with: structure.clone() });
            } else if name.starts_with(|c: char| c.is_lowercase() || c == '_') && name != "self" && !used_here(name) {
                return Err((at(r.start), format!("`{name}` is bound neither in what is pasted nor where it goes: paste what makes it with it")));
            }
        }
        // The names it gives, free.
        let mut named: Vec<String> = vec![];
        for c in pasted.calls.iter().filter(|c| c.method == "named") {
            let Some((arg, words)) = c.args.first().and_then(|a| Some((a, a.words.as_deref()?))) else { continue };
            let free = |n: &str| !taken(n) && !named.iter().any(|m| m == n);
            let to = (1..).map(|i| if i == 1 { words.to_string() } else { format!("{words}{i}") }).find(|n| free(n)).unwrap();
            if to != words {
                splices.push(Splice { at: arg.at.clone(), with: format!("{to:?}") });
            }
            named.push(to);
        }
        let text = made(&wrapped, splices).0;
        let inner = &text["fn pasted() {\n".len()..text.len() - "\n}\n".len()];
        // Indented as the statements there are, below the last of them.
        let close = body.end - 1;
        let start = self.text[..close].rfind('\n').map_or(0, |i| i + 1);
        let brace: String = self.text[start..close].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let outer = |s: &&Stmt| !self.stmts.iter().any(|o| o.at != s.at && o.at.start <= s.at.start && s.at.end <= o.at.end && within(&o.at));
        let last = self.stmts.iter().filter(|s| within(&s.at)).filter(outer).max_by_key(|s| s.at.start);
        let indent = match last {
            Some(s) => {
                let from = self.text[..s.at.start].rfind('\n').map_or(0, |i| i + 1);
                self.text[from..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
            }
            None => format!("{brace}    "),
        };
        let common = inner.lines().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
        let put: String = inner.lines().map(|l| if l.trim().is_empty() { "\n".into() } else { format!("{indent}{}\n", &l[common..]) }).collect();
        let head = self.stmts.iter().filter(|s| within(&s.at)).map(|s| s.at.start).min();
        if let Some(head) = head.filter(|_| first) {
            let from = self.text[..head].rfind('\n').map_or(0, |i| i + 1);
            return Ok(match self.text[from..head].trim().is_empty() {
                true => Splice { at: from..from, with: put },
                false => Splice { at: head..head, with: format!("\n{put}{indent}") },
            });
        }
        Ok(match self.text[start..close].trim().is_empty() {
            true => Splice { at: start..start, with: put },
            false => Splice { at: close..close, with: format!("\n{put}{brace}") },
        })
    }
}

/// The name of the API's method making `call`, as the API writes it (`DrivenBy`: `driven_by`).
fn method(call: Api) -> String {
    let mut m = String::new();
    for (i, c) in format!("{call:?}").chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            m.push('_');
        }
        m.extend(c.to_lowercase());
    }
    m
}

/// `name` as a Rust name of a binding.
fn ident(name: &str) -> String {
    let base: String = name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    match base.is_empty() || base.starts_with(|c: char| c.is_ascii_digit()) || syn::parse_str::<syn::Ident>(&base).is_err() {
        true => format!("n_{base}"),
        false => base,
    }
}

/// `value` as Rust, of the kind of the literal it replaces where it fits.
fn written(value: &Value, was: Option<&Literal>) -> Result<String, Refused> {
    match value {
        Value::Word(w) => Ok(format!("{w:?}")),
        Value::Words(w) => Ok(format!("&[{}]", w.iter().map(|w| format!("{w:?}")).collect::<Vec<_>>().join(", "))),
        Value::Nothing => Ok(String::new()),
        Value::Bound(_) => Err((0, "a binding is written by its name".into())),
        Value::Number(v) if !v.is_finite() => Err((0, format!("{v} is written as no literal: not written"))),
        Value::Number(v) if v.fract() == 0.0 && v.abs() < 2f64.powi(31) && was != Some(&Literal::Float) => Ok(format!("{}", *v as i64)),
        Value::Number(v) => Ok(format!("{v:?}")),
    }
}

/// The byte of `text` at line `line`, column `column` (both from 1, the column in characters).
pub fn offset_in(text: &str, line: u32, column: u32) -> Option<usize> {
    let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    offset(text, &lines, line, column.checked_sub(1)?)
}

/// The byte of `text` at `line` (from 1), `column` characters into it.
fn offset(text: &str, lines: &[usize], line: u32, column: u32) -> Option<usize> {
    let start = *lines.get(line.checked_sub(1)? as usize)?;
    let rest = &text[start..];
    let mut chars = rest.char_indices().map(|(i, _)| i).chain(std::iter::once(rest.len()));
    chars.nth(column as usize).map(|i| start + i)
}

/// What a literal argument states.
fn literal(e: &Expr) -> Option<Literal> {
    match e {
        Expr::Lit(l) => match &l.lit {
            Lit::Int(_) => Some(Literal::Int),
            Lit::Float(_) => Some(Literal::Float),
            Lit::Str(_) => Some(Literal::Str),
            _ => None,
        },
        Expr::Unary(u) if matches!(u.op, UnOp::Neg(_)) => literal(&u.expr).filter(|l| *l != Literal::Str),
        Expr::Paren(p) => literal(&p.expr),
        Expr::Reference(r) => literal(&r.expr).filter(|l| *l == Literal::Words),
        Expr::Array(a) => a.elems.iter().all(|e| literal(e) == Some(Literal::Str)).then_some(Literal::Words),
        _ => None,
    }
}

/// Gathers a source's calls, statements, names and bodies.
struct Walk<'a, 't> {
    s: &'a mut Source<'t>,
    looped: usize,
}

impl Walk<'_, '_> {
    /// Notes the parameter of `sig` taking a structure (`&Structure`), if any, over `body`.
    fn structure(&mut self, sig: &syn::Signature, body: &Range<usize>) {
        for input in &sig.inputs {
            let syn::FnArg::Typed(t) = input else { continue };
            let (Pat::Ident(p), syn::Type::Reference(r)) = (&*t.pat, &*t.ty) else { continue };
            if let syn::Type::Path(path) = &*r.elem
                && path.path.segments.last().is_some_and(|s| s.ident == "Structure")
            {
                self.s.structures.push((p.ident.to_string(), body.clone()));
            }
        }
    }
}

impl<'ast> Visit<'ast> for Walk<'_, '_> {
    fn visit_block(&mut self, b: &'ast syn::Block) {
        for stmt in &b.stmts {
            let (expr, binds) = match stmt {
                SynStmt::Local(l) => {
                    let binds = match &l.pat {
                        Pat::Ident(p) if p.subpat.is_none() => Some((p.ident.to_string(), self.s.range(p.ident.span()))),
                        _ => None,
                    };
                    (l.init.as_ref().map(|i| self.s.range(i.expr.span())), binds)
                }
                SynStmt::Expr(e, _) => (Some(self.s.range(e.span())), None),
                _ => (None, None),
            };
            if let Some(expr) = expr {
                let at = self.s.range(stmt.span());
                let (binds, bound) = binds.unzip();
                self.s.stmts.push(Stmt { at, expr, binds, bound, looped: self.looped > 0 });
            }
        }
        syn::visit::visit_block(self, b);
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        let body = self.s.range(f.block.span());
        self.s.items.push(f.sig.ident.to_string());
        self.structure(&f.sig, &body);
        self.s.bodies.push(body);
        syn::visit::visit_item_fn(self, f);
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        let body = self.s.range(f.block.span());
        self.structure(&f.sig, &body);
        self.s.bodies.push(body);
        syn::visit::visit_impl_item_fn(self, f);
    }

    fn visit_item_const(&mut self, c: &'ast syn::ItemConst) {
        self.s.items.push(c.ident.to_string());
        syn::visit::visit_item_const(self, c);
    }

    fn visit_item_static(&mut self, c: &'ast syn::ItemStatic) {
        self.s.items.push(c.ident.to_string());
        syn::visit::visit_item_static(self, c);
    }

    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        let args = m.args.iter().map(|a| {
            let words = match a {
                Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) => Some(s.value()),
                _ => None,
            };
            Arg { at: self.s.range(a.span()), literal: literal(a), words }
        });
        let receiver_name = match &*m.receiver {
            Expr::Path(p) => p.path.get_ident().map(|i| i.to_string()),
            _ => None,
        };
        let call = Call {
            method: m.method.to_string(),
            name: self.s.range(m.method.span()).start,
            at: self.s.range(m.span()),
            receiver: self.s.range(m.receiver.span()),
            receiver_name,
            args: args.collect(),
            looped: self.looped > 0,
        };
        self.s.calls.push(call);
        syn::visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_field(&mut self, f: &'ast syn::ExprField) {
        if let syn::Member::Named(name) = &f.member {
            let base = self.s.range(f.base.span());
            self.s.fields.push((base, name.to_string()));
        }
        syn::visit::visit_expr_field(self, f);
    }

    fn visit_expr_path(&mut self, p: &'ast syn::ExprPath) {
        if let Some(i) = p.path.get_ident() {
            let at = self.s.range(i.span());
            self.s.names.push((i.to_string(), at));
        }
        syn::visit::visit_expr_path(self, p);
    }

    fn visit_expr_for_loop(&mut self, e: &'ast syn::ExprForLoop) {
        self.looped += 1;
        syn::visit::visit_expr_for_loop(self, e);
        self.looped -= 1;
    }

    fn visit_expr_while(&mut self, e: &'ast syn::ExprWhile) {
        self.looped += 1;
        syn::visit::visit_expr_while(self, e);
        self.looped -= 1;
    }

    fn visit_expr_loop(&mut self, e: &'ast syn::ExprLoop) {
        self.looped += 1;
        syn::visit::visit_expr_loop(self, e);
        self.looped -= 1;
    }

    fn visit_expr_closure(&mut self, e: &'ast syn::ExprClosure) {
        self.looped += 1;
        syn::visit::visit_expr_closure(self, e);
        self.looped -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = r#"impl Build for Renderer {
    fn build(&self, s: &Structure) {
        let view = s.input("sight").named("view").field("w", 320);
        let cam = s.node("eye_maker").named("cam"); // the eye
        let raster = s.node("ray_maker")
            .named("raster")
            .knob("tmax", 500.0);
        let levels = s.node("step_maker").knob("levels", LEVELS as f64);
        let soft = s.node("soft_maker").knob("radius", radius(2));
        cam.read("view", view);
        raster.read("lens", cam.out("lens"));
        for i in 0..3 {
            let more = s.node("tint_maker").knob("gain", 1);
            more.read("view", view);
        }
        s.output(raster.out("hits")).named("hits");
    }
}
"#;

    /// The byte where `what` begins in `text` first, plus `skip`.
    fn at(text: &str, what: &str, skip: usize) -> usize {
        text.find(what).unwrap_or_else(|| panic!("no {what}")) + skip
    }

    fn after(splices: Vec<Splice>) -> String {
        made(PROGRAM, splices).0
    }

    #[test]
    fn a_place_is_its_line_and_column() {
        let s = Source::read(PROGRAM).unwrap();
        let line = 4;
        let column = PROGRAM.lines().nth(3).unwrap().find("node").unwrap() as u32 + 1;
        assert_eq!(s.offset(line, column), Some(at(PROGRAM, "node(\"eye_maker", 0)));
        assert_eq!(s.line(at(PROGRAM, "node(\"eye_maker", 0)), 4);
        assert!(Source::read("fn f( {").err().unwrap().starts_with("line 1: "));
    }

    #[test]
    fn a_literal_knob_is_replaced_in_place() {
        let s = Source::read(PROGRAM).unwrap();
        let (made, said) = (at(PROGRAM, "node(\"ray_maker", 0), at(PROGRAM, "knob(\"tmax", 0));
        let text = after(s.set(made, Some(said), Api::Knob, Some("tmax"), Some(&Value::Number(250.0))).unwrap());
        assert_eq!(text, PROGRAM.replacen("500.0", "250.0", 1));
        let text = after(s.set(made, Some(said), Api::Knob, Some("tmax"), Some(&Value::Number(-0.5))).unwrap());
        assert_eq!(text, PROGRAM.replacen("500.0", "-0.5", 1));
        // Taken out: its default.
        let text = after(s.set(made, Some(said), Api::Knob, Some("tmax"), None).unwrap());
        assert_eq!(text, PROGRAM.replacen("\n            .knob(\"tmax\", 500.0)", "", 1));
    }

    #[test]
    fn a_knob_not_stated_is_added_after_the_calls_on_its_node_the_comment_beside_kept() {
        let s = Source::read(PROGRAM).unwrap();
        let made = at(PROGRAM, "node(\"eye_maker", 0);
        let text = after(s.set(made, None, Api::Knob, Some("fov"), Some(&Value::Number(70.0))).unwrap());
        assert_eq!(text, PROGRAM.replacen(".named(\"cam\");", ".named(\"cam\").knob(\"fov\", 70);", 1));
        assert!(text.contains("// the eye\n"));
        let text = after(s.set(made, None, Api::Knob, Some("mode"), Some(&Value::Word("wide".into()))).unwrap());
        assert!(text.contains(".named(\"cam\").knob(\"mode\", \"wide\"); // the eye\n"), "{text}");
        assert_eq!(s.set(made, None, Api::Knob, Some("fov"), None).unwrap(), vec![]);
        // Added, it is the one set from then on.
        let text = after(s.set(made, None, Api::Knob, Some("fov"), Some(&Value::Number(70.0))).unwrap());
        let s = Source::read(&text).unwrap();
        let text = super::made(&text, s.set(made, None, Api::Knob, Some("fov"), Some(&Value::Number(60.5))).unwrap()).0;
        assert_eq!(text, PROGRAM.replacen(".named(\"cam\");", ".named(\"cam\").knob(\"fov\", 60.5);", 1));
    }

    #[test]
    fn a_knob_computed_or_in_a_loop_is_not_written_its_line_said() {
        let s = Source::read(PROGRAM).unwrap();
        let value = Some(Value::Number(3.0));
        let (made, said) = (at(PROGRAM, "node(\"step_maker", 0), at(PROGRAM, "knob(\"levels", 0));
        let (line, why) = s.set(made, Some(said), Api::Knob, Some("levels"), value.as_ref()).unwrap_err();
        assert_eq!((line, why.contains("computed there")), (8, true), "{why}");
        // By a helper.
        let (made, said) = (at(PROGRAM, "node(\"soft_maker", 0), at(PROGRAM, "knob(\"radius", 0));
        assert_eq!(s.set(made, Some(said), Api::Knob, Some("radius"), value.as_ref()).unwrap_err().0, 9);
        // In a loop, stated or not.
        let (made, said) = (at(PROGRAM, "node(\"tint_maker", 0), at(PROGRAM, "knob(\"gain", 0));
        assert!(s.set(made, Some(said), Api::Knob, Some("gain"), value.as_ref()).unwrap_err().1.contains("loop"));
        assert_eq!(s.set(made, None, Api::Knob, Some("other"), value.as_ref()).unwrap_err().0, 13);
    }

    #[test]
    fn a_node_is_added_renamed_bound_unbound_and_removed() {
        let s = Source::read(PROGRAM).unwrap();
        let nodes = ["node(\"eye_maker", "node(\"ray_maker", "node(\"step_maker", "node(\"soft_maker"].map(|n| at(PROGRAM, n, 0));
        // Each at the end of the function taking the structure, by the rule of a paste.
        let last = |line: &str| PROGRAM.replacen("    }\n}\n", &format!("        {line}\n    }}\n}}\n"), 1);
        let text = after(s.add_node("tint_maker", "shade").unwrap());
        assert_eq!(text, last("let shade = s.node(\"tint_maker\").named(\"shade\");"));
        // A name taken is not taken again.
        let text = after(s.add_node("tint_maker", "cam").unwrap());
        assert_eq!(text, last("let cam2 = s.node(\"tint_maker\").named(\"cam\");"));
        let text = after(s.add_input("world", "my world", &[("w".into(), 2.0), ("t".into(), 0.5)]).unwrap());
        assert_eq!(text, last("let my_world = s.input(\"world\").named(\"my world\").field(\"w\", 2).field(\"t\", 0.5);"));
        // A unit before every statement: what is put on it comes after.
        let text = after(s.add_unit(&["gpu".into()], "gpu").unwrap());
        let head = PROGRAM.find("        let view = ").unwrap();
        assert_eq!(text, format!("{}        let gpu = s.unit(&[\"gpu\"]).named(\"gpu\");\n{}", &PROGRAM[..head], &PROGRAM[head..]));
        let text = after(s.add_output(nodes[0], Some("lens"), "lens").unwrap());
        assert_eq!(text, last("s.output(cam.out(\"lens\")).named(\"lens\");"));

        let text = after(s.rename(nodes[0], Some(at(PROGRAM, "named(\"cam", 0)), "eye").unwrap());
        assert_eq!(text, PROGRAM.replacen("named(\"cam\")", "named(\"eye\")", 1));
        // Its call naming it found where none is said.
        assert_eq!(after(s.rename(nodes[0], None, "eye").unwrap()), text);
        let text = after(s.rename(nodes[2], None, "steps").unwrap());
        assert_eq!(text, PROGRAM.replacen("s.node(\"step_maker\")", "s.node(\"step_maker\").named(\"steps\")", 1));
        // A field and a unit set: replaced where stated, else added; taken out.
        assert_eq!([Api::Within, Api::DrivenBy].map(method), ["within", "driven_by"]);
        let view = at(PROGRAM, "input(", 0);
        let text = after(s.set(view, None, Api::Field, Some("w"), Some(&Value::Number(640.0))).unwrap());
        assert_eq!(text, PROGRAM.replacen("320", "640", 1));
        let text = after(s.set(view, None, Api::Field, Some("h"), Some(&Value::Number(200.0))).unwrap());
        assert_eq!(text, PROGRAM.replacen(".field(\"w\", 320)", ".field(\"w\", 320).field(\"h\", 200)", 1));
        let text = after(s.set(nodes[0], None, Api::Within, None, Some(&Value::Bound(view))).unwrap());
        assert_eq!(text, PROGRAM.replacen(".named(\"cam\")", ".named(\"cam\").within(view)", 1));
        assert_eq!(after(s.set(view, None, Api::Field, Some("w"), None).unwrap()), PROGRAM.replacen(".field(\"w\", 320)", "", 1));

        let edges = [at(PROGRAM, "read(\"lens", 0)];
        let text = after(s.bind(nodes[1], "view", view, None).unwrap());
        assert_eq!(text, last("raster.read(\"view\", view);"));
        let text = after(s.bind(nodes[2], "colour", nodes[0], Some("lens")).unwrap());
        assert_eq!(text, last("levels.read(\"colour\", cam.out(\"lens\"));"));
        let text = after(s.unbind(edges[0]).unwrap());
        assert_eq!(text, PROGRAM.replacen("        raster.read(\"lens\", cam.out(\"lens\"));\n", "", 1));

        // Removed with its edges; refused while its name is used elsewhere.
        let (line, why) = s.remove(nodes[1], &edges).unwrap_err();
        assert_eq!(line, 16, "{why}");
        let cam_edges = [at(PROGRAM, "read(\"view\", view)", 0), edges[0]];
        let (line, _) = s.remove(nodes[0], &cam_edges[..1]).unwrap_err();
        assert_eq!(line, 11);
        let text = after(s.remove(nodes[0], &cam_edges).unwrap());
        let gone = ["        let cam = s.node(\"eye_maker\").named(\"cam\"); // the eye\n", "        cam.read(\"view\", view);\n", "        raster.read(\"lens\", cam.out(\"lens\"));\n"];
        assert_eq!(text, gone.iter().fold(PROGRAM.to_string(), |t, g| t.replacen(g, "", 1)));
        // In a loop: refused.
        assert!(s.remove(at(PROGRAM, "node(\"tint_maker", 0), &[]).unwrap_err().1.contains("loop"));
    }

    #[test]
    fn a_gate_is_taken_out_what_is_shown_set_and_the_description_replaced() {
        let program = "//! Old.\n//!  More.\nfn build(s: &Structure) {\n    let a = s.node(\"a\");\n    let b = s.node(\"b\");\n    b.read(\"in\", a.out(\"o\"))\n        .gate(Gate::default().knob(\"k\", 1))\n        .gate(Gate::default());\n    s.output(a.out(\"o\")).named(\"shown\");\n    let c = s.node(\"c\");\n    for _ in 0..2 {\n        s.output(a.out(\"o\")).named(\"looped\");\n    }\n}\n";
        let s = Source::read(program).unwrap();
        let after = |splices: Vec<Splice>| made(program, splices).0;
        let edge = at(program, "read(\"in", 0);
        assert_eq!(after(s.remove_gate(edge, 0).unwrap()), program.replacen("\n        .gate(Gate::default().knob(\"k\", 1))", "", 1));
        assert_eq!(after(s.remove_gate(edge, 1).unwrap()), program.replacen("\n        .gate(Gate::default());", ";", 1));
        assert_eq!(s.remove_gate(edge, 2).unwrap_err().0, 6);

        let [b, c] = ["node(\"b", "node(\"c"].map(|n| at(program, n, 0));
        let shown = at(program, "output(", 0);
        let text = after(s.output_from(shown, b, Some("p")).unwrap());
        assert_eq!(text, program.replacen("s.output(a.out(\"o\"))", "s.output(b.out(\"p\"))", 1));
        // Bound after it, and in a loop: refused at its line.
        assert_eq!(s.output_from(shown, c, Some("p")).unwrap_err().0, 9);
        let looped = program.rfind("output(").unwrap();
        assert_eq!(s.output_from(looped, b, Some("p")).unwrap_err().0, 12);

        let rest = &program[at(program, "fn build", 0)..];
        assert_eq!(after(vec![s.describe("New.\n\nAnd more.\n")]), format!("//! New.\n//!\n//! And more.\n{rest}"));
        assert_eq!(after(vec![s.describe("")]), rest);
        let bare = Source::read(rest).unwrap().describe("New.");
        assert_eq!(bare.on(rest), format!("//! New.\n{rest}"));
    }

    #[test]
    fn source_lines_are_pasted_on_the_structure_under_names_of_their_own() {
        let s = Source::read(PROGRAM).unwrap();
        let lines = "  let cam = st.node(\"eye_maker\").named(\"cam\");\n  let near = st.node(\"ray_maker\").named(\"near\");\n  near.read(\"lens\", cam.out(\"lens\"));\n  near.read(\"view\", view);";
        let taken = |n: &str| ["cam", "view", "raster"].contains(&n);
        let text = after(vec![s.paste(lines, taken).unwrap()]);
        let put = "        s.output(raster.out(\"hits\")).named(\"hits\");\n        let cam2 = s.node(\"eye_maker\").named(\"cam2\");\n        let near = s.node(\"ray_maker\").named(\"near\");\n        near.read(\"lens\", cam2.out(\"lens\"));\n        near.read(\"view\", view);\n    }\n}\n";
        assert!(text.ends_with(put), "{text}");
        Source::read(&text).unwrap();
        // A name neither bound there nor pasted with it; what is no Rust.
        assert_eq!(s.paste("let a = s.node(\"x\");\na.read(\"in\", elsewhere.out(\"o\"));", taken).unwrap_err().0, 2);
        assert_eq!(s.paste("let a = s.node(\"x\");\nlet = ;", taken).unwrap_err().0, 2);
        // Into an empty function.
        let empty = "impl Build for R {\n    fn build(&self, s: &Structure) {\n    }\n}\n";
        let text = made(empty, vec![Source::read(empty).unwrap().paste("let a = t.node(\"x\");", |_| false).unwrap()]).0;
        assert_eq!(text, "impl Build for R {\n    fn build(&self, s: &Structure) {\n        let a = s.node(\"x\");\n    }\n}\n");
    }

    #[test]
    fn a_splice_moves_what_follows_it() {
        let a = "let a = 1;\nlet b = 2;\n";
        let b = "let a = 10;\nlet b = 2;\n";
        let s = Splice::between(a, b).unwrap();
        assert_eq!(s.on(a), b);
        assert_eq!((s.moved(4), s.moved(13), s.moved(9)), (Some(4), Some(14), Some(10)));
        assert_eq!(Splice::between("aé", "aè").unwrap().with, "è");
        assert_eq!(Splice::between(a, a), None);
    }
}
