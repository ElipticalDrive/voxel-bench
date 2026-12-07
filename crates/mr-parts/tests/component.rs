//! The rules the library-walking tests ask of every part, asked of one part alone, in seconds,
//! by `scripts/check.py component NAME` (`MR_CHECK_COMPONENT=NAME`; ignored by the whole run,
//! whose binding, reference and state tests ask the same of every part):
//! - its directory keeps the naming rule of `binding.rs` (its files name no part they may not
//!   name; no file outside it names it);
//! - the library takes it (no refusal of [`mr_core::meta`], no state read undeclared);
//! - its WGSL is well formed: directive lines (`$if`, `$with`, `$holds`, `$else`, `$end`) alone
//!   on their lines, known and balanced; no name it declares is a builtin function's or a
//!   reserved word; it parses (WGSL's grammar, the `$` forms stood in for by names).
//!
//! The lint of the WGSL is tried on planted code too (the tests not ignored).
//!
//! Not ignored, over the whole library: the lint; every top-level WGSL name of the edge types
//! and the prelude declared once, none a builtin's or a keyword; every top-level name of a
//! component's WGSL written `$self.NAME`; a new value of a subtype taken with its reference
//! (a planted reference and technique of it, no type touched), one no reference states refused.
mod naming;

use std::collections::BTreeSet;

/// The part `MR_CHECK_COMPONENT` names, as (kind directory, name).
fn asked() -> (&'static str, String) {
    let name = std::env::var("MR_CHECK_COMPONENT").expect("MR_CHECK_COMPONENT names a part");
    let root = naming::root();
    let kind = ["components", "nodes", "edges", "apis", "worlds"]
        .into_iter()
        .find(|k| root.join(naming::PARTS).join(k).join(&name).join("mod.rs").is_file())
        .unwrap_or_else(|| panic!("`{name}`: no directory crates/mr-parts/*/{name}/mod.rs"));
    (kind, name)
}

#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn its_directory_keeps_the_naming_rule() {
    let (kind, name) = asked();
    let v = naming::violations_of(&naming::root(), Some((kind, &name)));
    assert!(v.is_empty(), "{kind}/{name}: the naming rule of binding.rs:\n{}", v.join("\n"));
}

#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn the_library_takes_it() {
    let (kind, name) = asked();
    if kind != "components" {
        return;
    }
    let lib = mr_parts::library();
    let c = lib.component(&name).unwrap_or_else(|| panic!("`{name}` is in no library"));
    if let Some(why) = mr_core::meta::refusal(&lib, &name, &c) {
        panic!("{name}: the library refuses it: {why}");
    }
    let mine = format!("`{name}`");
    let refused: Vec<String> = mr_core::meta::refused(&lib).into_iter().filter(|r| r.contains(&mine)).collect();
    assert!(refused.is_empty(), "{name}: the library refuses:\n{}", refused.join("\n"));
    for (n, r) in mr_core::check::undeclared_state_reads(&lib) {
        if n == name {
            match r {
                Err(why) => panic!("{name}: reads its state without declaring it: {why}"),
                Ok(mr_core::known::StateReads::NotCovered(why)) => println!("{name}: state reads not covered: {why}"),
                Ok(_) => {}
            }
        }
    }
}

#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn its_wgsl_is_well_formed() {
    let (kind, name) = asked();
    if kind != "components" {
        return;
    }
    let lib = mr_parts::library();
    let c = lib.component(&name).unwrap_or_else(|| panic!("`{name}` is in no library"));
    let mut found = vec![];
    let text = text_api(&lib);
    for (i, (_, code)) in c.code.iter().filter(|(api, _)| *api == text).enumerate() {
        found.extend(lint(code).into_iter().map(|e| format!("its WGSL #{i}: {e}")));
    }
    assert!(found.is_empty(), "{name}:\n{}", found.join("\n"));
}

