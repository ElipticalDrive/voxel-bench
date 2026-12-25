//! Every scalar function of every component of the library takes its arguments in the order of
//! its inputs, as the scalar API passes them (the order stands only in the Rust text of the
//! function, so no declaration says it): each component's node `c` of the structure its check makes
//! (`mr_core::check::check_program`, unfused) has the source of its scalar functions' builds
//! written by the scalar API itself (`Backend::sources_of`, the code a fused build is made from), and
//! all of them are type checked by rustc as one crate (`Backend::type_checked`, nothing made or run); a
//! function that does not check is named with its component. A component or function with
//! no source is listed with why, never left out silently.
//!
//! The open functions too, which are built only inside a caller: the structure of each component's
//! check compiled fused as a run makes it (`mr_core::check::fused_check_plan`), every scalar
//! function of every node of it that is not among the unfused ones (the same text is checked
//! once) is type checked in the same way, an open function inside the build of its caller. A
//! failure names the component and the function whose build holds it (`node.function`).
use mr_core::Domain;
use mr_core::check::{check_program, fused_check_plan};
use std::collections::HashSet;

#[test]
fn every_scalar_function_takes_its_arguments_in_input_order() {
    let lib = mr_parts::library();
    let backend = mr_testing::fusing_backend(&lib).expect("a native API that fuses");
    let (mut units, mut listed, mut failed) = (vec![], vec![], vec![]);
    let (mut without, mut open_total) = (0, 0);
    for &(name, _) in lib.components() {
        let program = match check_program(&lib, name) {
            Ok(p) => p,
            Err(why) => {
                without += 1;
                listed.push(format!("{name}: no structure of its check: {why}"));
                continue;
            }
        };
        let (made, left) = backend.sources_of(program.plan(), "c");
        units.extend(made.into_iter().map(|(f, text)| (format!("{name} ({f})"), text)));
        open_total += left.iter().filter(|(_, why)| why.starts_with("open")).count();
        listed.extend(left.into_iter().map(|(f, why)| format!("{name} ({f}): {why}")));
    }
    let unfused = units.len();
    // The same structures fused: what is not yet checked, and the open functions of node `c` built
    // in.
    let mut seen: HashSet<String> = units.iter().map(|(_, text)| text.clone()).collect();
    let (mut fused_failed, mut opens, mut open_listed) = (0, 0, vec![]);
    for &(name, _) in lib.components() {
        let plan = match fused_check_plan(&lib, name) {
            Ok(p) => p,
            Err(why) => {
                fused_failed += 1;
                listed.push(format!("{name}: no fused structure of its check: {why}"));
                continue;
            }
        };
        for node in plan.nodes.iter().map(|n| n.id.clone()) {
            let (made, _) = backend.sources_of(&plan, &node);
            for (f, text) in made {
                if seen.insert(text.clone()) {
                    units.push((format!("{name} ({f})"), text));
                }
            }
        }
        // The open functions of node `c` an inlined read of a fused function calls.
        let inlined: HashSet<(usize, usize)> = plan.inline.iter().filter_map(|&(n, _, input)| plan.writer.get(&plan.nodes[n].bound[input]?).copied()).collect();
        let checked = plan.nodes.iter().position(|n| n.id == "c").expect("the checked node");
        for (f, d) in plan.nodes[checked].decl.functions.iter().enumerate() {
            if d.domain != Domain::Open {
                continue;
            }
            match inlined.contains(&(checked, f)) {
                true => opens += 1,
                false => open_listed.push(format!("{name} ({}): open, called by no fused function of its structure", plan.name(checked, f))),
            }
        }
    }
    failed.extend(backend.type_checked(&units));
    println!(
        "{unfused} functions type checked unfused, {} more as built fused; not covered: {without} components without a structure of their check, {fused_failed} without a fused one, {} open functions of {open_total} (covered through a fused caller: {opens}), the rest below:\n{}\n{}",
        units.len() - unfused,
        open_listed.len(),
        listed.join("\n"),
        open_listed.join("\n")
    );
    assert!(!units.is_empty());
    let report: Vec<String> = failed.iter().map(|(n, why)| format!("{n}:\n{why}")).collect();
    assert!(failed.is_empty(), "{} functions do not check:\n{}", failed.len(), report.join("\n"));
}
