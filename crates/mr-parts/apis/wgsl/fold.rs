//! Folding of a shader ([`crate::folding`]) on the module naga parses from its text, the form
//! wgpu builds from: what the values written into the text decide is removed, and the module is
//! handed to the device as folded. Exact by construction: a value is computed here only where
//! the device computes the same bits (integer and boolean arithmetic, wrapping as WGSL's does;
//! float comparisons of values that are neither subnormal nor NaN); an expression standing for
//! another is a copy of a constant or argument, or the other converted to its own type.
//!
//! - A branch on a constant condition: the taken block in its place.
//! - A loop whose first statement leaves it unless a condition holds, false at its entry: gone.
//!   The condition may read local variables of known value there: stored a constant just
//!   before the loop, or holding a constant from their declaration and written only inside it.
//! - Integer and boolean operations with an operand deciding the result (`x + 0`, `x - 0`,
//!   `x * 1`, `x / 1`, `x * 0`, `x & 0`, `x & !0`, `x | 0`, `x | !0`, `x ^ 0`, shifts by 0;
//!   on booleans `&`, `|` with `true` or `false`), and `select` on a constant. WGSL's `&&` and
//!   `||` reach the module as branches on a local variable (naga lowers them so), left as made
//!   unless their left side is constant.
//! - Statements after one that leaves the block (return, break, continue, discard, or a branch
//!   of which both sides do): gone.
//! - Then naga's compaction: functions no longer called, module-wide declarations and
//!   expressions no longer used.
//!
//! Left as made: every float arithmetic identity (`x + 0.0` is `-0.0 + 0.0 = 0.0` for
//! `x = -0.0`; `x * 0.0` is NaN for infinite or NaN `x`; `x * 1.0` keeps a subnormal a device
//! may flush), integer division and remainder of constants (division by zero and overflow are
//! defined otherwise than by Rust's), switches, local variables no longer used (naga's
//! compaction keeps them).
use naga::valid::{Capabilities, FunctionInfo, ModuleInfo, ValidationFlags, Validator};
use naga::{
    Arena, BinaryOperator as B, Block, Constant, Expression as E, Function, Handle, Literal as L, LocalVariable,
    Module, ScalarKind, Statement as S, Type, TypeInner, UnaryOperator as U, UniqueArena,
};

use crate::folding::Removed;

/// `src` parsed and folded, with what was removed. An error where it does not parse or
/// validate as made (the device's build tells why) or where the folded module fails validation
/// (a fault of the fold).
pub fn folded(src: &str) -> Result<(Module, Removed), String> {
    let mut module = naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?;
    let info = validated(&module).map_err(|e| format!("as made: {e}"))?;
    let before = Sizes::of(&module);
    let mut r = Removed::NONE;
    let Module { types, constants, global_expressions, functions, entry_points, .. } = &mut module;
    let mut fold = |f: &mut Function, info: &FunctionInfo| {
        let c = Ctx { types, constants, globals: global_expressions, info };
        operations(f, &c, &mut r);
        let body = std::mem::take(&mut f.body);
        f.body = block(body, f, &c, &mut r);
        named(f);
    };
    for (h, f) in functions.iter_mut() {
        fold(f, &info[h]);
    }
    for (i, e) in entry_points.iter_mut().enumerate() {
        fold(&mut e.function, info.get_entry_point(i));
    }
    naga::compact::compact(&mut module, naga::compact::KeepUnused::No);
    validated(&module).map_err(|e| format!("folded: {e}"))?;
    let after = Sizes::of(&module);
    r.statements = before.statements - after.statements;
    r.expressions = before.expressions - after.expressions;
    r.functions = before.functions - after.functions;
    r.declarations = before.declarations - after.declarations;
    Ok((module, r))
}

fn validated(module: &Module) -> Result<ModuleInfo, String> {
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(module).map_err(|e| format!("{e:?}"))
}

