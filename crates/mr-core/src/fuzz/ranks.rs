//! The two-sample rank test (Mann-Whitney, Wilcoxon's rank sum), one-sided, ties given their
//! mid-ranks: how likely the new sample's rank sum would be this low or lower were both samples
//! of one distribution. Exact (every way of choosing which of the pooled values are the new
//! ones equally likely) where counting that is cheap, the normal approximation with the tie
//! correction and a half-rank continuity correction otherwise.
use std::collections::HashMap;

/// How many steps of counting [`exact`] may take before [`worse`] falls back to [`normal`].
const STEPS: usize = 2_000_000;

/// The pooled values: each distinct one from the lowest, how often in each sample.
fn pooled(was: &[f64], now: &[f64]) -> Vec<(usize, usize)> {
    let mut all: Vec<(f64, bool)> = was.iter().map(|v| (*v, false)).chain(now.iter().map(|v| (*v, true))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<(f64, usize, usize)> = vec![];
    for (v, new) in all {
        match groups.last_mut() {
            Some(g) if g.0 == v => {
                g.1 += !new as usize;
                g.2 += new as usize;
            }
            _ => groups.push((v, !new as usize, new as usize)),
        }
    }
    groups.into_iter().map(|g| (g.1, g.2)).collect()
}

/// `ln(k!)` for `k` up to `n`.
fn ln_factorials(n: usize) -> Vec<f64> {
    let mut l = vec![0.0; n + 1];
    for k in 1..=n {
        l[k] = l[k - 1] + (k as f64).ln();
    }
    l
}

/// The least the test can give for samples of these sizes: one way of `n + m` choose `m`.
pub(crate) fn least(n: usize, m: usize) -> f64 {
    let l = ln_factorials(n + m);
    (l[n] + l[m] - l[n + m]).exp()
}

/// The chance that sample `now` would lie as low against `was` as it does, or lower, were both
/// of one distribution (1 with either empty).
pub(crate) fn worse(was: &[f64], now: &[f64]) -> f64 {
    if was.is_empty() || now.is_empty() {
        return 1.0;
    }
    exact(was, now, STEPS).unwrap_or_else(|| normal(was, now))
}

/// The chance that sample `now` would lie as high against `was` as it does, or higher, were both
/// of one distribution: [`worse`] with the samples' parts exchanged (1 with either empty).
pub fn better(was: &[f64], now: &[f64]) -> f64 {
    worse(now, was)
}

/// [`worse`] counted exactly; none when it would take more than `steps` steps.
pub fn exact(was: &[f64], now: &[f64], steps: usize) -> Option<f64> {
    let (groups, n, m) = (pooled(was, now), was.len() + now.len(), now.len());
    let l = ln_factorials(n);
    let choose = |a: usize, b: usize| l[a] - l[b] - l[a - b];
    // Per (how many of the values so far are the new sample's, twice their rank sum): its
    // chance. Each group's share of the new values still to place is hypergeometric.
    let mut states = HashMap::from([((0usize, 0usize), 1.0f64)]);
    let (mut before, mut observed, mut taken) = (0, 0, 0);
    for &(a, b) in &groups {
        let (t, rank) = (a + b, 2 * before + a + b + 1);
        observed += b * rank;
        let left = n - before;
        let mut next = HashMap::new();
        for (&(c, sum), &p) in &states {
            let need = m - c;
            for j in need.saturating_sub(left - t)..=need.min(t) {
                taken += 1;
                if taken > steps {
                    return None;
                }
                *next.entry((c + j, sum + j * rank)).or_insert(0.0) += p * (choose(t, j) + choose(left - t, need - j) - choose(left, need)).exp();
            }
        }
        states = next;
        before += t;
    }
    Some(states.iter().filter(|((_, sum), _)| *sum <= observed).map(|(_, p)| p).sum::<f64>().min(1.0))
}

/// [`worse`] by the normal approximation.
pub(crate) fn normal(was: &[f64], now: &[f64]) -> f64 {
    let (n, m) = (was.len() as f64, now.len() as f64);
    let all = n + m;
    let (mut before, mut sum, mut ties) = (0.0, 0.0, 0.0);
    for (a, b) in pooled(was, now) {
        let t = (a + b) as f64;
        sum += b as f64 * (before + (t + 1.0) / 2.0);
        ties += t * t * t - t;
        before += t;
    }
    let u = sum - m * (m + 1.0) / 2.0;
    let variance = n * m / 12.0 * (all + 1.0 - ties / (all * (all - 1.0)));
    if variance <= 0.0 {
        return 1.0;
    }
    below((u + 0.5 - n * m / 2.0) / variance.sqrt())
}

/// The chance that a standard normal value is at most `z` (the complementary error function by
/// its Chebyshev fit, relative error below 1.2e-7).
fn below(z: f64) -> f64 {
    let x = z.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.5 * x);
    let fit = [-1.26551223, 1.00002368, 0.37409196, 0.09678418, -0.18628806, 0.27886807, -1.13520398, 1.48851587, -0.82215223, 0.17087277];
    let erfc = t * (-x * x + fit.iter().rev().fold(0.0, |s, c| s * t + c)).exp();
    if z < 0.0 { erfc / 2.0 } else { 1.0 - erfc / 2.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, off: f64) {
        assert!((a - b).abs() <= off, "{a} is not {b}");
    }

    /// Worked by hand: untied, the ways of choosing 2 of 5 and 5 of 10 with so low a sum; tied
    /// (1 2 2 2, the new ones 1 and 2: every choice holding the 1, three of six).
    #[test]
    fn by_hand() {
        near(worse(&[3.0, 4.0, 5.0], &[1.0, 2.0]), 1.0 / 10.0, 1e-12);
        near(worse(&[1.0, 4.0, 5.0], &[2.0, 3.0]), 4.0 / 10.0, 1e-12);
        near(worse(&[1.0, 2.0, 3.0], &[4.0, 5.0]), 1.0, 1e-12);
        near(worse(&[2.0, 2.0], &[1.0, 2.0]), 0.5, 1e-12);
        near(worse(&[7.0; 9], &[7.0; 4]), 1.0, 1e-12);
        // U of 2 with five and five: the published table's 4 of 252.
        near(worse(&[5.0, 6.0, 7.0, 8.0, 3.0], &[1.0, 2.0, 0.0, 4.0, 4.5]), 4.0 / 252.0, 1e-12);
        near(least(3, 2), 1.0 / 10.0, 1e-12);
        // One of `m` new values low against `n` untied equal ones: m of n + m.
        near(worse(&[1.0; 1000], &[&[0.0][..], &[1.0; 49]].concat()), 50.0 / 1050.0, 1e-9);
    }

    /// The exact chance is the count over every choice, ties or none.
    #[test]
    fn exact_is_every_choice_counted() {
        for (was, now) in [(vec![1.0, 2.0, 2.0, 5.0, 6.0, 6.0], vec![0.0, 2.0, 6.0, 3.0]), (vec![4.0, 5.0, 9.0, 1.0, 8.0], vec![2.0, 3.0, 7.0, 6.0])] {
            let all: Vec<f64> = [&was[..], &now[..]].concat();
            let rank = |v: f64| all.iter().filter(|x| **x < v).count() as f64 + (all.iter().filter(|x| **x == v).count() as f64 + 1.0) / 2.0;
            let observed: f64 = now.iter().map(|v| rank(*v)).sum();
            let sums: Vec<f64> = (0u32..1 << all.len())
                .filter(|s| s.count_ones() as usize == now.len())
                .map(|s| (0..all.len()).filter(|i| s >> i & 1 == 1).map(|i| rank(all[i])).sum())
                .collect();
            let low = sums.iter().filter(|s| **s <= observed).count();
            near(worse(&was, &now), low as f64 / sums.len() as f64, 1e-12);
        }
    }

    /// The normal approximation of ten and ten (untied: mean 50, variance 175) is its formula by
    /// hand, and close to the exact chance.
    #[test]
    fn normal_near_exact() {
        let now: Vec<f64> = (0..10).map(|i| (2 * i) as f64).collect();
        let was: Vec<f64> = [3.0, 7.0, 13.0, 17.5, 17.6, 18.5, 18.6, 18.7, 18.8, 18.9].to_vec();
        let u: usize = now.iter().map(|n| was.iter().filter(|w| *w < n).count()).sum();
        let z = (u as f64 + 0.5 - 50.0) / 175f64.sqrt();
        near(normal(&was, &now), below(z), 1e-12);
        near(normal(&was, &now), exact(&was, &now, usize::MAX).unwrap(), 3e-3);
        near(below(-1.959964), 0.025, 1e-6);
        near(below(1.644854), 0.95, 1e-6);
    }
}
