//! A window's pacing: the caps it cycles through, and one renderer's frames asked for when the
//! cap allows and judged against the rate wanted ([`mr_core::requested`]).
use std::time::{Duration, Instant};

use mr_core::requested::{Circumstance, Judgement, Pacer};

/// The caps the window's key cycles through (`None`: no cap), the one given added.
pub fn caps(given: Option<f64>) -> Vec<Option<f64>> {
    let mut fps: Vec<f64> = [30.0, 60.0, 120.0].into_iter().chain(given).collect();
    fps.sort_by(f64::total_cmp);
    fps.dedup();
    [None].into_iter().chain(fps.into_iter().map(Some)).collect()
}

/// A frame's size as a circumstance names it: `WxH`, or the structure's own, in the words the
/// speed records kept say it in.
pub fn said(size: Option<[u32; 2]>) -> String {
    size.map_or("the graph's own size".into(), |[w, h]| format!("{w}x{h}"))
}

/// One renderer's pacing in a window: frames asked for when the cap allows, judged against
/// the rate wanted over the last stretch of a few seconds, the window's flight one
/// circumstance.
pub struct Live {
    pacer: Pacer,
    origin: Instant,
    taken: Instant,
    /// The last judgement of each circumstance, the newest last.
    judged: Vec<Judgement>,
    /// Seconds a judgement shown covers.
    stretch: f64,
}

impl Live {
    /// Seconds a judgement shown covers unless [`Live::stretched`] says otherwise.
    pub const STRETCH: f64 = 2.0;

    /// Pacing `renderer` at `size` under `cap`, judged against `want` (else the cap).
    pub fn new(renderer: &str, size: Option<[u32; 2]>, cap: Option<f64>, want: Option<f64>) -> Result<Live, String> {
        let circumstance = Circumstance { renderer: renderer.into(), size: said(size), name: "flown".into() };
        let now = Instant::now();
        Ok(Live { pacer: Pacer::new(cap, want.or(cap), circumstance)?, origin: now, taken: now, judged: vec![], stretch: Self::STRETCH })
    }

    /// The same, its judgements covering `seconds` each.
    pub fn stretched(mut self, seconds: f64) -> Live {
        self.stretch = seconds;
        self
    }

    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }

    /// Frames from the next on are of `size`: another circumstance, judged apart.
    pub fn resized(&mut self, size: Option<[u32; 2]>) {
        let mut c = self.pacer.circumstance().clone();
        c.size = said(size);
        self.pacer.under(c);
    }

    /// Whether the next frame may be asked for now.
    pub fn due(&self) -> bool {
        self.pacer.due().is_some_and(|t| t <= self.now())
    }

    /// How long until the next frame may be asked for (`None`: one is under way).
    pub fn wait(&self) -> Option<Duration> {
        self.pacer.due().map(|t| Duration::from_secs_f64((t - self.now()).max(0.0)))
    }

    /// A frame asked for now.
    pub fn asked(&mut self) {
        self.pacer.requested(self.now());
    }

    /// The frame asked for given (or failed) now.
    pub fn given(&mut self) {
        self.pacer.finished(self.now());
    }

    /// Starts over under `cap`, judged against `want` (else the cap); a frame under way is
    /// not recorded.
    pub fn set(&mut self, cap: Option<f64>, want: Option<f64>) {
        self.pacer.set(cap, want.or(cap)).expect("rates accepted before");
        self.judged.clear();
    }

    /// Starts over under the same cap.
    pub fn restart(&mut self) {
        let (cap, want) = (self.pacer.cap(), self.pacer.want());
        self.pacer.set(cap, want).expect("rates accepted before");
    }

    /// The last judgement of each circumstance since the rates were set, the newest last
    /// (judged anew once a stretch is over); none without a rate.
    pub fn judged(&mut self) -> &[Judgement] {
        if self.taken.elapsed().as_secs_f64() >= self.stretch {
            self.taken = Instant::now();
            for j in self.pacer.take() {
                self.judged.retain(|k| k.circumstance != j.circumstance);
                self.judged.push(j);
            }
        }
        &self.judged
    }

    /// The cap and the last stretch's judgement, for a title.
    pub fn said(&mut self) -> String {
        let cap = self.pacer.cap().map_or("no cap".into(), |c| format!("cap {c} fps"));
        match self.judged().last() {
            Some(j) => format!(" | {cap} | {}", j.short()),
            None => format!(" | {cap}"),
        }
    }
}