/// `f`'s names kept for the expressions it still computes: naga's compaction keeps every
/// named expression, and one whose computation was removed (an emitted value, a call's result)
/// would keep what it names (the called function) or name nothing computed.
fn named(f: &mut Function) {
    let mut emitted = std::collections::HashSet::new();
    walk(&f.body, &mut |s| match s {
        S::Emit(range) => emitted.extend(range.clone()),
        S::Call { result: Some(h), .. } => {
            emitted.insert(*h);
        }
        _ => {}
    });
    let ex = &f.expressions;
    f.named_expressions.retain(|h, _| match ex[*h] {
        E::CallResult(_) => emitted.contains(h),
        E::AtomicResult { .. }
        | E::WorkGroupUniformLoadResult { .. }
        | E::RayQueryProceedResult
        | E::SubgroupBallotResult
        | E::SubgroupOperationResult { .. } => true,
        ref e => e.needs_pre_emit() || emitted.contains(h),
    });
}

/// `visit` called on every statement of `b`, those inside others among them.
pub(super) fn walk(b: &Block, visit: &mut impl FnMut(&S)) {
    for s in b.iter() {
        visit(s);
        match s {
            S::Block(b) => walk(b, visit),
            S::If { accept, reject, .. } => {
                walk(accept, visit);
                walk(reject, visit);
            }
            S::Switch { cases, .. } => cases.iter().for_each(|c| walk(&c.body, visit)),
            S::Loop { body, continuing, .. } => {
                walk(body, visit);
                walk(continuing, visit);
            }
            _ => {}
        }
    }
}

/// The sizes [`Removed`] counts.
struct Sizes {
    statements: usize,
    expressions: usize,
    functions: usize,
    declarations: usize,
}

impl Sizes {
    fn of(m: &Module) -> Sizes {
        let fs = || m.functions.iter().map(|(_, f)| f).chain(m.entry_points.iter().map(|e| &e.function));
        Sizes {
            statements: fs().map(|f| statements(&f.body)).sum(),
            expressions: fs().map(|f| f.expressions.len()).sum::<usize>() + m.global_expressions.len(),
            functions: m.functions.len(),
            declarations: m.global_variables.len() + m.constants.len() + m.types.len() + m.overrides.len(),
        }
    }
}

/// The statements of `b`, those inside others among them, emits not counted.
fn statements(b: &Block) -> usize {
    b.iter()
        .map(|s| match s {
            S::Emit(_) => 0,
            S::Block(b) => 1 + statements(b),
            S::If { accept, reject, .. } => 1 + statements(accept) + statements(reject),
            S::Switch { cases, .. } => 1 + cases.iter().map(|c| statements(&c.body)).sum::<usize>(),
            S::Loop { body, continuing, .. } => 1 + statements(body) + statements(continuing),
            _ => 1,
        })
        .sum()
}

/// What a function's folds read besides it.
struct Ctx<'a> {
    types: &'a UniqueArena<Type>,
    constants: &'a Arena<Constant>,
    globals: &'a Arena<E>,
    info: &'a FunctionInfo,
}

/// A known value: its lanes (one for a scalar).
type Val = Vec<L>;

/// The value of `h` of `ex` where the values written in decide it; a local variable's load is
/// asked of `local`.
fn eval(c: &Ctx, ex: &Arena<E>, h: Handle<E>, local: &dyn Fn(Handle<LocalVariable>) -> Option<Val>) -> Option<Val> {
    let at = |h| eval(c, ex, h, local);
    Some(match ex[h] {
        E::Literal(l) => vec![l],
        E::Constant(k) => eval(c, c.globals, c.constants[k].init, &|_| None)?,
        E::ZeroValue(ty) => match c.types[ty].inner {
            TypeInner::Scalar(s) => vec![L::zero(s)?],
            TypeInner::Vector { size, scalar } => vec![L::zero(scalar)?; size as usize],
            _ => return None,
        },
        E::Splat { size, value } => match at(value)?[..] {
            [l] => vec![l; size as usize],
            _ => return None,
        },
        E::Compose { ty, ref components } => match c.types[ty].inner {
            TypeInner::Vector { .. } => components.iter().map(|&h| at(h)).collect::<Option<Vec<_>>>()?.concat(),
            _ => return None,
        },
        E::Load { pointer } => match ex[pointer] {
            E::LocalVariable(v) => local(v)?,
            _ => return None,
        },
        E::Unary { op, expr } => at(expr)?.into_iter().map(|l| unary(op, l)).collect::<Option<_>>()?,
        E::Binary { op, left, right } => lanes(at(left)?, at(right)?, |a, b| binary(op, a, b))?,
        E::Select { condition, accept, reject } => select(at(condition)?, at(accept)?, at(reject)?)?,
        E::As { expr, kind, convert } => at(expr)?.into_iter().map(|l| cast(l, kind, convert)).collect::<Option<_>>()?,
        _ => return None,
    })
}