/// Per port of the node type of the component named, whose type states parts: the parts each
/// component of the type gives on that port (an output's `gives`, and `carries` an input's
/// parts) or reads (an input's `reads`), components giving the same set together. Printed for
/// `scripts/new_component.py`, which shows them to the one writing a technique of the type.
#[test]
#[ignore = "run by `scripts/new_component.py NAME --like PATTERN`"]
fn the_parts_of_its_type() {
    let (kind, name) = asked();
    if kind != "components" {
        return;
    }
    let lib = mr_parts::library();
    let made = lib.made();
    let part = made.part(&name).unwrap_or_else(|| panic!("`{name}` is in no library"));
    let Some(ty) = made.type_name(part) else {
        return println!("parts: `{name}` is of no node type");
    };
    // (input?, port name, the parts its type states, the set each component gives or reads).
    type Ports<'a> = Vec<(bool, &'a str, Vec<&'a str>, Vec<(String, &'a str)>)>;
    let mut ports: Ports = vec![];
    for q in made.of_type(ty) {
        let sides = [(true, &q.component.inputs), (false, &q.component.outputs)];
        for (input, p) in sides.into_iter().flat_map(|(i, ps)| ps.iter().map(move |p| (i, p))) {
            let Some(parts) = &p.parts else { continue };
            let set: Vec<String> = if input {
                p.reads.iter().map(|(r, f)| f.map_or(r.to_string(), |f| format!("{r} (with {})", f.name))).collect()
            } else {
                let carried = p.carries.iter().map(|c| format!("those `{c}` holds"));
                p.gives.iter().map(|g| g.to_string()).chain(carried).collect()
            };
            let set = if set.is_empty() { "none".to_string() } else { set.join(", ") };
            match ports.iter_mut().find(|(i, n, ..)| *i == input && *n == p.name) {
                Some((.., by)) => by.push((set, q.name)),
                None => {
                    let stated = parts.parts.iter().map(|t| t.name).collect();
                    ports.push((input, p.name, stated, vec![(set, q.name)]));
                }
            }
        }
    }
    if ports.is_empty() {
        println!("parts: no port of node type `{ty}` states parts");
    }
    for (input, port, stated, by) in ports {
        let mut sets: Vec<(String, Vec<&str>)> = vec![];
        for (set, who) in by {
            match sets.iter_mut().find(|(s, _)| *s == set) {
                Some((_, w)) => w.push(who),
                None => sets.push((set, vec![who])),
            }
        }
        let verb = if input { "reads" } else { "gives" };
        let said: Vec<String> = sets.iter().map(|(s, w)| format!("{verb} {s}: {}", w.join(" "))).collect();
        let side = if input { "input" } else { "output" };
        println!("parts: {ty} {side} `{port}` (parts {}): {}", stated.join(", "), said.join("; "));
    }
}

/// The library's API of code given as text (WGSL), by its facts (this file names no API).
fn text_api(lib: &mr_core::Library) -> &'static str {
    lib.apis().iter().find(|(_, a)| !a.facts.native).expect("an API of text code").0
}

/// What every shader starts with (the wgsl part's prelude, the core's shared values and the far value).
const PRELUDE: &str = concat!(
    "struct Ray { origin: vec3<f32>, dir: vec3<f32> }\nstruct Vec3 { x: f32, y: f32, z: f32 }\nalias Rgb = Vec3;\n",
    "const FAR: f32 = ",
    mr_parts::far!(),
    ";\n",
    "// floor(v) as an integer kept within lo ..= hi (a cell coordinate within a range).\n",
    "fn floor_within(v: f32, lo: i32, hi: i32) -> i32 { return clamp(i32(floor(v)), lo, hi); }\n"
);

