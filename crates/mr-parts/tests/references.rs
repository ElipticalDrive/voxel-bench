//! Every technique of the library against its type's reference (`mr_core::check`), at every
//! placement its code offers, on sampled inputs. Names no component: they are found by their
//! types and roles.
use mr_core::Role;
use mr_core::check::{Sampling, check, check_all};

/// Every technique with a reference of its type is scored at one placement at least (others
/// refused only where a device cannot be opened); scores are printed, not graded.
#[test]
fn every_technique_scores_against_its_reference() {
    let (scores, uncovered) = check_all(&mr_parts::library(), &Sampling::default());
    for s in &scores {
        println!("{s}");
    }
    println!("no reference of their type yet: {uncovered:?}");
    assert!(!scores.is_empty());
    let mut names: Vec<&str> = scores.iter().map(|s| s.component.as_str()).collect();
    names.dedup();
    for name in names {
        assert!(
            scores.iter().any(|s| s.component == name && s.outcome.is_ok()),
            "{name} was not scored anywhere: {:?}",
            scores.iter().filter(|s| s.component == name).map(ToString::to_string).collect::<Vec<_>>()
        );
    }
}

/// The comparer itself: each reference against itself is 100 % wherever it runs.
#[test]
fn references_match_themselves() {
    let lib = mr_parts::library();
    let references: Vec<&str> =
        lib.components.iter().filter(|(_, c)| c().role == Role::Reference).map(|(n, _)| *n).collect();
    assert!(!references.is_empty());
    for name in references {
        for s in check(&lib, name, &Sampling::default()) {
            println!("{s}");
            let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(ideal.total > 0 && ideal.equal == ideal.total, "{s}");
        }
    }
}