/// `select(reject, accept, condition)` lane by lane (a scalar condition chooses whole values).
fn select(cond: Val, accept: Val, reject: Val) -> Option<Val> {
    let n = accept.len().max(reject.len());
    if accept.len() != reject.len() || (cond.len() != 1 && cond.len() != n) {
        return None;
    }
    (0..n)
        .map(|i| match cond[i.min(cond.len() - 1)] {
            L::Bool(true) => Some(accept[i]),
            L::Bool(false) => Some(reject[i]),
            _ => None,
        })
        .collect()
}

/// `f` lane by lane, a scalar standing for each lane of a vector.
fn lanes(a: Val, b: Val, f: impl Fn(L, L) -> Option<L>) -> Option<Val> {
    let n = a.len().max(b.len());
    if a.len() != b.len() && a.len() != 1 && b.len() != 1 {
        return None;
    }
    (0..n).map(|i| f(a[i.min(a.len() - 1)], b[i.min(b.len() - 1)])).collect()
}

fn unary(op: U, l: L) -> Option<L> {
    Some(match (op, l) {
        (U::Negate, L::I32(x)) => L::I32(x.wrapping_neg()),
        (U::Negate, L::I64(x)) => L::I64(x.wrapping_neg()),
        (U::Negate, L::F32(x)) => L::F32(-x),
        (U::LogicalNot, L::Bool(x)) => L::Bool(!x),
        (U::BitwiseNot, L::I32(x)) => L::I32(!x),
        (U::BitwiseNot, L::U32(x)) => L::U32(!x),
        (U::BitwiseNot, L::I64(x)) => L::I64(!x),
        (U::BitwiseNot, L::U64(x)) => L::U64(!x),
        _ => return None,
    })
}

/// A float the device compares as written: not subnormal (it may flush it), not NaN.
fn plain(x: f32) -> bool {
    x == 0.0 || x.is_normal() || x.is_infinite()
}

macro_rules! integers {
    ($op:expr, $x:expr, $y:expr, $w:ident) => {
        match $op {
            B::Add => L::$w($x.wrapping_add($y)),
            B::Subtract => L::$w($x.wrapping_sub($y)),
            B::Multiply => L::$w($x.wrapping_mul($y)),
            B::And => L::$w($x & $y),
            B::InclusiveOr => L::$w($x | $y),
            B::ExclusiveOr => L::$w($x ^ $y),
            B::Equal => L::Bool($x == $y),
            B::NotEqual => L::Bool($x != $y),
            B::Less => L::Bool($x < $y),
            B::LessEqual => L::Bool($x <= $y),
            B::Greater => L::Bool($x > $y),
            B::GreaterEqual => L::Bool($x >= $y),
            _ => return None,
        }
    };
}

/// `a op b` as the device computes it, where that is exactly known.
fn binary(op: B, a: L, b: L) -> Option<L> {
    let shift = |s: u32| match op {
        B::ShiftLeft | B::ShiftRight => Some(s),
        _ => None,
    };
    Some(match (a, b) {
        (L::I32(x), L::I32(y)) => integers!(op, x, y, I32),
        (L::U32(x), L::U32(y)) if shift(y).is_none() => integers!(op, x, y, U32),
        (L::I64(x), L::I64(y)) => integers!(op, x, y, I64),
        (L::U64(x), L::U64(y)) => integers!(op, x, y, U64),
        // WGSL shifts by the amount modulo the width, as Rust's wrapping shifts do.
        (L::I32(x), L::U32(s)) => {
            L::I32(if op == B::ShiftLeft { x.wrapping_shl(shift(s)?) } else { x.wrapping_shr(shift(s)?) })
        }
        (L::U32(x), L::U32(s)) => L::U32(if op == B::ShiftLeft { x.wrapping_shl(s) } else { x.wrapping_shr(s) }),
        (L::Bool(x), L::Bool(y)) => match op {
            B::LogicalAnd | B::And => L::Bool(x && y),
            B::LogicalOr | B::InclusiveOr => L::Bool(x || y),
            B::Equal => L::Bool(x == y),
            B::NotEqual => L::Bool(x != y),
            _ => return None,
        },
        (L::F32(x), L::F32(y)) if plain(x) && plain(y) => match op {
            B::Equal => L::Bool(x == y),
            B::NotEqual => L::Bool(x != y),
            B::Less => L::Bool(x < y),
            B::LessEqual => L::Bool(x <= y),
            B::Greater => L::Bool(x > y),
            B::GreaterEqual => L::Bool(x >= y),
            _ => return None,
        },
        _ => return None,
    })
}