/// WGSL's builtin functions and the words it reserves that a helper might take as a name.
const BUILTINS: &[&str] = &[
    "abs", "acos", "acosh", "all", "any", "arrayLength", "asin", "asinh", "atan", "atan2", "atanh", "bitcast",
    "ceil", "clamp", "cos", "cosh", "countLeadingZeros", "countOneBits", "countTrailingZeros", "cross", "degrees",
    "determinant", "distance", "dot", "dot4I8Packed", "dot4U8Packed", "exp", "exp2", "extractBits", "faceForward",
    "firstLeadingBit", "firstTrailingBit", "floor", "fma", "fract", "frexp", "insertBits", "inverseSqrt", "ldexp",
    "length", "log", "log2", "max", "min", "mix", "modf", "normalize", "pow", "quantizeToF16", "radians", "reflect",
    "refract", "reverseBits", "round", "saturate", "select", "sign", "sin", "sinh", "smoothstep", "sqrt", "step",
    "tan", "tanh", "transpose", "trunc", "pack4x8snorm", "pack4x8unorm", "pack2x16snorm", "pack2x16unorm",
    "pack2x16float", "unpack4x8snorm", "unpack4x8unorm", "unpack2x16snorm", "unpack2x16unorm", "unpack2x16float",
    "storageBarrier", "workgroupBarrier", "atomicLoad", "atomicStore", "atomicAdd", "atomicMin", "atomicMax",
    "atomicOr", "atomicAnd", "atomicXor", "atomicExchange", "atomicCompareExchangeWeak", "atomicSub",
    "textureLoad", "textureStore", "textureSample", "textureDimensions", "f32", "i32", "u32", "f16", "bool",
    "vec2", "vec3", "vec4", "mat2x2", "mat3x3", "mat4x4", "array", "ptr", "atomic", "sampler", "texture",
    "as", "async", "await", "become", "class", "do", "enum", "final", "goto", "impl", "in", "macro", "match",
    "mod", "move", "mut", "new", "null", "of", "override", "priv", "pub", "ref", "self", "static", "super",
    "this", "throw", "try", "type", "typedef", "union", "unsafe", "use", "virtual", "where", "yield",
];

/// The problems of one WGSL text of a component: malformed directive lines, declared names a
/// builtin or reserved word has, and its first syntax error.
fn lint(code: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0i64;
    for (n, line) in code.lines().enumerate() {
        let t = line.trim();
        let at = |what: String| format!("line {}: {what}: `{t}`", n + 1);
        if let Some(rest) = t.strip_prefix('$') {
            let word: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
            let after = &rest[word.len()..];
            let bare = after.is_empty() || after.starts_with(char::is_whitespace);
            match word.as_str() {
                "if" | "holds" if bare && !after.trim().contains('.') => out.push(at("not `$if PORT.NAME` / `$holds PORT.PART`".into())),
                "with" if bare && after.trim().is_empty() => out.push(at("`$with` names no feature".into())),
                "else" | "end" if !after.trim().is_empty() => out.push(at(format!("`${word}` stands alone on its line"))),
                "if" | "holds" | "with" | "else" | "end" => {}
                _ if bare => out.push(at(format!("`${word}` is no directive (`$if`, `$with`, `$holds`, `$else`, `$end`)"))),
                _ => {}
            }
        } else if ["$if ", "$holds ", "$with "].iter().any(|d| t.contains(d)) || t.ends_with("$else") || t.ends_with("$end") {
            out.push(at("a directive stands at the start of its own line".into()));
        }
        // At module scope a builtin's name is taken (a local may shadow one).
        let plain = uncomment(line);
        if depth == 0 {
            for name in declared(&plain) {
                if BUILTINS.contains(&name.as_str()) {
                    out.push(at(format!("declares `{name}` at module scope, a builtin's or reserved name")));
                }
            }
        }
        depth += plain.matches('{').count() as i64 - plain.matches('}').count() as i64;
    }
    // Every combination is resolved by one function; all on and all off cover the nesting.
    for on in [true, false] {
        match mr_core::chosen(code, |_, _| on, |_| on, |_, _| on) {
            Err(e) => out.push(format!("directives: {e}")),
            Ok(resolved) => {
                if let Some(e) = syntax_error(&resolved) {
                    out.push(format!("{e} (with every choice {})", if on { "taken" } else { "left" }));
                }
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

fn uncomment(line: &str) -> String {
    line.split("//").next().unwrap_or_default().to_string()
}

/// The names `line` declares: after `fn`, `let`, `var` (`var<...>`), `const`, `struct`,
/// `alias`. Names written with `$` are the system's.
fn declared(line: &str) -> Vec<String> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let words: Vec<&str> = line.split(|c: char| !ident(c) && c != '$' && c != '<' && c != '>').filter(|w| !w.is_empty()).collect();
    let mut out = vec![];
    for w in words.windows(2) {
        let kw = w[0].split('<').next().unwrap_or_default();
        if ["fn", "let", "var", "const", "struct", "alias"].contains(&kw) && !w[1].starts_with('$') {
            out.push(w[1].trim_end_matches(['<', '>']).to_string());
        }
    }
    out
}

/// The text's `$` forms stood in for: literals where WGSL needs one (`$knob.K` a float,
/// `$len.K`, `$count.P` and `$boxes.K` an integer, `$bound.P` a bool), else a name made of the
/// form's words (`$self.query.cast` → `S_self_query_cast`), which WGSL takes wherever a name of
/// a function, variable or type stands.
fn stood_in(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let len = tail.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).unwrap_or(tail.len());
        let form = tail[..len].trim_end_matches('.');
        let first = form.split('.').next().unwrap_or_default();
        out.push_str(&match first {
            "knob" => "1.0".to_string(),
            "len" | "count" | "boxes" => "1u".to_string(),
            "bound" => "true".to_string(),
            _ => format!("S_{}", form.replace('.', "_")),
        });
        rest = &tail[form.len()..];
    }
    out.push_str(rest);
    out
}

/// naga's parser of a text language, its module given as a bare word: the binding rule reads
/// `::NAME` as naming the part `NAME`, and naga's module is not the API part of that name.
macro_rules! front_end {
    ($language:ident) => {
        naga::front::$language::parse_str
    };
}

/// The first error of WGSL's grammar in `resolved` (directives resolved), if any. naga parses
/// the whole text before it resolves names, so a name not found (a stand-in, or one the
/// system declares) means the grammar held; any other error is said.
fn syntax_error(resolved: &str) -> Option<String> {
    let text = format!("{PRELUDE}{}", stood_in(resolved));
    let e = front_end!(wgsl)(&text).err()?;
    let message = e.message().to_string();
    let unresolved = ["no definition in scope for identifier", "unknown type", "unknown scalar type"];
    if unresolved.iter().any(|u| message.starts_with(u)) {
        return None;
    }
    let line = e.location(&text).map_or(0, |l| l.line_number as usize).saturating_sub(PRELUDE.lines().count());
    let shown = resolved.lines().nth(line.saturating_sub(1)).unwrap_or_default().trim();
    Some(format!("does not parse: {message} (resolved line {line}: `{shown}`)"))
}

/// Code that a planted mistake breaks, one each.
const PLANTED: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    let lo = $volume.bounds_min();
$if volume.empty
    if ($volume.empty(lo, lo + vec3<i32>(4))) { return miss; }
$end
    let k = $knob.step * f32($len.0);
    if ($bound.volume && k > 0.0) { return miss; }
    return miss;
}
";

