//! How a component that needs time to settle comes to its result ([`Component::settles`]): beside
//! its ordinary check, which stays as it is, it runs once per API over as many frames as it states,
//! at its defaults, its first placement there and the first seed, fed as in the first way of its
//! check. The first frame is fed its generators' first values; the second what they give at their
//! next seed (one may give the same value every frame), which then stands still ([`Kept::Still`]),
//! the frame's number going on: so there is something to settle from, and what changes after is its
//! own doing. An input that is its own earlier output is fed that output by a late edge, and the
//! reference's its own ([`own_earlier`]).
//!
//! Each frame is measured as the ordinary score is, output by output: the share of the elements
//! differing, and for each kind of difference counted in steps the largest. It is so compared
//! twice: with what the reference gives in the same frame, which finds a fault of a late frame, and
//! with what the reference gives in the last, the settled result, which says how far it still has
//! to go ([`TO_GO`]). Where the reference itself still changed over the last two ranges, that is
//! said: its last frame is then no settled result.
//!
//! Of each measure the means over the ranges of frames between powers of two are kept (frame 1; 2;
//! 3-4; 5-8; ...), coarse on purpose, and the worst frame, which a mean over many hides (of what is
//! to go from the second frame on, the first being of another value). It is a measurement, never
//! judged.
use super::*;

/// The most frames a component states it needs to settle: eight ranges.
pub const MOST: u32 = 128;

/// What the third field of a record's line saying how an output settled starts with.
pub const SETTLING: &str = "settling=";

/// The comment line a record holding a field of [`SETTLING`] adds to its head.
pub const HEAD: &str = "# settling=N frames: fed one value in frame 1 and another, standing still, from frame 2 on, the means over frame 1, 2, 3-4, 5-8, ... of N of the share of elements differing from the reference's of the same frame, and of the largest STEPS of each KIND counted in steps, each with its worst frame; `to go`: the same against the reference's last frame, the settled result (its worst from frame 2 on), and `reference still changing` where that is none; a measurement, never judged.\n";

/// What the name of a measure against the settled result starts with.
pub const TO_GO: &str = "to go ";

/// The field saying that the reference had not settled by the last frame.
const CHANGING: &str = "reference still changing";

/// What the share of elements differing is called among the measures of a [`Settled`].
const DIFFERING: &str = "differing";

/// How one output settled.
#[derive(Clone, Debug, PartialEq)]
pub struct Settled {
    /// The output's name.
    pub output: String,
    /// The frames it ran.
    pub frames: u32,
    /// Whether the reference had not settled by the last frame: in each of the last two ranges some
    /// frame of it differs from its last.
    pub changing: bool,
    /// Per measure of a frame's score, how it went: against the reference's same frame, then
    /// against its last ([`TO_GO`]), of each first the share of the elements differing.
    pub measures: Vec<Course>,
}

/// How one measure of a frame's score went over the frames; its numbers of four digits.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// `differing`, or the kind of difference whose largest steps it says; after [`TO_GO`] where
    /// it is against the settled result.
    pub of: String,
    /// Its mean over each range of frames between powers of two: frame 1; 2; 3-4; 5-8; ...
    pub means: Vec<f64>,
    /// Its largest value in a frame (against the settled result: from the second on).
    pub worst: f64,
    /// The first frame of that value, counted from 1.
    pub at: usize,
}

/// The ranges between powers of two of `frames` frames (0 the first).
fn ranges(frames: usize) -> impl DoubleEndedIterator<Item = std::ops::Range<usize>> {
    let ends = (0..usize::BITS).map(|k| 1usize << k).take_while(move |&to| to < 2 * frames).collect::<Vec<_>>();
    ends.into_iter().map(move |to| to / 2..to.min(frames))
}

/// `v` to four digits, as a record holds it.
fn short(v: f64) -> f64 {
    format!("{v:.3e}").parse().expect("a number")
}

