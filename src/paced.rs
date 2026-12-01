//! The caller's side of the frame cap and the requested speed ([`mr_core::requested`]):
//! `--cap=FPS` and `--want=FPS` read from the command line, `time` paced and judged, and the
//! caps the window cycles through.
use std::time::Instant;

use mr_core::requested::{Circumstance, Judgement, Pacer, Wall, paced};

/// The caps the window's key cycles through (`None`: no cap), the one given added.
pub fn caps(given: Option<f64>) -> Vec<Option<f64>> {
    let mut fps: Vec<f64> = [30.0, 60.0, 120.0].into_iter().chain(given).collect();
    fps.sort_by(f64::total_cmp);
    fps.dedup();
    [None].into_iter().chain(fps.into_iter().map(Some)).collect()
}

/// `--NAME=FPS`, if given.
fn rate(name: &str) -> Result<Option<f64>, String> {
    let prefix = format!("--{name}=");
    std::env::args()
        .find_map(|a| a.strip_prefix(&prefix).map(str::to_string))
        .map(|r| r.parse().map_err(|_| format!("bad `--{name}={r}`")))
        .transpose()
}

/// The cap (`--cap=FPS`) and the rate requested (`--want=FPS`) given.
pub fn rates() -> Result<(Option<f64>, Option<f64>), String> {
    Ok((rate("cap")?, rate("want")?))
}

/// A frame's size as a circumstance names it: `WxH`, or the graph's own.
fn said(size: Option<[u32; 2]>) -> String {
    size.map_or("the graph's own size".into(), |[w, h]| format!("{w}x{h}"))
}

/// Times `frame` of `graph` at `size` after three unmeasured calls: the median and best frame
/// time, and with `--want` the judgements against it. `--want` without `--cap` caps at the rate
/// wanted.
pub fn time(graph: &str, size: Option<[u32; 2]>, frames: usize, mut frame: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    let (cap, want) = rates()?;
    let circumstance = Circumstance { graph: graph.into(), size: said(size), name: "the view in the text".into() };
    let mut pacer = Pacer::new(cap.or(want), want, circumstance)?;
    for _ in 0..3 {
        frame()?;
    }
    let mut ms = vec![];
    paced(&mut pacer, &mut Wall::new(), frames.max(1), |_: &mut Wall| {
        let t = Instant::now();
        frame()?;
        ms.push(t.elapsed().as_secs_f64() * 1e3);
        Ok(())
    })?;
    ms.sort_by(f64::total_cmp);
    let capped = pacer.cap().map(|c| format!(", capped at {c} fps")).unwrap_or_default();
    println!("{graph}: median {:.3} ms, best {:.3} ms over {} frames{capped}", ms[ms.len() / 2], ms[0], ms.len());
    for j in pacer.judge() {
        println!("  {j}");
    }
    Ok(())
}

/// One renderer's pacing in a window: frames asked for when the cap allows, judged against
/// the rate wanted over the last stretch of a few seconds, the window's flight one
/// circumstance.
pub struct Live {
    pacer: Pacer,
    origin: Instant,
    taken: Instant,
    judged: Option<Judgement>,
}

impl Live {
    /// Seconds a judgement shown covers.
    const STRETCH: f64 = 2.0;

    /// Pacing renderer `graph` at `size` under `cap`, judged against `want` (else the cap).
    pub fn new(graph: &str, size: Option<[u32; 2]>, cap: Option<f64>, want: Option<f64>) -> Result<Live, String> {
        let circumstance = Circumstance { graph: graph.into(), size: said(size), name: "flown".into() };
        let now = Instant::now();
        Ok(Live { pacer: Pacer::new(cap, want.or(cap), circumstance)?, origin: now, taken: now, judged: None })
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
        self.judged = None;
    }

    /// Starts over under the same cap.
    pub fn restart(&mut self) {
        let (cap, want) = (self.pacer.cap(), self.pacer.want());
        self.pacer.set(cap, want).expect("rates accepted before");
    }

    /// The cap and the last stretch's judgement, for a title (judged anew once a stretch is
    /// over).
    pub fn said(&mut self) -> String {
        if self.taken.elapsed().as_secs_f64() >= Self::STRETCH {
            self.taken = Instant::now();
            self.judged = self.pacer.take().pop().or(self.judged.take());
        }
        let cap = self.pacer.cap().map_or("no cap".into(), |c| format!("cap {c} fps"));
        match &self.judged {
            Some(j) => format!(" | {cap} | {}", j.short()),
            None => format!(" | {cap}"),
        }
    }
}
