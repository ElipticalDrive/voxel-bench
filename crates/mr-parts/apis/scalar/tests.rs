//! Checks of the library that only this API's code calls for.

use std::collections::BTreeSet;

/// This API's code chosen by what its ports hold is chosen by every port holding parts: built
/// together, it names its types, so a port of a type stating parts that no `$holds` line asks
/// about is taken as holding what another holds, and fails only where the two differ (a
/// natively built reader of a called query holding fewer parts than its hits). Of every
/// component whose code of this API has a `$holds` line: each part of each such input and output is
/// asked about, but one whose holding changes nothing the build names (the type's Rust type and
/// its code of this API the same with the part as without).
#[test]
fn code_chosen_by_holdings_asks_every_port_holding_parts() {
    let lib = crate::library();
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
                // A part its input nodes state (a feature requested) chooses no code by `$holds`.
                let stated = p.parts.as_ref().map_or(&[][..], |ps| ps.stated);
                let named = |held: u32| {
                    let v = p.holding(held);
                    (v.ty, v.code.into_iter().find(|(api, _)| *api == "scalar"))
                };
                let parts = p.parts.iter().flat_map(|ps| ps.parts.iter().enumerate());
                let changing = parts.filter(|&(i, _)| named(1 << i) != named(0)).map(|(_, t)| t);
                for part in changing.filter(|t| !stated.contains(&t.name)) {
                    if !asked.contains(&(p.name, part.name)) {
                        found.push(format!("{name}: no `$holds {}.{}` in its scalar code", p.name, part.name));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{} parts of ports not asked about:\n{}", found.len(), found.join("\n"));
}
