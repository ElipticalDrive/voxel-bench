//! The slices of a divided test (`mr_core::check::slice_of`): the shares' slices of any number
//! of items are disjoint and together every item; unset, one share holds all.

use mr_core::check::slice_of;

#[test]
fn the_slices_of_the_shares_are_disjoint_and_together_every_item() {
    for n in [1, 2, 3, 5, 8] {
        for len in [0, 1, 7, 8, 9, 100, 257] {
            let mut seen = vec![0usize; len];
            for k in 0..n {
                for i in slice_of(len, Some((k, n))) {
                    seen[i] += 1;
                }
            }
            assert!(seen.iter().all(|&c| c == 1), "{n} shares of {len} items: {seen:?}");
            let sizes: Vec<usize> = (0..n).map(|k| slice_of(len, Some((k, n))).len()).collect();
            assert_eq!(sizes.iter().sum::<usize>(), len);
            assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 1, "{sizes:?}");
        }
    }
    assert_eq!(slice_of(5, None), vec![0, 1, 2, 3, 4]);
}
