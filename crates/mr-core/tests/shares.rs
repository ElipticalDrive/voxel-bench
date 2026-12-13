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