impl Course {
    /// Of measure `of`, `values` frame by frame, its worst sought from frame `from` (0 the first,
    /// where there are so many).
    fn new(of: String, values: &[f64], from: usize) -> Course {
        let means = ranges(values.len()).map(|r| short(values[r.clone()].iter().sum::<f64>() / r.len() as f64)).collect();
        let from = from.min(values.len().saturating_sub(1));
        let worst = values[from..].iter().copied().fold(0.0, f64::max);
        let at = values[from..].iter().position(|v| *v == worst).map_or(1, |k| from + k + 1);
        Course { of, means, worst: short(worst), at }
    }

    /// What [`Display`](std::fmt::Display) wrote.
    fn read(said: &str) -> Option<Course> {
        let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
        let (of, rest) = said.split_once('=')?;
        let (means, worst) = rest.split_once(" worst ")?;
        let (worst, at) = worst.split_once(" at ")?;
        let means = means.split(',').map(number).collect::<Option<_>>()?;
        Some(Course { of: of.into(), means, worst: number(worst)?, at: at.parse().ok()? })
    }
}

impl std::fmt::Display for Course {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let means: Vec<String> = self.means.iter().map(f64::to_string).collect();
        write!(f, "{}={} worst {} at {}", self.of, means.join(","), self.worst, self.at)
    }
}

impl Settled {
    /// Of output `output`, from the fields [`Display`](std::fmt::Display) wrote.
    pub(crate) fn read(output: &str, fields: &[&str]) -> Option<Settled> {
        let (head, measures) = fields.split_first()?;
        let frames = head.strip_prefix(SETTLING)?.strip_suffix(" frames")?.parse().ok()?;
        let (changing, measures) = match measures {
            [CHANGING, rest @ ..] => (true, rest),
            _ => (false, measures),
        };
        let measures = measures.iter().map(|m| Course::read(m)).collect::<Option<_>>()?;
        Some(Settled { output: output.into(), frames, changing, measures })
    }
}

/// The fields of its line, tab-separated, without the key and the output.
impl std::fmt::Display for Settled {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{SETTLING}{} frames", self.frames)?;
        if self.changing {
            write!(f, "\t{CHANGING}")?;
        }
        self.measures.iter().try_for_each(|m| write!(f, "\t{m}"))
    }
}

/// The inputs of `c`, which settles, that are its own output of the frame before, each with that
/// output, by index. Which they are its ports say: an input stating what it holds where no frame
/// came before ([`crate::Port::starts_as`](field@crate::Port::starts_as)) is of a frame before,
/// and unless its node type states it to be another input's ([`crate::NodeType::before`]) or it is
/// fed from round to round ([`iterations`]), of a component that builds up its result it is that
/// result: its one output of the input's type. An error where that is not one.
fn own_earlier(made: &crate::meta::Made, c: &Component) -> Result<Vec<(usize, usize)>, String> {
    let (rounds, before) = (iterations(c), before_in(made, c));
    let earlier = |i: &usize| c.inputs[*i].starts_as.is_some() && !rounds.iter().any(|r| r.1 == *i) && !before.iter().any(|b| b.0 == *i);
    let mut own = vec![];
    for i in (0..c.inputs.len()).filter(earlier) {
        let input = &c.inputs[i];
        let gives = |o: &usize| c.outputs[*o].typed() == input.typed() && c.outputs[*o].truth_of.is_none() && !rounds.iter().any(|r| r.0 == *o);
        let outputs: Vec<usize> = (0..c.outputs.len()).filter(gives).collect();
        let [o] = outputs[..] else {
            return Err(format!("its input `{}` is of the frame before, and {} of its outputs are of that type: which it is cannot be told", input.name, outputs.len()));
        };
        own.push((i, o));
    }
    Ok(own)
}

/// Why component `name` (`c`) cannot be measured settling as it states, if so.
pub(crate) fn misfit(made: &crate::meta::Made, name: &str, c: &Component) -> Option<String> {
    let frames = c.settles?;
    let why = match own_earlier(made, c) {
        _ if !frames.is_power_of_two() || frames > MOST => format!("the frames are a power of two up to {MOST}"),
        Err(why) => why,
        Ok(_) => return None,
    };
    Some(format!("component `{name}` states that it settles within {frames} frames: {why}"))
}

