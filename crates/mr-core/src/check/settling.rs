//! How a component that needs time to settle comes to its result ([`Component::settles`]): beside
//! its ordinary check, which stays as it is, it runs once per API over as many frames as it states,
//! at its defaults, its first placement there and the first seed, fed as in the first way of its
//! check. All it is fed stands still ([`Kept::Still`]), the frame's number going on, so that what
//! changes is its own doing. An input that is its own earlier output is fed that output by a late
//! edge, and the reference's its own ([`own_earlier`]).
//!
//! Each frame is measured as the ordinary score is, output by output: the share of the elements
//! differing from the reference's, and for each kind of difference counted in steps the largest.
//! Of each the means over the ranges of frames between powers of two are kept (frame 1; 2; 3-4;
//! 5-8; ...), coarse on purpose, and the worst frame, which a mean over many hides. It is a
//! measurement, never judged.
use super::*;

/// The most frames a component states it needs to settle: eight ranges.
pub const MOST: u32 = 128;

/// What the third field of a record's line saying how an output settled starts with.
pub const SETTLING: &str = "settling=";

/// The comment line a record holding a field of [`SETTLING`] adds to its head.
pub const HEAD: &str = "# settling=N frames: over N frames of inputs standing still, the means over frame 1, 2, 3-4, 5-8, ... of the share of elements differing, and of the largest STEPS of each KIND counted in steps, each with its worst frame; a measurement, never judged.\n";

/// What the share of elements differing is called among the measures of a [`Settled`].
const DIFFERING: &str = "differing";

/// How one output settled.
#[derive(Clone, Debug, PartialEq)]
pub struct Settled {
    /// The output's name.
    pub output: String,
    /// The frames it ran.
    pub frames: u32,
    /// Per measure of a frame's score, how it went: first the share of the elements differing.
    pub measures: Vec<Course>,
}

/// How one measure of a frame's score went over the frames; its numbers of four digits.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// `differing`, or the kind of difference whose largest steps it says.
    pub of: String,
    /// Its mean over each range of frames between powers of two: frame 1; 2; 3-4; 5-8; ...
    pub means: Vec<f64>,
    /// Its largest value in a frame.
    pub worst: f64,
    /// The first frame of that value, counted from 1.
    pub at: usize,
}

/// `v` to four digits, as a record holds it.
fn short(v: f64) -> f64 {
    format!("{v:.3e}").parse().expect("a number")
}

impl Course {
    /// Of measure `of`, `values` frame by frame.
    fn new(of: &str, values: &[f64]) -> Course {
        let mut means = vec![];
        let (mut from, mut to) = (0, 1);
        while from < values.len() {
            let range = &values[from..to.min(values.len())];
            means.push(short(range.iter().sum::<f64>() / range.len() as f64));
            (from, to) = (to, 2 * to);
        }
        let worst = values.iter().copied().fold(0.0, f64::max);
        let at = values.iter().position(|v| *v == worst).map_or(1, |k| k + 1);
        Course { of: of.into(), means, worst: short(worst), at }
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
        let measures = measures.iter().map(|m| Course::read(m)).collect::<Option<_>>()?;
        Some(Settled { output: output.into(), frames, measures })
    }
}

/// The fields of its line, tab-separated, without the key and the output.
impl std::fmt::Display for Settled {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{SETTLING}{} frames", self.frames)?;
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
        let mut courses: Vec<Frames> = vec![];
        for frame in 0..self.frames as usize {
            let outputs = p.next_stored().map_err(|why| failed(&format!("frame {}", frame + 1), &why))?;
            let outputs = candidates.as_asked(outputs);
            for (out, words, stored) in &outputs {
                let zeros = if contract { vec![0; words.len()] } else { vec![] };
                let answer = |k| outputs.iter().find(|(n, ..)| *n == ref_output(out, k)).map(|(_, w, _)| &w[..]);
                let answers: Vec<&[u32]> = if contract { vec![&zeros] } else { (0..ranks).map_while(answer).collect() };
                if answers.is_empty() {
                    continue;
                }
                let mut compared = Compared::new(out, stored);
                compared.add_any(words, &answers);
                let k = courses.iter().position(|c| c.output == *out).unwrap_or_else(|| {
                    courses.push(Frames { output: out.clone(), measures: vec![(DIFFERING, vec![])], compared: 0 });
                    courses.len() - 1
                });
                courses[k].add(frame, &compared);
            }
        }
        Ok(courses.into_iter().filter(|c| c.compared > 0).map(|c| c.settled(self.frames)).collect())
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

/// The measures of one output, frame by frame.
struct Frames {
    output: String,
    /// Each by what it is of, its value per frame.
    measures: Vec<(&'static str, Vec<f64>)>,
    /// The elements compared in all.
    compared: usize,
}

impl Frames {
    /// Takes in frame `frame` (the first 0), compared so: a kind first met now was 0 before.
    fn add(&mut self, frame: usize, c: &Compared) {
        self.compared += c.total;
        let steps = c.kinds.iter().filter_map(|k| Some((k.name, k.largest? as f64)));
        let share = (c.total - c.equal) as f64 / c.total.max(1) as f64;
        for (of, value) in std::iter::once((DIFFERING, share)).chain(steps) {
            let k = self.measures.iter().position(|m| m.0 == of).unwrap_or_else(|| {
                self.measures.push((of, vec![]));
                self.measures.len() - 1
            });
            let values = &mut self.measures[k].1;
            values.resize(frame, 0.0);
            values.push(value);
        }
    }

    fn settled(mut self, frames: u32) -> Settled {
        self.measures.iter_mut().for_each(|m| m.1.resize(frames as usize, 0.0));
        Settled { output: self.output, frames, measures: self.measures.iter().map(|(of, values)| Course::new(of, values)).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The means are over frame 1, 2, 3-4, 5-8, ...: at most eight; the worst frame is the first of
    /// the largest value; the line reads back as it was, and no other does.
    #[test]
    fn a_course_is_its_means_over_ranges_doubling() {
        let one_bad: Vec<f64> = (1..=128).map(|f| if f == 70 { 1.0 } else { 0.0 }).collect();
        let c = Course::new("differing", &one_bad);
        assert_eq!((&c.means[..], c.worst, c.at), (&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.01562][..], 1.0, 70));
        let falling = Course::new("level", &[8.0, 4.0, 2.0, 1.0]);
        assert_eq!((&falling.means[..], falling.worst, falling.at), (&[8.0, 4.0, 1.5][..], 8.0, 1));
        let settled = Settled { output: "out".into(), frames: 128, measures: vec![c, falling] };
        let line = settled.to_string();
        assert_eq!(line, "settling=128 frames\tdiffering=0,0,0,0,0,0,0,0.01562 worst 1 at 70\tlevel=8,4,1.5 worst 8 at 1");
        assert_eq!(Settled::read("out", &line.split('\t').collect::<Vec<_>>()), Some(settled));
        for wrong in ["settling=x frames", "settling=8 frames\tdiffering=0", "settling=8 frames\tdiffering=0,x worst 0 at 1"] {
            assert_eq!(Settled::read("out", &wrong.split('\t').collect::<Vec<_>>()), None, "{wrong}");
        }
    }
}
