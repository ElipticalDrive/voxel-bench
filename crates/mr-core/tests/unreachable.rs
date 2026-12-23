//! Where a refusal saying only "cannot be reached here" ([`mr_core::Invalid::unreachable`]) can
//! arise. Such a refusal leaves a check unchecked instead of failed, so a place returning it for
//! a fault of the code would hide that fault: every place of the product's source that makes one
//! (or makes an `Invalid` by hand, which may set the flag) is listed here, with why it may.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The places allowed, as (file, the line's text): a device that cannot be opened (any back
/// end: `compile::not_opened`, called where a device is opened, refuses as a fault under
/// `MR_REQUIRE_GPU=1`), a capability the device lacks (`wgsl`: hardware ray queries), the
/// constructors themselves and the worker's decoding of a refusal made in its process.
const ALLOWED: &[(&str, &str)] = &[
    ("crates/mr-core/src/compile/failure.rs", "Invalid { at: at.to_string(), reason: reason.to_string(), unreachable: false, unfit: false, parts_not_given: false }"),
    ("crates/mr-core/src/compile/failure.rs", "Invalid { unreachable: true, ..Invalid::new(at, reason) }"),
    ("crates/mr-core/src/compile/failure.rs", "Invalid { unfit: true, ..Invalid::new(at, reason) }"),
    ("crates/mr-core/src/compile/failure.rs", "Invalid { parts_not_given: true, ..Invalid::unfit(at, reason) }"),
    ("crates/mr-core/src/compile/failure.rs", "false => Invalid::unreachable(device, why),"),
    ("crates/mr-core/src/compile/nodes.rs", "let backend = (api.open)(device).map_err(|err| super::not_opened(device, name, err))?;"),
    ("crates/mr-parts/apis/wgsl/mod.rs", "return Err(Invalid::unreachable(plan.name(n, f), \"this device offers no hardware ray queries\"));"),
    ("crates/mr-core/src/worker.rs", "Ok(Invalid { at, reason, unreachable: m.u32()? != 0, unfit: m.u32()? != 0, parts_not_given: m.u32()? != 0 })"),
];

/// What makes an unreachable refusal, or an `Invalid` by hand.
const MAKERS: &[&str] = &["Invalid::unreachable(", "not_opened(", "Invalid {", "unreachable = true", "unreachable: true"];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = e.file_name();
        if p.is_dir() {
            if !["tests", "target", "mr-testing"].contains(&name.to_str().unwrap_or_default()) {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Every place of the product's source (not its tests) making an unreachable refusal, or an
/// `Invalid` by hand, is one listed in [`ALLOWED`]: a new one fails until listed with its reason.
#[test]
fn an_unreachable_refusal_arises_only_where_listed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![];
    sources(&root.join("crates"), &mut files);
    let mut found = BTreeSet::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let mut in_tests = false;
        for line in text.lines().map(str::trim) {
            in_tests |= line.starts_with("mod tests");
            let made = MAKERS.iter().any(|m| line.contains(m));
            let declared = line.starts_with("//") || line.contains("fn ") || line.starts_with("impl ") || line.starts_with("pub struct ");
            if made && !declared && !in_tests {
                found.insert((rel.clone(), line.to_string()));
            }
        }
    }
    let allowed: BTreeSet<_> = ALLOWED.iter().map(|(f, l)| (f.to_string(), l.to_string())).collect();
    let new: Vec<_> = found.difference(&allowed).collect();
    let gone: Vec<_> = allowed.difference(&found).collect();
    assert!(new.is_empty(), "places making an unreachable refusal (or an Invalid by hand) not listed with why they may: {new:#?}");
    assert!(gone.is_empty(), "listed places no longer found (list them anew): {gone:#?}");
}