/// A component to be measured settling at the placement and policy of its check.
pub(super) struct Settling<'a> {
    pub(super) lib: &'a Library,
    pub(super) c: &'a Component,
    pub(super) r: &'a Component,
    pub(super) modes: &'a [(&'static str, Mode)],
    /// The way it is fed, among the candidates of its check.
    pub(super) at: At,
    pub(super) seed: u32,
    pub(super) frames: u32,
    pub(super) options: Options,
}

impl Settling<'_> {
    /// How each output compared settled, the structures made by `candidates` as `setup` says.
    pub(super) fn measured(&self, setup: &Setup, candidates: &Making) -> Result<Vec<Settled>, Unscored> {
        // Every answer a case left free allows, at once.
        let ranks = setup.rank.map_or(1, |r| r.most + 1);
        let (candidates, _) = candidates(self.seed, &Setup { ranks, ..*setup })?;
        let failed = |what: &str, why: &dyn std::fmt::Display| Unscored::failed(format!("settling over {} frames, {what}: {why}", self.frames));
        let own = own_earlier(&self.lib.made(), self.c).map_err(|why| failed("its inputs", &why))?;
        let fed = self.standing_still(&candidates, &own, ranks);
        let mut p = Program::compile_fed(&fed, self.lib, self.options).map_err(|e| refused(&[e]))?;
        let contract = probes_contract(self.c, self.r);
        // Every frame is kept, its words shared: the last says the settled result.
        let mut run = vec![];
        for frame in 1..=self.frames {
            if frame == 2 {
                self.next_seeds(&fed, &mut p).map_err(|why| failed("the values of frame 2", &why))?;
            }
            let outputs = p.next_stored().map_err(|why| failed(&format!("frame {frame}"), &why))?;
            run.push(candidates.as_asked(outputs));
        }
        let words = |frame: usize, name: &str| run[frame].iter().find(|(n, ..)| n == name).map(|(_, w, _)| &w[..]);
        let answers = |frame: usize, out: &str| (0..ranks).map_while(|k| words(frame, &ref_output(out, k))).collect::<Vec<_>>();
        let (frames, last) = (run.len(), run.len() - 1);
        let mut settled = vec![];
        for (out, _, stored) in &run[last] {
            let against = |name: &str, frame: usize, theirs: &[&[u32]]| {
                let mut compared = Compared::new(out, stored);
                compared.add_any(words(frame, name).unwrap_or_default(), theirs);
                compared
            };
            let same_frame: Vec<Compared> = if contract {
                let zeros = |f: usize| vec![0; words(f, out).map_or(0, <[u32]>::len)];
                (0..frames).map(|f| against(out, f, &[&zeros(f)])).collect()
            } else if answers(last, out).is_empty() {
                continue;
            } else {
                (0..frames).map(|f| against(out, f, &answers(f, out))).collect()
            };
            if same_frame.iter().all(|c| c.total == 0) {
                continue;
            }
            let mut measures = courses("", &same_frame, 0);
            // A contract kept has no result to settle to.
            let mut changing = false;
            if !contract {
                let end = answers(last, out);
                measures.extend(courses(TO_GO, &(0..frames).map(|f| against(out, f, &end)).collect::<Vec<_>>(), 1));
                let moved = |f: usize| against(&ref_output(out, 0), f, &end[..1]).equal < end[0].len() / stored.words.max(1);
                changing = frames > 1 && ranges(frames).rev().take(2).all(|mut r| r.any(moved));
            }
            settled.push(Settled { output: out.clone(), frames: self.frames, changing, measures });
        }
        Ok(settled)
    }

    /// Sets each generator of `fed` declaring a knob `seed` to its next one in its program `p`:
    /// one may give the same value every frame, and another only at another seed.
    fn next_seeds(&self, fed: &Generated, p: &mut Program) -> Result<(), String> {
        for (_, n) in &fed.generators {
            let declared = self.lib.component(&n.component).and_then(|c| c.knobs.iter().find(|k| k.name == "seed").map(|k| k.default_value()));
            if let Some(default) = declared {
                let seed = n.knobs.iter().rev().find(|(k, _)| k == "seed").map_or(default, |(_, v)| *v);
                p.set_knob(&n.id, "seed", seed + 1.0)?;
            }
        }
        Ok(())
    }

    /// The structure of its check fed so: each value entering it stands still, and each input of
    /// `own` is fed the output it is, late, at the checked node and at each of the reference's.
    fn standing_still(&self, candidates: &Candidates, own: &[(usize, usize)], ranks: usize) -> Generated {
        let unfed: Vec<usize> = own.iter().map(|(i, _)| *i).collect();
        let mut g = candidates.structure_but(self.lib, self.at, &unfed);
        for e in g.structure.edges.iter_mut().filter(|e| g.feeds.iter().any(|(input, _)| *input == e.from.node)) {
            e.gates.insert(0, GateSpec::holding(Kept::Still));
        }
        let late = |id: &str, from: &crate::Port, to: &crate::Port| EdgeSpec { late: true, ..edge((id, from.name), (id, to.name)) };
        for &(i, o) in own {
            let (input, output) = (&self.c.inputs[i], &self.c.outputs[o]);
            g.edge(self.lib, late("c", output, input));
            if let (Some(ri), Some(ro)) = (pairing(input, &self.r.inputs), pairing(output, &self.r.outputs)) {
                for k in 0..ranks {
                    g.edge(self.lib, late(&ref_id(k), &self.r.outputs[ro], &self.r.inputs[ri]));
                }
            }
        }
        g.structure = left_out(self.lib, self.c, self.modes, g.structure);
        g
    }
}

