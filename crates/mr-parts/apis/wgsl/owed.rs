//! The calls a device was given and may not have finished, by which it is known to be stuck.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The calls given to a device and not known to be finished, oldest first, each with its time
/// limit; `I` is what tells whether a call is finished. The device runs them one after another,
/// whichever program gave them, so a call's time begins once the one before it is finished, and
/// all of them may take the sum of their limits.
#[derive(Debug)]
pub(crate) struct Owed<I> {
    calls: VecDeque<Call<I>>,
    /// The number of the call given last.
    number: u64,
}

#[derive(Debug)]
struct Call<I> {
    number: u64,
    /// How long it may take; without end where `None`.
    limit: Option<Duration>,
    /// Since when it may be running: given then, or the one before it seen finished then.
    since: Instant,
    /// The last it submitted, once it is submitted whole.
    last: Option<I>,
}

impl<I> Default for Owed<I> {
    fn default() -> Owed<I> {
        Owed { calls: VecDeque::new(), number: 0 }
    }
}

impl<I> Owed<I> {
    /// A call about to be submitted, at `now`: its number.
    pub fn give(&mut self, limit: Option<Duration>, now: Instant) -> u64 {
        self.number += 1;
        self.calls.push_back(Call { number: self.number, limit, since: now, last: None });
        self.number
    }

    /// Call `number` is submitted whole, `last` the last of it; nothing of it is waited for where
    /// `None`.
    pub fn given(&mut self, number: u64, last: Option<I>) {
        match (last, self.calls.iter().position(|c| c.number == number)) {
            (Some(last), Some(at)) => self.calls[at].last = Some(last),
            (None, Some(at)) => _ = self.calls.remove(at),
            (_, None) => {}
        }
    }

    /// The newest of the calls that, with every one before it, is submitted whole: work submitted
    /// from now on is finished after them.
    pub fn ahead(&self) -> u64 {
        let whole = self.calls.iter().take_while(|c| c.last.is_some()).last();
        whole.map_or(0, |c| c.number)
    }

    /// The limits together of all of them: what they may take from now on. None where one has none,
    /// and where there are none.
    pub fn together(&self) -> Option<Duration> {
        if self.calls.is_empty() { None } else { self.calls.iter().map(|c| c.limit).sum() }
    }

    /// The calls up to `number` are finished, seen at `now`.
    pub fn finished(&mut self, number: u64, now: Instant) {
        while self.calls.front().is_some_and(|c| c.number <= number) {
            self.next(now);
        }
    }

    /// Takes out the calls `finished` says are, from the oldest to the first that is not, seen at
    /// `now`.
    pub fn settle(&mut self, now: Instant, finished: impl Fn(&I) -> bool) {
        while self.calls.front().and_then(|c| c.last.as_ref()).is_some_and(&finished) {
            self.next(now);
        }
    }

    /// The oldest is finished, seen at `now`: the next may run since then.
    fn next(&mut self, now: Instant) {
        self.calls.pop_front();
        if let Some(c) = self.calls.front_mut() {
            c.since = c.since.max(now);
        }
    }

    /// The limit of the oldest, submitted whole and not finished ([`Owed::settle`] just asked),
    /// where it passed by `now`.
    pub fn late(&self, now: Instant) -> Option<Duration> {
        let oldest = self.calls.front().filter(|c| c.last.is_some())?;
        oldest.limit.filter(|l| now.saturating_duration_since(oldest.since) > *l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Calls with the limits `limits` given at `now` and submitted, each known by its place.
    fn owing(limits: &[Option<u64>], now: Instant) -> Owed<usize> {
        let mut owed = Owed::default();
        for (k, l) in limits.iter().enumerate() {
            let n = owed.give(l.map(ms), now);
            owed.given(n, Some(k));
        }
        owed
    }

    #[test]
    fn calls_together_may_take_the_sum_of_their_limits_and_have_none_if_one_has_none() {
        let now = Instant::now();
        let mut owed = owing(&[Some(5000), Some(50)], now);
        assert_eq!(owed.together(), Some(ms(5050)));
        owed.finished(owed.ahead(), now);
        assert_eq!(owed.together(), None, "nothing is owed: no limit, not one of 0");
        assert_eq!(owing(&[Some(5000), None, Some(50)], now).together(), None);
    }

    /// Two waits over the same calls settle each call once, and a wait none that it was not
    /// after: one given since, or still being submitted when it was asked.
    #[test]
    fn a_wait_settles_the_calls_before_it_alone() {
        let now = Instant::now();
        let mut owed = owing(&[Some(1000), Some(200)], now);
        let (one, two) = (owed.ahead(), owed.ahead());
        let being = owed.give(Some(ms(30)), now);
        let third = owed.ahead();
        owed.given(being, Some(2));
        owed.finished(one, now);
        assert_eq!(owed.together(), Some(ms(30)));
        owed.finished(two, now);
        owed.finished(third, now);
        assert_eq!(owed.together(), Some(ms(30)));
        let crashed = owed.give(None, now);
        owed.given(crashed, None);
        assert_eq!(owed.together(), Some(ms(30)));
    }

    /// Asked of nothing but the calls: the oldest is late once its limit passed since the one before
    /// it was seen finished, however long that one took; one without a limit never is.
    #[test]
    fn a_call_not_finished_within_its_limit_is_late_with_no_wait() {
        let start = Instant::now();
        let at = |n| start + ms(n);
        let mut owed = owing(&[Some(1000), Some(50), None], start);
        assert_eq!((owed.late(at(1000)), owed.late(at(1001))), (None, Some(ms(1000))));
        owed.settle(at(900), |&k| k == 0);
        assert_eq!((owed.late(at(950)), owed.late(at(951))), (None, Some(ms(50))));
        owed.settle(at(951), |&k| k <= 1);
        assert_eq!(owed.late(at(1_000_000)), None);
        let mut being = Owed::<usize>::default();
        being.give(Some(ms(1)), start);
        assert_eq!(being.late(at(1_000)), None, "not submitted whole yet");
    }
}
