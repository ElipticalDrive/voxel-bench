//! The slices of a divided test (`mr_core::check::slice_of`): the shares' slices of any number
//! of items are disjoint and together every item, the items of one key never split; unset,
//! one share holds all.

use mr_core::check::slice_of;

fn slices<K: PartialEq>(keys: &[K], n: usize) -> Vec<Vec<usize>> {
    (0..n).map(|k| slice_of(keys, Some((k, n)))).collect()
}

#[test]
fn the_slices_of_the_shares_are_disjoint_and_together_every_item() {
    for n in [1, 2, 3, 5, 8] {
        for len in [0, 1, 7, 8, 9, 100, 257] {
            let keys: Vec<usize> = (0..len).collect();
            let mut seen = vec![0usize; len];
            let all = slices(&keys, n);
            all.iter().flatten().for_each(|&i| seen[i] += 1);
            let sizes: Vec<usize> = all.iter().map(Vec::len).collect();
            assert!(seen.iter().all(|&c| c == 1), "{n} shares of {len} items: {seen:?}");
            assert_eq!(sizes.iter().sum::<usize>(), len);
            assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 1, "{sizes:?}");
        }
    }
    assert_eq!(slice_of(&[0, 1, 2, 3, 4], None), vec![0, 1, 2, 3, 4]);
}

#[test]
fn the_items_of_one_key_are_never_split() {
    for n in [1, 2, 3, 5, 8] {
        for len in [0, 1, 7, 40, 257] {
            // Keys of uneven groups, interleaved: item i has key (i * 7) % 11 % 6.
            let keys: Vec<usize> = (0..len).map(|i| (i * 7) % 11 % 6).collect();
            let all = slices(&keys, n);
            let mut seen = vec![0usize; len];
            for s in &all {
                s.iter().for_each(|&i| seen[i] += 1);
            }
            assert!(seen.iter().all(|&c| c == 1), "{n} shares of {len} items");
            for key in 0..6 {
                let holders = all.iter().filter(|s| s.iter().any(|&i| keys[i] == key)).count();
                assert!(holders <= 1, "key {key} split over {holders} of {n} shares");
            }
        }
    }
}

#[test]
fn a_whole_run_asserts_a_count_at_once() {
    use mr_core::check::{part, whole_count};
    if part().is_some() {
        return;
    }
    whole_count("something", 1);
    let zero = std::panic::catch_unwind(|| whole_count("nothing", 0));
    assert!(zero.is_err(), "a zero count of a whole run passed");
}

/// `scripts/check.py counts` over made-up files of eight shares: green when each reports every
/// count and the sums are over zero, red naming the count that is zero, the share that sent no
/// file and the share lacking a count.
#[test]
fn the_counts_of_eight_shares_are_summed_by_check_py() {
    let (a, b) = ("values_made: technique stating a case scored on made values", "values_made: case met by values sampled as usual");
    // Two more counts check.py has no list of, reported by every share as one.
    let rest = "every_technique: knob modes tried\t1\na_planted_bug: techniques checked with a bug planted\t1\n";
    let dir = std::env::temp_dir().join(format!("shares-counts-{}", std::process::id()));
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/check.py");
    let run = |dir: &std::path::Path| {
        let o = std::process::Command::new("python3").args([script, "counts"]).arg(dir).output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string())
    };
    let write = |dir: &std::path::Path, skip: Option<usize>, zero: bool, lack: Option<usize>| {
        std::fs::create_dir_all(dir).unwrap();
        for i in (0..8).filter(|i| Some(*i) != skip) {
            let one = if zero { 0 } else { usize::from(i == 3) };
            let text = if Some(i) == lack { format!("{a}\t{one}\n{rest}") } else { format!("{a}\t{one}\n{b}\t{}\n{rest}", usize::from(i == 5)) };
            std::fs::write(dir.join(format!("counts-{i}-of-8.txt")), text).unwrap();
        }
    };
    let green = dir.join("green");
    write(&green, None, false, None);
    assert!(run(&green).0, "{}", run(&green).1);
    let zero = dir.join("zero");
    write(&zero, None, true, None);
    let (ok, out) = run(&zero);
    assert!(!ok && out.contains(&format!("count '{a}' is zero")), "{out}");
    let killed = dir.join("killed");
    write(&killed, Some(6), false, None);
    let (ok, out) = run(&killed);
    assert!(!ok && out.contains("share 6/8: no counts file"), "{out}");
    // A name the script has never heard of is a count too: summed when all eight write it, red
    // and named when it is zero everywhere, red naming the share when one share lacks it.
    let new = "a_fifth: something nobody listed";
    let write_new = |dir: &std::path::Path, one: usize, lack: Option<usize>| {
        write(dir, None, false, None);
        for i in (0..8).filter(|i| Some(*i) != lack) {
            let file = dir.join(format!("counts-{i}-of-8.txt"));
            let mut text = std::fs::read_to_string(&file).unwrap();
            text.push_str(&format!("{new}\t{}\n", usize::from(i == 4) * one));
            std::fs::write(file, text).unwrap();
        }
    };
    let fifth = dir.join("fifth");
    write_new(&fifth, 2, None);
    let (ok, out) = run(&fifth);
    assert!(ok && out.contains(&format!("{new} = 2")), "{out}");
    let fifth_zero = dir.join("fifth_zero");
    write_new(&fifth_zero, 0, None);
    let (ok, out) = run(&fifth_zero);
    assert!(!ok && out.contains(&format!("count '{new}' is zero")), "{out}");
    let fifth_lacking = dir.join("fifth_lacking");
    write_new(&fifth_lacking, 2, Some(7));
    let (ok, out) = run(&fifth_lacking);
    assert!(!ok && out.contains(&format!("share 7/8: reported no count '{new}'")), "{out}");
    let lacking = dir.join("lacking");
    write(&lacking, None, false, Some(2));
    let (ok, out) = run(&lacking);
    assert!(!ok && out.contains(&format!("share 2/8: reported no count '{b}'")), "{out}");
    let (ok, out) = run(&dir.join("nothing"));
    assert!(!ok && out.contains("no counts"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}
