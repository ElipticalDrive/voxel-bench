//! Each edge type's own measure of difference, as the check's scores read it
//! (`mr_core::check::Compared`). Names no part: the measured types are found through the
//! library's ports, and differences are planted word by word into an element of all zeros, so
//! a float word is moved one rounding step (one more in its bits) and an integer word names
//! another cell, material or count.
use std::any::TypeId;

use mr_core::check::{Compared, MISSING};
use mr_core::{Stored, Value};

/// Every stored type of the library's ports that states a measure, once, with its name.
fn measured() -> Vec<(&'static str, Stored)> {
    let mut seen: Vec<TypeId> = vec![];
    let mut out = vec![];
    for (_, make) in mr_parts::library().components() {
        let c = make();
        for p in c.inputs.iter().chain(&c.outputs) {
            if let Some(s) = p.stored.filter(|s| s.measure.is_some())
                && !seen.contains(&p.ty)
            {
                seen.push(p.ty);
                out.push((short(p.ty_name), s));
            }
        }
    }
    out
}

/// A type's name without its paths: `Arc<Field<Hit>>`.
fn short(name: &'static str) -> &'static str {
    let mut out = String::new();
    for part in name.split_inclusive(['<', '>', ',', ' ']) {
        out.push_str(part.rsplit("::").next().unwrap());
    }
    out.leak()
}

/// One element of all zeros against itself with `add` added to word `k`.
fn planted(name: &str, s: &Stored, k: usize, add: u32) -> Compared {
    let ours = vec![0u32; s.words];
    let mut theirs = ours.clone();
    theirs[k] = theirs[k].wrapping_add(add);
    let mut c = Compared::new(name, s);
    assert_eq!(c.add(&ours, &theirs), Some(0), "{name}, word {k}: the difference is not seen");
    c
}

/// The probes' sample types, the hit and the colour state measures; every word of each is
/// seen by it; a word moved by one step reads as one step (largest 1) and moved further as
/// further, of the same kind; a word with no steps (a wrong cell, material, count) reads as
/// its kind alone; and the kinds of one type differ by word where its words mean different
/// things, a wrong cell never read as a rounding step.
#[test]
fn planted_differences_read_by_kind() {
    let types = measured();
    assert!(types.len() >= 5, "measured types: {:?}", types.iter().map(|t| t.0).collect::<Vec<_>>());
    for (name, s) in &types {
        let mut stepless = vec![];
        let mut stepped = vec![];
        for k in 0..s.words {
            let one = planted(name, s, k, 1);
            // Far by any measure: as a float just over 0.5 (100 alone is subnormal, under one
            // step of a measure in absolute steps), and its low bits seen by a word read as 16.
            let far = planted(name, s, k, 0.5f32.to_bits() + 100);
            println!("{name}, word {k}: {one} | {far}");
            assert_eq!((one.equal, one.total), (0, 1));
            let kinds: Vec<&str> = one.kinds.iter().map(|d| d.name).collect();
            assert_eq!(kinds, far.kinds.iter().map(|d| d.name).collect::<Vec<_>>(), "{name}, word {k}");
            for d in &one.kinds {
                match d.largest {
                    Some(steps) => {
                        assert_eq!(steps, 1, "{name}, word {k}: {one}");
                        assert!(far.kind(d.name).unwrap().largest > Some(1), "{name}, word {k}: {far}");
                        stepped.push(d.name);
                    }
                    None => {
                        assert!(d.steps.is_empty() && d.count == 1, "{name}, word {k}: {one}");
                        stepless.push(d.name);
                    }
                }
            }
        }
        // A kind is counted in steps or not, never both.
        assert!(stepless.iter().all(|k| !stepped.contains(k)), "{name}: {stepless:?} vs {stepped:?}");
        // Both planted at once: each kind counted apart.
        if let (Some(a), Some(b)) = (stepless.first(), stepped.first()) {
            let mut both = Compared::new(name, s);
            let (wa, wb) = (words_of(name, s, a), words_of(name, s, b));
            let zero = vec![0u32; 2 * s.words];
            let mut other = zero.clone();
            other[wa] = 1;
            other[s.words + wb] = 1;
            both.add(&zero, &other);
            println!("{name}, both: {both}");
            assert_eq!(both.kind(a).unwrap().count, 1, "{both}");
            assert_eq!(both.kind(b).unwrap().largest, Some(1), "{both}");
            assert_ne!(a, b);
        }
    }
}

/// The first word of `s` whose planted step reads as kind `kind`.
fn words_of(name: &str, s: &Stored, kind: &str) -> usize {
    (0..s.words).find(|&w| planted(name, s, w, 1).kind(kind).is_some()).unwrap()
}

/// A type stating no measure is compared for equality only, and the score says so; elements
/// one side lacks are missing.
#[test]
fn unmeasured_is_equality_only_and_missing_is_counted() {
    fn upload(_: &Value) -> Vec<u32> {
        vec![]
    }
    fn download(_: &[u32], _: Option<Value>, _: u32) -> Value {
        Box::new(())
    }
    let s = Stored { ..Stored::new(2, upload, download) };
    let mut c = Compared::new("plain", &s);
    assert_eq!(c.add(&[1, 2, 3, 4, 5, 6], &[1, 2, 3, 5]), Some(1));
    println!("{c}");
    assert!(!c.measured());
    assert_eq!((c.equal, c.total), (1, 3));
    assert_eq!(c.kind(MISSING).map(|k| k.count), Some(1));
    assert!(c.to_string().contains("equality only"), "{c}");
}

/// Every stored type of the library's ports, once, with its name: also of a type with
/// parts those holding none, each alone and all (the hits with and without the orientation).
fn stored_types() -> Vec<(String, Stored)> {
    let mut seen: Vec<TypeId> = vec![];
    let mut out = vec![];
    for (_, make) in mr_parts::library().components() {
        let c = make();
        for p in c.inputs.iter().chain(&c.outputs) {
            let mut ports = vec![p.clone()];
            if let Some(parts) = &p.parts {
                ports.extend(parts.sets_checked().into_iter().map(|held| p.holding(held)));
            }
            for p in ports {
                if let Some(s) = p.stored
                    && !seen.contains(&p.ty)
                {
                    seen.push(p.ty);
                    out.push((short(p.ty_name).to_string(), s));
                }
            }
        }
    }
    out
}

/// Every stored type states the fields of its element (so the program outside can name what
/// an element holds): each lies inside the element's words, no two share a word or a name, and
/// every word of the element is one of them; a type covering none or part of its words fails,
/// named, so a new element type cannot forget them.
#[test]
fn every_stored_type_names_every_word_of_its_element() {
    let types = stored_types();
    assert!(types.len() >= 10, "stored types: {:?}", types.iter().map(|t| &t.0).collect::<Vec<_>>());
    let mut problems = vec![];
    for (name, s) in &types {
        let mut named = vec![false; s.words];
        for (i, f) in s.fields.iter().enumerate() {
            if f.word >= s.words {
                problems.push(format!("{name}: field `{}` is word {} of {}", f.name, f.word, s.words));
                continue;
            }
            if named[f.word] {
                problems.push(format!("{name}: word {} is named twice (`{}`)", f.word, f.name));
            }
            named[f.word] = true;
            if s.fields[..i].iter().any(|g| g.name == f.name) {
                problems.push(format!("{name}: two fields are named `{}`", f.name));
            }
        }
        let missing: Vec<usize> = (0..s.words).filter(|&w| !named[w]).collect();
        if !missing.is_empty() {
            problems.push(format!("{name}: words {missing:?} of {} have no field", s.words));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A colour is measured per channel in steps of the last bit of the larger magnitude of the pair,
/// a channel below 1 in those of 1: one near 0 does not count in its own tiny ones.
#[test]
fn colour_steps_are_the_last_bit_of_the_channel_and_below_one_that_of_one() {
    use mr_core::Element;
    use mr_parts::image::Rgb;
    let measure = <Rgb as Element>::MEASURE.unwrap();
    let steps = |a: [f32; 3], b: [f32; 3]| -> Vec<u64> {
        measure(&Rgb(a), &Rgb(b)).iter().map(|d| d.steps.unwrap()).collect()
    };
    let next = |x: f32| f32::from_bits(x.to_bits() + 1);
    // Below 1: at most a step where the values' own steps are tens of thousands, never 0.
    assert_eq!(steps([2.4e-7, 0.0, 0.0], [3.0e-7, 0.0, 0.0]), [1]);
    assert_eq!(steps([1e-30, 0.0, 0.0], [0.0, 0.0, 0.0]), [1]);
    assert_eq!(steps([-1e-7, 0.0, 0.0], [1e-7, 0.0, 0.0]), [2]);
    assert_eq!(steps([0.0, 0.0, 0.0], [0.5, 0.0, 0.0]), [1 << 22]);
    // From 1 on: the float's own step.
    for x in [1.0, 1.5, 4.0, 100.0, 65504.0] {
        assert_eq!(steps([x, 0.0, 0.0], [next(x), 0.0, 0.0]), [1], "{x}");
        assert_eq!(steps([-x, 0.0, 0.0], [-next(x), 0.0, 0.0]), [1], "-{x}");
    }
    // No number of steps from a number to what is none.
    for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for y in [0.0, 1.0, f32::MAX] {
            assert_eq!(steps([x, 0.0, 0.0], [y, 0.0, 0.0]), [u64::MAX], "{x} against {y}");
        }
    }
    assert!(steps([1.0, 2.0, 3.0], [1.0, 2.0, 3.0]).is_empty());
}