#[test]
fn well_formed_wgsl_passes_the_lint() {
    assert_eq!(lint(PLANTED), Vec::<String>::new());
}

#[test]
fn each_planted_mistake_is_found() {
    let cases = [
        ("$if volume.empty", "$if volume", "not `$if PORT.NAME`"),
        ("$end\n", "$end x\n", "stands alone"),
        ("$end\n", "", "`$if` without `$end`"),
        ("\nfn $self", "\nfn abs(x: f32) -> f32 { return x; }\nfn $self", "builtin"),
        ("    let lo = $volume.bounds_min();", "    let lo = ;", "does not parse"),
        ("$if volume.empty\n", "    let x = 1; $holds volume.empty\n", "stands at the start"),
        ("    return miss;\n}", "    return miss;\n", "does not parse"),
        ("$if volume.empty", "$iff volume.empty", "no directive"),
    ];
    for (from, to, said) in cases {
        let code = PLANTED.replacen(from, to, 1);
        let found = lint(&code);
        assert!(found.iter().any(|f| f.contains(said)), "`{to}` planted: {found:?}, not `{said}`");
    }
}

/// The lint holds for every component of the library (so a new one's finding is its own).
#[test]
fn every_components_wgsl_passes_the_lint() {
    let lib = mr_parts::library();
    let mut found = vec![];
    let text = text_api(&lib);
    for &(name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        for (_, code) in c.code.iter().filter(|(api, _)| *api == text) {
            found.extend(lint(code).into_iter().map(|e| format!("{name}: {e}")));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// WGSL's keywords, which no name may be.
const KEYWORDS: &[&str] = &[
    "alias", "break", "case", "const", "const_assert", "continue", "continuing", "default", "diagnostic",
    "discard", "else", "enable", "false", "fn", "for", "if", "let", "loop", "override", "requires", "return",
    "struct", "switch", "true", "var", "while",
];

/// The top-level names WGSL text `code` declares (after `fn`, `struct`, `const`, `var`,
/// `alias`, `override`), as written (`$self.NAME` too), with every directive's choice taken and
/// with every one left.
fn top_level(code: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for on in [true, false] {
        let Ok(resolved) = mr_core::chosen(code, |_, _| on, |_| on, |_, _| on) else { continue };
        // Comments, what braces hold and `var`'s address space dropped.
        let mut plain = String::new();
        let mut depth = 0i64;
        for line in resolved.lines() {
            for ch in uncomment(line).chars() {
                match ch {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ if depth == 0 => plain.push(ch),
                    _ => {}
                }
            }
            plain.push('\n');
        }
        while let Some(i) = plain.find("var<") {
            let end = plain[i..].find('>').map_or(plain.len(), |e| i + e + 1);
            plain.replace_range(i..end, "var ");
        }
        let token = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '.';
        let words: Vec<&str> = plain.split(|c: char| !token(c)).filter(|w| !w.is_empty()).collect();
        for w in words.windows(2) {
            if ["fn", "struct", "const", "var", "alias", "override"].contains(&w[0]) && !out.iter().any(|n| n == w[1]) {
                out.push(w[1].to_string());
            }
        }
    }
    out
}

/// Every edge type's WGSL declarations (each set of parts its type may hold, too) and the
/// prelude's share one namespace in every shader: each top-level name is declared by one text
/// (texts alike are one: a shader holds each once), and none is a builtin's or a keyword.
#[test]
fn every_top_level_wgsl_name_of_the_edge_types_and_the_prelude_is_declared_once() {
    let lib = mr_parts::library();
    let text = text_api(&lib);
    // Each declaration text with its declarers.
    let mut texts: Vec<(&str, Vec<String>)> = vec![(PRELUDE, vec!["the prelude".into()])];
    for &(name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        for p in c.inputs.iter().chain(&c.outputs) {
            let mut ports = vec![p.clone()];
            if let Some(parts) = &p.parts {
                ports.extend((1..1u32 << parts.parts.len()).map(|held| (parts.variant)(held)));
            }
            for q in &ports {
                let who = format!("edge type `{}`", q.ty_name);
                for d in q.decls(text).into_iter().filter(|d| !d.trim().is_empty()) {
                    match texts.iter_mut().find(|(t, _)| *t == d) {
                        Some((_, by)) if by.contains(&who) => {}
                        Some((_, by)) => by.push(who.clone()),
                        None => texts.push((d, vec![who.clone()])),
                    }
                }
            }
        }
    }
    // Each name with the declarers of every text declaring it.
    let mut names: Vec<(String, Vec<String>)> = vec![];
    for (t, by) in &texts {
        for n in top_level(t) {
            let by = by.join(", ");
            match names.iter_mut().find(|(m, _)| *m == n) {
                Some((_, all)) => all.push(by),
                None => names.push((n, vec![by])),
            }
        }
    }
    let mut found = vec![];
    for (n, by) in &names {
        if by.len() > 1 {
            found.push(format!("`{n}` is declared by more than one text: by {}", by.join("; by ")));
        }
        if BUILTINS.contains(&n.as_str()) || KEYWORDS.contains(&n.as_str()) {
            found.push(format!("`{n}`, declared by {}, is a builtin's name or a keyword", by.join("; by ")));
        }
    }
    assert!(names.len() > 3, "the walk found only {} names", names.len());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Every top-level name of a component's WGSL is written `$self.NAME` (rewritten per node, so
/// two nodes of one component, or two components, never collide).
#[test]
fn every_top_level_name_of_a_components_wgsl_is_its_own() {
    let lib = mr_parts::library();
    let text = text_api(&lib);
    let mut found = vec![];
    for &(name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        for (i, (_, code)) in c.code.iter().filter(|(api, _)| *api == text).enumerate() {
            for n in top_level(code).into_iter().filter(|n| !n.starts_with("$self.")) {
                found.push(format!("{name}: its WGSL #{i} declares `{n}` at module scope, not `$self.{n}`"));
            }
        }
    }
    assert!(found.is_empty(), "{} names:\n{}", found.len(), found.join("\n"));
}

/// The names a component's code chooses by are ones it declares: `$with FEATURE` a feature one
/// of its ports is only with or reads a part with, `$holds PORT.PART` a part of the type of
/// its input or output `PORT`, `$if PORT.NAME` an optional function of its input `PORT`'s type
/// (an unknown one would choose a branch silently: `$with` taking it, the others leaving it).
#[test]
fn every_directive_of_a_components_code_names_what_it_declares() {
    let lib = mr_parts::library();
    let mut found = vec![];
    for &(name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        let ports = || c.inputs.iter().chain(&c.outputs);
        let features: BTreeSet<&str> =
            ports().flat_map(|p| p.only_with.iter().map(|f| f.name).chain(p.reads.iter().filter_map(|(_, f)| f.map(|f| f.name)))).collect();
        for (api, code) in &c.code {
            for line in code.lines().map(str::trim) {
                let wrong = if let Some(f) = line.strip_prefix("$with ") {
                    (!features.contains(f.trim())).then(|| format!("no port of it is only with or reads by `{}` (declared: {features:?})", f.trim()))
                } else if let Some((p, part)) = line.strip_prefix("$holds ").and_then(|t| t.trim().split_once('.')) {
                    match ports().find(|q| q.name == p) {
                        None => Some(format!("no input or output `{p}`")),
                        Some(q) => (!q.parts.as_ref().is_some_and(|ps| ps.parts.iter().any(|t| t.name == part))).then(|| format!("the type of `{p}` states no part `{part}`")),
                    }
                } else if let Some((p, f)) = line.strip_prefix("$if ").and_then(|t| t.trim().split_once('.')) {
                    match c.inputs.iter().find(|q| q.name == p) {
                        None => Some(format!("no input `{p}`")),
                        Some(q) => (!q.type_fns.iter().any(|t| t.name == f)).then(|| format!("the type of `{p}` has no optional function `{f}`")),
                    }
                } else {
                    None
                };
                if let Some(w) = wrong {
                    found.push(format!("{name}: its {api} code's `{line}`: {w}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "{} directives:\n{}", found.len(), found.join("\n"));
}

/// Scalar code chosen by what its ports hold is chosen by every port holding parts: built
/// together, it names its types, so a port of a type stating parts that no `$holds` line asks
/// about is taken as holding what another holds, and fails only where the two differ (a
/// natively built reader of a called query holding fewer parts than its hits). Of every
/// component whose scalar code has a `$holds` line: each part of each such input and output is
/// asked about.
#[test]
fn scalar_code_chosen_by_holdings_asks_every_port_holding_parts() {
    let lib = mr_parts::library();
    let mut found = vec![];
    for &(name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        for (_, code) in c.code.iter().filter(|(api, _)| *api == "scalar") {
            let asked: BTreeSet<(&str, &str)> =
                code.lines().filter_map(|l| l.trim().strip_prefix("$holds ")).filter_map(|t| t.trim().split_once('.')).collect();
            if asked.is_empty() {
                continue;
            }
            for p in c.inputs.iter().chain(&c.outputs) {
                for part in p.parts.iter().flat_map(|ps| ps.parts) {
                    if !asked.contains(&(p.name, part.name)) {
                        found.push(format!("{name}: no `$holds {}.{}` in its scalar code", p.name, part.name));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{} parts of ports not asked about:\n{}", found.len(), found.join("\n"));
}

/// The top-level names are found as written, those inside braces not, with each choice of a
/// directive.
#[test]
fn top_level_names_are_found_as_written() {
    let code = "@group(0) @binding($bind.0) var<storage, read_write> $self.cells: array<u32>;\n\
                struct Pair { a: f32, b: f32 }\n\
                const LIMIT: u32 = 4u; // fn not_a_name\n\
                fn $self.step(x: f32) -> f32 {\n    var y = x;\n    let z = y;\n    return z;\n}\n\
                $if input.cast\nfn helper() -> f32 { return 1.0; }\n$else\nalias Other = f32;\n$end\n";
    assert_eq!(top_level(code), ["$self.cells", "Pair", "LIMIT", "$self.step", "helper", "Other"]);
}

/// `c` stating `value` in its metadata field `field`, the rest of it as it is.
fn stating(c: &mr_core::Component, field: &'static str, value: &'static str) -> mr_core::MakeComponent {
    let kept = c.meta.iter().copied().filter(|(f, _)| *f != field);
    let meta: &'static [(&'static str, &'static str)] = Box::leak(kept.chain([(field, value)]).collect::<Vec<_>>().into_boxed_slice());
    let c = mr_core::Component { meta, ..c.clone() };
    mr_core::component_maker(move || c.clone())
}

/// A new value of a subtype arrives with its reference and touches no file of its type: of the
/// first technique with inputs whose type has a subtype field and has references of more than
/// one value of it, planted beside the library (no type changed) a copy of its reference
/// stating a value no part states (first in the library's order) and a copy of the technique
/// stating it. Both are taken, and the copy is checked against the planted reference only,
/// scoring as the technique does against its own; a copy stating a value no reference states
/// is refused naming the value.
#[test]
fn a_new_subtype_value_arrives_with_its_reference() {
    use mr_core::Meaning;
    const NEW: &str = "planted_new";
    const UNDECLARED: &str = "planted_undeclared";
    let lib = mr_parts::library();
    let made = lib.made();
    let subtype_of = |p: &mr_core::meta::Part| made.types[p.ty?].1.form.iter().find(|f| f.subtype).map(|f| f.name);
    let values = |p: &mr_core::meta::Part, field: &str| -> BTreeSet<&'static str> {
        made.parts
            .iter()
            .filter(|q| q.ty == p.ty && q.meaning == Some(Meaning::Reference))
            .filter_map(|q| q.component.meta.iter().find(|(f, _)| *f == field).map(|(_, v)| *v))
            .collect()
    };
    let p = made
        .parts
        .iter()
        .filter(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty())
        .find(|p| subtype_of(p).is_some_and(|f| values(p, f).len() > 1))
        .expect("a technique of a type with references of several values of a subtype");
    let field = subtype_of(p).unwrap();
    let reference = mr_core::check::policy(&lib, &p.component, None).expect("referenced").reference;
    let r = lib.component(reference).unwrap();
    println!("{}: `{field}` of {:?}, reference {reference}", p.name, values(p, field));
    let mut planted = lib.clone();
    planted.components_mut().insert(0, ("reference_b", stating(&r, field, NEW)));
    planted.components_mut().push(("technique_b", stating(&p.component, field, NEW)));
    let types = |l: &mr_core::Library| l.types().iter().map(|(n, f)| (*n, *f as usize)).collect::<Vec<_>>();
    assert_eq!(types(&planted), types(&lib), "no node type changed");
    assert_eq!(mr_core::meta::refused(&planted), Vec::<String>::new());
    let sampling = mr_core::check::Sampling { seeds: vec![1], frames: 1, ways: 1 };
    let (own, b) = (mr_core::check::check(&planted, p.name, &sampling), mr_core::check::check(&planted, "technique_b", &sampling));
    assert!(!b.is_empty() && b.len() == own.len(), "{} scores against {}", b.len(), own.len());
    for (own, b) in own.iter().zip(&b) {
        println!("{own}\n{b}");
        assert_eq!((own.reference.as_str(), b.reference.as_str()), (reference, "reference_b"));
        let ideal = |s: &mr_core::check::Score| s.outcome.as_ref().ok().map(|i| (i.equal, i.total));
        assert_eq!(ideal(b), ideal(own), "{b} against {own}");
    }
    let compared = |s: &mr_core::check::Score| s.outcome.as_ref().is_ok_and(|i| i.total > 0);
    assert!(b.iter().any(compared), "technique_b compared nothing");
    planted.components_mut().push(("technique_c", stating(&p.component, field, UNDECLARED)));
    let c = planted.component("technique_c").unwrap();
    let why = mr_core::meta::refusal(&planted, "technique_c", &c).expect("refused");
    println!("{why}");
    assert!(why.contains(&format!("`{field}` states `{UNDECLARED}`")) && why.contains(NEW), "{why}");
}