/// The measures of an output compared frame by frame so, their names after `prefix`, the worst of
/// each sought from frame `from` (0 the first): the share of the elements differing, then per kind
/// counted in steps the largest, 0 in a frame without it.
fn courses(prefix: &str, frames: &[Compared], from: usize) -> Vec<Course> {
    let share: Vec<f64> = frames.iter().map(|c| (c.total - c.equal) as f64 / c.total.max(1) as f64).collect();
    let mut kinds: Vec<&str> = vec![];
    for k in frames.iter().flat_map(|c| &c.kinds).filter(|k| k.largest.is_some()) {
        if !kinds.contains(&k.name) {
            kinds.push(k.name);
        }
    }
    let steps = kinds.into_iter().map(|name| {
        let largest = |c: &Compared| c.kind(name).and_then(|k| k.largest).unwrap_or(0) as f64;
        Course::new(format!("{prefix}{name}"), &frames.iter().map(largest).collect::<Vec<_>>(), from)
    });
    std::iter::once(Course::new(format!("{prefix}{DIFFERING}"), &share, from)).chain(steps).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The means are over frame 1, 2, 3-4, 5-8, ...: at most eight; the worst frame is the first of
    /// the largest value, of those from which it is sought; the line reads back as it was, and no other does.
    #[test]
    fn a_course_is_its_means_over_ranges_doubling() {
        let one_bad: Vec<f64> = (1..=128).map(|f| if f == 70 { 1.0 } else { 0.0 }).collect();
        let c = Course::new("differing".into(), &one_bad, 0);
        assert_eq!((&c.means[..], c.worst, c.at), (&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.01562][..], 1.0, 70));
        let falling = Course::new("to go level".into(), &[8.0, 4.0, 2.0, 1.0], 1);
        assert_eq!((&falling.means[..], falling.worst, falling.at), (&[8.0, 4.0, 1.5][..], 4.0, 2));
        let settled = Settled { output: "out".into(), frames: 128, changing: true, measures: vec![c, falling] };
        let line = settled.to_string();
        assert_eq!(line, "settling=128 frames\treference still changing\tdiffering=0,0,0,0,0,0,0,0.01562 worst 1 at 70\tto go level=8,4,1.5 worst 4 at 2");
        assert_eq!(Settled::read("out", &line.split('\t').collect::<Vec<_>>()), Some(settled));
        for wrong in ["settling=x frames", "settling=8 frames\tdiffering=0", "settling=8 frames\tdiffering=0,x worst 0 at 1"] {
            assert_eq!(Settled::read("out", &wrong.split('\t').collect::<Vec<_>>()), None, "{wrong}");
        }
    }
}
