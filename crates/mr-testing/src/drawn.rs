//! A fixed number of items drawn per run from a printed seed: what a test of the checker or the
//! compiler tries of the library, so that its work does not grow with the library, and each run
//! tries others.
use std::sync::OnceLock;

/// A small deterministic generator (splitmix64); [`Rng::number`] its next number.
pub struct Rng(pub u64);

impl Rng {
    pub fn number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A number below `n` (0 when `n` is 0).
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.number() % n as u64) as usize }
    }
    pub fn heads(&mut self) -> bool {
        self.number() & 1 == 1
    }
}

/// The seed of this run's draws: `MR_DRAW_SEED` where set (a failure's message says its seed,
/// so it replays), else one from the clock, so each run draws others; printed.
pub fn seed() -> u64 {
    static SEED: OnceLock<u64> = OnceLock::new();
    *SEED.get_or_init(|| {
        let s = match std::env::var("MR_DRAW_SEED") {
            Ok(s) => s.parse().expect("MR_DRAW_SEED: a number"),
            Err(_) => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64,
        };
        eprintln!("drawn from seed {s} (MR_DRAW_SEED={s} draws the same again)");
        s
    })
}

/// `n` of `items` drawn from [`seed`] (each at most once, in their order; all of them where they
/// are no more than `n`), said under `what`.
pub fn drawn<T: Clone>(what: &str, items: &[T], n: usize) -> Vec<T> {
    let s = seed();
    let mut rng = Rng(s ^ key(what));
    let mut left: Vec<usize> = (0..items.len()).collect();
    let mut chosen = vec![];
    while chosen.len() < n && !left.is_empty() {
        chosen.push(left.swap_remove(rng.below(left.len())));
    }
    chosen.sort_unstable();
    println!("{what}: drew {} of {} items from seed {s} (MR_DRAW_SEED={s} draws them again)", chosen.len(), items.len());
    chosen.into_iter().map(|i| items[i].clone()).collect()
}

/// A number of `what` (FNV-1a), so that each draw of a run draws on its own.
fn key(what: &str) -> u64 {
    what.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
