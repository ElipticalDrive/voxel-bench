//! Built code compared with the dynamic form it replaces.

use std::collections::{HashMap, HashSet};

use crate::backend::{Bind, Built};
use super::{ALL, Program, Slot, builds::{BuildWhen, Form, Made, build_timed}};

/// Built code being compared beside the dynamic form it replaces: the functions compared,
/// which form the frame runs, and the frames left to compare on.
pub(super) struct Checking {
    pub(super) functions: Vec<(usize, usize)>,
    pub(super) shown: Shown,
    pub(super) left: u32,
}

/// Which form a frame runs while built code is checked; the other runs beside it.
pub(super) enum Shown {
    /// The dynamic form (built in the background): the built form `form`, with its builds
    /// `made`, runs beside and replaces it after the last frame checked.
    Dynamic { form: Form, made: Made },
    /// The built form (built before the first frame, or rebuilt for a knob change): the
    /// dynamic form runs beside, with `made` its builds on APIs that are not native.
    Built { made: Made },
}

/// How a built function's outputs compared with the dynamic form's, on the frames checked
/// where it replaced that form: when built in the background, when built before the first
/// frame, when rebuilt for a knob change.
#[derive(Clone, Debug, PartialEq)]
pub struct SwapCheck {
    /// `node.function`.
    pub function: String,
    /// Frames compared.
    pub frames: u32,
    /// The smallest share of elements equal in one frame, 0 to 1: of each output (grid
    /// elements, items) and, for a function writing state, of the state it wrote (words). `Err`: why it
    /// could not be compared.
    pub equal: Result<f64, String>,
}

/// The share of elements (`per` words each) of `a` equal to `b`'s, over the longer.
fn equal_share(a: &[u32], b: &[u32], per: usize) -> f64 {
    let (x, y) = (a.chunks(per), b.chunks(per));
    let total = x.len().max(y.len()).max(1);
    x.zip(y).filter(|(p, q)| p == q).count() as f64 / total as f64
}

impl Program {
    /// Starts comparing `functions`, built code the frame runs, with the dynamic form beside
    /// it for the next frames checked: builds the dynamic form of each (its fused writers and
    /// itself, reads apart) on the APIs that are not native. One whose dynamic form does not
    /// build is shown as not compared, and why.
    pub(super) fn check_beside(&mut self, functions: Vec<(usize, usize)>, when: BuildWhen) {
        self.checks.clear();
        let inline = std::mem::take(&mut self.plan.inline);
        let mut made: Made = vec![];
        let mut compared = vec![];
        for (n, f) in functions {
            let mut why = None;
            for (m, g) in self.beside(n, f, &inline) {
                for e in self.exec[m].clone() {
                    if self.engines[e].facts.native || made.iter().any(|(k, _)| *k == (m, g, e)) {
                        continue;
                    }
                    let engine = &self.engines[e];
                    let (b, cost) = build_timed(&*engine.backend, engine.api, &self.plan, (m, g), when);
                    self.build_costs.push(cost);
                    match b {
                        Ok(b) => made.push(((m, g, e), b)),
                        Err(err) => why = Some(format!("its dynamic form did not build: {err}")),
                    }
                }
            }
            match why {
                Some(why) => self.checks.push(SwapCheck { function: self.plan.name(n, f), frames: 0, equal: Err(why) }),
                None => compared.push((n, f)),
            }
        }
        self.plan.inline = inline;
        if !compared.is_empty() {
            self.checking = Some(Checking { functions: compared, shown: Shown::Built { made }, left: self.swap_checks });
        }
    }

    /// The dynamic form of function `f` of node `n` under the fused reads `inline`: the
    /// writers its reads fuse (and theirs), then itself, each before what reads it.
    fn beside(&self, n: usize, f: usize, inline: &HashSet<(usize, usize, usize)>) -> Vec<(usize, usize)> {
        let mut reads: Vec<(usize, usize, usize)> = inline.iter().copied().collect();
        reads.sort();
        let mut order = vec![];
        let mut visit = vec![(n, f, false)];
        while let Some((m, g, done)) = visit.pop() {
            if order.contains(&(m, g)) {
                continue;
            }
            if done {
                order.push((m, g));
                continue;
            }
            visit.push((m, g, true));
            for &(a, b, i) in &reads {
                if (a, b) == (m, g) {
                    let slot = self.plan.nodes[a].bound[i].expect("a fused read is bound");
                    let (w, h) = self.plan.writer[&slot];
                    visit.push((w, h, false));
                }
            }
        }
        order
    }

    /// While checking: keeps the state of each node a compared function of `calls` writes, as
    /// it is before they run, once a frame.
    pub(super) fn keep_starts(&mut self, calls: &[(usize, usize)]) {
        let Some(c) = &self.checking else {
            return;
        };
        let nodes: Vec<usize> = calls
            .iter()
            .filter(|&&(n, f)| c.functions.contains(&(n, f)) && self.plan.nodes[n].decl.functions[f].writes_state())
            .map(|&(n, _)| n)
            .collect();
        for n in nodes {
            if !self.starts.contains_key(&n) {
                let words = self.state_words(n);
                self.starts.insert(n, words);
            }
        }
    }