/// An integer or boolean `l` as `kind`: a conversion of the same width or a bitcast.
fn cast(l: L, kind: ScalarKind, convert: Option<u8>) -> Option<L> {
    Some(match (l, kind, convert) {
        (L::I32(x), ScalarKind::Sint, None | Some(4)) => L::I32(x),
        (L::I32(x), ScalarKind::Uint, None | Some(4)) => L::U32(x as u32),
        (L::U32(x), ScalarKind::Uint, None | Some(4)) => L::U32(x),
        (L::U32(x), ScalarKind::Sint, None | Some(4)) => L::I32(x as i32),
        (L::Bool(x), ScalarKind::Sint, Some(4)) => L::I32(x as i32),
        (L::Bool(x), ScalarKind::Uint, Some(4)) => L::U32(x as u32),
        (L::Bool(x), ScalarKind::Bool, _) => L::Bool(x),
        _ => return None,
    })
}

/// Whether every lane of `v` is `k`: 0 (zero, false), 1 (one, true) or -1 (all bits set,
/// true).
fn is(v: &Option<Val>, k: i8) -> bool {
    v.as_ref().is_some_and(|v| {
        v.iter().all(|&l| match (l, k) {
            (L::I32(x), _) => x == k as i32,
            (L::I64(x), _) => x == k as i64,
            (L::U32(x), 0 | 1) => x == k as u32,
            (L::U32(x), _) => x == u32::MAX,
            (L::U64(x), 0 | 1) => x == k as u64,
            (L::U64(x), _) => x == u64::MAX,
            (L::Bool(x), _) => x == (k != 0),
            _ => false,
        })
    })
}

/// What an operation becomes.
enum Becomes {
    /// The value of this operand.
    Operand(Handle<E>),
    /// The value of this constant operand (whatever the other).
    Constant(Handle<E>),
}

