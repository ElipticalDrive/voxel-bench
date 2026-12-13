//! Every scalar function of every component of the library takes its arguments in the order of
//! its inputs, as the scalar API passes them (the order stands only in the Rust text of the
//! function, so no declaration says it): each component's node `c` of the graph its check makes
//! (`mr_core::check::check_program`, unfused) has the source of its scalar functions' builds
//! written by the scalar API itself (`Backend::sources_of`, the code a fused build is made from), and
//! all of them are type checked by rustc as one crate (`Backend::type_checked`, nothing made or run); a
//! function that does not check is named with its component. A component or function with
//! no source is listed with why, never left out silently.
use mr_core::check::check_program;

#[test]
fn every_scalar_function_takes_its_arguments_in_input_order() {
    let lib = mr_parts::library();
    let backend = mr_testing::fusing_backend(&lib).expect("a native API that fuses");
    let (mut units, mut listed, mut failed) = (vec![], vec![], vec![]);
    for &(name, _) in lib.components() {
        let program = match check_program(&lib, name) {
            Ok(p) => p,
            Err(why) => {
                listed.push(format!("{name}: no graph of its check: {why}"));
                continue;
            }
        };
        let (made, left) = backend.sources_of(program.plan(), "c");
        units.extend(made.into_iter().map(|(f, text)| (format!("{name} ({f})"), text)));
        listed.extend(left.into_iter().map(|(f, why)| format!("{name} ({f}): {why}")));
    }
    failed.extend(backend.type_checked(&units));
    println!("{} functions type checked; not covered ({}):\n{}", units.len(), listed.len(), listed.join("\n"));
    assert!(!units.is_empty());
    let report: Vec<String> = failed.iter().map(|(n, why)| format!("{n}:\n{why}")).collect();
    assert!(failed.is_empty(), "{} functions do not check:\n{}", failed.len(), report.join("\n"));
}