    /// After a frame while built code is checked: runs each compared function's other form
    /// beside the one the frame ran, on that frame's values and from the state the function
    /// started with, and compares their outputs and written state; the frame's own are put
    /// back. When the last frame to check is done, the built form replaces the dynamic one if
    /// that ran.
    pub(super) fn check_built(&mut self) {
        let Some(mut c) = self.checking.take() else {
            return;
        };
        let dynamic = matches!(c.shown, Shown::Built { .. });
        let list = match &mut c.shown {
            Shown::Dynamic { made, .. } | Shown::Built { made } => made,
        };
        let mut made: HashMap<(usize, usize, usize), (Built, Vec<Bind>)> = std::mem::take(list).into_iter().collect();
        for &(n, f) in &c.functions {
            let name = self.plan.name(n, f);
            let k = match self.checks.iter().position(|x| x.function == name) {
                Some(k) => k,
                None => {
                    self.checks.push(SwapCheck { function: name, frames: 0, equal: Ok(1.0) });
                    self.checks.len() - 1
                }
            };
            let got = self.compare_beside(n, f, dynamic, &mut made);
            let x = &mut self.checks[k];
            match got {
                Ok(share) => {
                    x.frames += 1;
                    if let Ok(min) = &mut x.equal {
                        *min = min.min(share);
                    }
                }
                Err(why) => x.equal = Err(why),
            }
        }
        *list = made.into_iter().collect();
        self.starts.clear();
        c.left -= 1;
        if c.left > 0 {
            self.checking = Some(c);
        } else if let Shown::Dynamic { form, made } = c.shown {
            self.swap(form, made);
        }
    }

    /// Runs function `f` of node `n` again in its other form (the dynamic form if `dynamic`,
    /// else the built one), with `made` its builds swapped in, and gives the smallest share of
    /// elements equal to the frame's; or why it cannot be compared.
    fn compare_beside(
        &mut self,
        n: usize,
        f: usize,
        dynamic: bool,
        made: &mut HashMap<(usize, usize, usize), (Built, Vec<Bind>)>,
    ) -> Result<f64, String> {
        if self.rounds.iter().any(|r| r.body.contains(&(n, f))) {
            return Err("runs in the rounds of an iterated edge, of which only the last round's values remain".into());
        }
        let run = if dynamic { self.beside(n, f, &self.plan.inline) } else { vec![(n, f)] };
        if let Some(&(m, g)) =
            run.iter().find(|&&(m, g)| (m, g) != (n, f) && self.plan.nodes[m].decl.functions[g].writes_state())
        {
            return Err(format!("its fused writer {} writes state", self.plan.name(m, g)));
        }
        let outs_of = |p: &Program, m: usize, g: usize| -> Vec<usize> {
            (0..p.plan.nodes[m].slots.len())
                .filter(|&q| p.plan.nodes[m].decl.functions[g].writes_output(q))
                .map(|q| p.plan.nodes[m].slots[q])
                .collect()
        };
        let outs = outs_of(self, n, f);
        if let Some(&slot) = outs.iter().find(|&&s| self.plan.ports[s].stored.is_none()) {
            return Err(format!("output slot {slot} has no stored form to compare"));
        }
        let state = self.plan.nodes[n].decl.functions[f].writes_state();
        let start = match (state, self.starts.get(&n)) {
            (false, _) => None,
            (true, Some(Ok(words))) => Some(words.clone()),
            (true, Some(Err(why))) => return Err(why.clone()),
            (true, None) => return Err("it did not run this frame".into()),
        };
        let shown: Vec<Vec<u32>> = outs.iter().map(|&s| self.words_of(s)).collect();
        let shown_state = match start {
            Some(_) => Some(self.state_words(n)?),
            None => None,
        };
        let mut touched: Vec<usize> = run.iter().flat_map(|&(m, g)| outs_of(self, m, g)).collect();
        touched.sort();
        touched.dedup();
        let kept: Vec<Slot> = touched.iter().map(|&s| std::mem::take(&mut self.slots[s])).collect();
        if let Some(words) = start {
            self.set_state(n, words);
        }
        let keys: Vec<(usize, usize, usize)> =
            run.iter().flat_map(|&(m, g)| self.exec[m].iter().map(move |&e| (m, g, e))).collect();
        let old: Vec<_> = keys
            .iter()
            .map(|k| match made.remove(k) {
                Some(b) => self.built.insert(*k, b),
                None => self.built.remove(k),
            })
            .collect();
        for &(m, g) in &run {
            // A fused function runs on one back end (the fusion rule), as its writers do.
            let e = self.exec[m][0];
            self.running = vec![(m, g)];
            self.run_on(m, g, e, ALL);
        }
        self.running.clear();
        for (k, old) in keys.iter().zip(old) {
            if let Some(b) = self.built.remove(k) {
                made.insert(*k, b);
            }
            if let Some(old) = old {
                self.built.insert(*k, old);
            }
        }
        let mut share = 1.0f64;
        for (j, &s) in outs.iter().enumerate() {
            let other = self.words_of(s);
            let per = self.plan.ports[s].stored.expect("checked").words.max(1);
            share = share.min(equal_share(&other, &shown[j], per));
        }
        if let Some(words) = shown_state {
            let other = self.state_words(n)?;
            for (a, b) in other.iter().zip(&words) {
                share = share.min(equal_share(a, b, 1));
            }
            if other.len() != words.len() {
                share = 0.0;
            }
            self.set_state(n, words);
        }
        for (&s, slot) in touched.iter().zip(kept) {
            self.slots[s] = slot;
        }
        Ok(share)
    }

    /// How the fused functions compared with the dynamic form before the swap (empty when no
    /// check was made, or not yet).
    pub fn swap_checks(&self) -> &[SwapCheck] {
        &self.checks
    }
}