/// Integer and boolean operations decided by an operand, and choices on a constant, folded in
/// place: the expression becomes a copy of the operand where that is a value needing no
/// computation, else a conversion of the operand to its own type (which no back end computes:
/// naga's SPIR-V drops it), or a splat of it where the operation spreads a scalar over a
/// vector.
fn operations(f: &mut Function, c: &Ctx, r: &mut Removed) {
    let handles: Vec<_> = f.expressions.iter().map(|(h, _)| h).collect();
    let none = |_| None;
    for h in handles {
        let ex = &f.expressions;
        let shape = |h: Handle<E>| c.info[h].ty.inner_with(c.types);
        let becomes = match ex[h] {
            E::Binary { op, left, right } => {
                let whole = matches!(shape(h), TypeInner::Scalar(s) | TypeInner::Vector { scalar: s, .. }
                    if matches!(s.kind, ScalarKind::Sint | ScalarKind::Uint | ScalarKind::Bool));
                let (a, b) = (eval(c, ex, left, &none), eval(c, ex, right, &none));
                let (l, rt) = (Becomes::Operand(left), Becomes::Operand(right));
                let (lk, rk) = (Becomes::Constant(left), Becomes::Constant(right));
                match op {
                    _ if !whole => None,
                    B::Add | B::InclusiveOr | B::ExclusiveOr if is(&b, 0) => Some(l),
                    B::Add | B::InclusiveOr | B::ExclusiveOr if is(&a, 0) => Some(rt),
                    B::Subtract | B::ShiftLeft | B::ShiftRight if is(&b, 0) => Some(l),
                    B::Multiply | B::Divide if is(&b, 1) => Some(l),
                    B::Multiply if is(&a, 1) => Some(rt),
                    B::Multiply | B::And | B::LogicalAnd if is(&b, 0) => Some(rk),
                    B::Multiply | B::And | B::LogicalAnd if is(&a, 0) => Some(lk),
                    B::And | B::LogicalAnd if is(&b, -1) => Some(l),
                    B::And | B::LogicalAnd if is(&a, -1) => Some(rt),
                    B::LogicalOr if is(&b, 0) => Some(l),
                    B::LogicalOr if is(&a, 0) => Some(rt),
                    B::InclusiveOr | B::LogicalOr if is(&b, -1) => Some(rk),
                    B::InclusiveOr | B::LogicalOr if is(&a, -1) => Some(lk),
                    _ => None,
                }
            }
            E::Select { condition, accept, reject } => match eval(c, ex, condition, &none).as_deref() {
                Some([L::Bool(true)]) => Some(Becomes::Operand(accept)),
                Some([L::Bool(false)]) => Some(Becomes::Operand(reject)),
                _ => None,
            },
            _ => None,
        };
        let Some(becomes) = becomes else { continue };
        let (mut y, constant) = match becomes {
            Becomes::Operand(y) => (y, false),
            Becomes::Constant(y) => (y, true),
        };
        // An operand that is itself another converted to its own type stands for that other.
        while let E::As { expr, convert: Some(_), .. } = ex[y]
            && shape(expr) == shape(y)
        {
            y = expr;
        }
        let new = match (shape(y), shape(h)) {
            (TypeInner::Scalar(_), &TypeInner::Vector { size, .. }) => E::Splat { size, value: y },
            (a, b) if a != b => continue,
            _ if constant || needs_none(&ex[y]) => ex[y].clone(),
            (&TypeInner::Scalar(s) | &TypeInner::Vector { scalar: s, .. }, _) => {
                E::As { expr: y, kind: s.kind, convert: Some(s.width) }
            }
            _ => continue,
        };
        f.expressions[h] = new;
        r.operations += 1;
    }
}

/// Whether `e` is a value needing no computation: a copy of it stands for it anywhere.
fn needs_none(e: &E) -> bool {
    matches!(e, E::Literal(_) | E::Constant(_) | E::ZeroValue(_) | E::FunctionArgument(_))
}

/// Whether control never goes past `s` in its block.
fn leaves(s: &S) -> bool {
    match s {
        S::Return { .. } | S::Break | S::Continue | S::Kill => true,
        S::Block(b) => b.last().is_some_and(leaves),
        S::If { accept, reject, .. } => accept.last().is_some_and(leaves) && reject.last().is_some_and(leaves),
        _ => false,
    }
}

/// `b` folded: constant branches decided, loops of no trips removed, what follows a statement
/// that leaves the block removed, emits narrowed to the expressions needing them.
fn block(b: Block, f: &Function, c: &Ctx, r: &mut Removed) -> Block {
    let mut out = Block::with_capacity(b.len());
    for (s, span) in b.span_into_iter() {
        match s {
            S::Emit(range) => {
                let mut run: Option<(Handle<E>, Handle<E>)> = None;
                for h in range {
                    if f.expressions[h].needs_pre_emit() {
                        if let Some((a, z)) = run.take() {
                            out.push(S::Emit(naga::Range::new_from_bounds(a, z)), span);
                        }
                    } else {
                        run = Some((run.map_or(h, |(a, _)| a), h));
                    }
                }
                if let Some((a, z)) = run {
                    out.push(S::Emit(naga::Range::new_from_bounds(a, z)), span);
                }
            }
            S::If { condition, accept, reject } => match eval(c, &f.expressions, condition, &|_| None).as_deref() {
                Some(&[L::Bool(taken)]) => {
                    r.branches += 1;
                    for (s, span) in block(if taken { accept } else { reject }, f, c, r).span_into_iter() {
                        out.push(s, span);
                    }
                }
                _ => {
                    let (accept, reject) = (block(accept, f, c, r), block(reject, f, c, r));
                    out.push(S::If { condition, accept, reject }, span)
                }
            },
            S::Loop { body, continuing, break_if } => {
                if no_trips(&body, &continuing, &out, f, c) {
                    r.loops += 1;
                } else {
                    let (body, continuing) = (block(body, f, c, r), block(continuing, f, c, r));
                    out.push(S::Loop { body, continuing, break_if }, span);
                }
            }
            S::Block(inner) => out.push(S::Block(block(inner, f, c, r)), span),
            S::Switch { selector, mut cases } => {
                for case in &mut cases {
                    case.body = block(std::mem::take(&mut case.body), f, c, r);
                }
                out.push(S::Switch { selector, cases }, span);
            }
            s => out.push(s, span),
        }
        if out.last().is_some_and(leaves) {
            break;
        }
    }
    out
}

/// Whether the loop of `body` (and `continuing`) leaves before its first trip: its first
/// statement after emits is a branch leaving it on one side, doing nothing on the other, whose
/// condition at the loop's entry is known to leave. `before` holds the statements preceding the
/// loop in its block.
fn no_trips(body: &Block, continuing: &Block, before: &Block, f: &Function, c: &Ctx) -> bool {
    let Some(S::If { condition, accept, reject }) = body.iter().find(|s| !matches!(s, S::Emit(_))) else {
        return false;
    };
    let breaks = |b: &Block| matches!(b[..], [S::Break]);
    let leave_when = match (breaks(accept), breaks(reject)) {
        (true, false) if reject.is_empty() => true,
        (false, true) if accept.is_empty() => false,
        _ => return false,
    };
    let local = |v| entering(v, [body, continuing], before, f, c);
    eval(c, &f.expressions, *condition, &local).as_deref() == Some(&[L::Bool(leave_when)])
}

/// The value of local variable `v` at the entry of the loop of `looped` (body, continuing): a
/// constant stored just before it (only emits and stores of constants to local variables
/// between), or its declaration's constant where every statement using it as a place is a
/// store or call inside the loop.
fn entering(v: Handle<LocalVariable>, looped: [&Block; 2], before: &Block, f: &Function, c: &Ctx) -> Option<Val> {
    let ex = &f.expressions;
    let none = |_| None;
    for s in before.iter().rev() {
        match *s {
            S::Emit(_) => {}
            S::Store { pointer, value } => match ex[pointer] {
                E::LocalVariable(w) => {
                    let value = eval(c, ex, value, &none)?;
                    if w == v {
                        return Some(value);
                    }
                }
                _ => break,
            },
            _ => break,
        }
    }
    let init = eval(c, ex, f.local_variables[v].init?, &none)?;
    // Every use of a place within `v` by a statement (its uses less those by loads and by
    // places within it), against those by stores and calls in the loop.
    let mut by_expressions = vec![0usize; ex.len()];
    for (_, e) in ex.iter() {
        if let E::Load { pointer: p } | E::Access { base: p, .. } | E::AccessIndex { base: p, .. } = *e {
            by_expressions[p.index()] += 1;
        }
    }
    let all: usize = ex
        .iter()
        .filter(|&(p, _)| root(ex, p) == Some(v))
        .map(|(p, _)| c.info[p].ref_count.saturating_sub(by_expressions[p.index()]))
        .sum();
    (all == looped.iter().map(|b| placed(b, ex, v)).sum::<usize>()).then_some(init)
}

/// The local variable a place is within.
fn root(ex: &Arena<E>, p: Handle<E>) -> Option<Handle<LocalVariable>> {
    match ex[p] {
        E::LocalVariable(v) => Some(v),
        E::Access { base, .. } | E::AccessIndex { base, .. } => root(ex, base),
        _ => None,
    }
}

/// The stores into, and call arguments being, places within `v` in `b`.
fn placed(b: &Block, ex: &Arena<E>, v: Handle<LocalVariable>) -> usize {
    b.iter()
        .map(|s| match s {
            S::Store { pointer, .. } => usize::from(root(ex, *pointer) == Some(v)),
            S::Call { arguments, .. } => arguments.iter().filter(|&&a| root(ex, a) == Some(v)).count(),
            S::Block(b) => placed(b, ex, v),
            S::If { accept, reject, .. } => placed(accept, ex, v) + placed(reject, ex, v),
            S::Switch { cases, .. } => cases.iter().map(|k| placed(&k.body, ex, v)).sum(),
            S::Loop { body, continuing, .. } => placed(body, ex, v) + placed(continuing, ex, v),
            _ => 0,
        })
        .sum()
}
