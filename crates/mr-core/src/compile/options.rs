//! How a graph is compiled.

use crate::{KnobDecl, Mode};

/// When the code fusion asks for is built. Either way the outputs are those of the same graph;
/// only when the fused form starts running differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builds {
    /// In the background: the graph runs at once in its dynamic form (fusion's reads stored),
    /// and the fused form replaces it between two runs when every build is ready
    /// (`Program::building`, `Program::finish_builds`). A build that fails leaves the
    /// dynamic form running, the failure shown (`Program::build_failures`).
    Background,
    /// Before `Program::compile` returns, which fails if a build does.
    Wait,
}

/// Which parts in lockstep are merged into one ([`crate::lockstep`]): two parts merged run as
/// one, in turn, each node still on the cores of its own unit. The outputs are the same at every
/// setting; a merge across units loses only that the two run at once. Parts on two machines meet
/// only through gates, which no part runs across, so are never merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// None: every part runs as the program split it.
    Off,
    /// Parts on the cores of one unit, the placement the program states kept.
    Unit,
    /// Parts on units of one machine too, which one compiled part holds.
    Machine,
}

/// A value an option can have, as the number a knob holds.
pub trait OptionValue: Sized {
    /// Its distinct modes as a knob's (empty: a magnitude).
    const MODES: &'static [Mode];
    /// The knob's value for it.
    fn to_f64(&self) -> f64;
    /// It from a knob's value, or what the value must be.
    fn from_f64(value: f64) -> Result<Self, String>;
}

impl OptionValue for bool {
    const MODES: &'static [Mode] = &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }];
    fn to_f64(&self) -> f64 {
        *self as u8 as f64
    }
    fn from_f64(value: f64) -> Result<bool, String> {
        Ok(value == 1.0)
    }
}

impl OptionValue for Builds {
    const MODES: &'static [Mode] = &[Mode { value: 0.0, name: "background" }, Mode { value: 1.0, name: "wait" }];
    fn to_f64(&self) -> f64 {
        (*self == Builds::Wait) as u8 as f64
    }
    fn from_f64(value: f64) -> Result<Builds, String> {
        Ok(if value == 1.0 { Builds::Wait } else { Builds::Background })
    }
}

impl OptionValue for Merge {
    const MODES: &'static [Mode] =
        &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "unit" }, Mode { value: 2.0, name: "machine" }];
    fn to_f64(&self) -> f64 {
        *self as u8 as f64
    }
    fn from_f64(value: f64) -> Result<Merge, String> {
        [Merge::Off, Merge::Unit, Merge::Machine].into_iter().find(|m| m.to_f64() == value).ok_or_else(|| "0, 1 or 2".into())
    }
}

impl OptionValue for u32 {
    const MODES: &'static [Mode] = &[];
    fn to_f64(&self) -> f64 {
        *self as f64
    }
    fn from_f64(value: f64) -> Result<u32, String> {
        if value.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&value) {
            Ok(value as u32)
        } else {
            Err("a whole number from 0".into())
        }
    }
}

/// Declares the options: each once, as its field, default, knob and how a record of a run says
/// it. The struct, its default, [`Options::KNOBS`], [`Options::get`] and [`Options::with`] all
/// come from these lines, and so does everything that lists the options (the command line, the
/// editor's worker).
macro_rules! options {
    ($(#[$smeta:meta])* pub struct Options {
        $($(#[$meta:meta])* $name:ident: $ty:ty = $default:expr,
            words $words:literal, says $says:expr, doc $doc:literal;)*
    }) => {
        $(#[$smeta])*
        pub struct Options {
            $($(#[$meta])* pub $name: $ty,)*
        }

        impl Default for Options {
            fn default() -> Options {
                Options { $($name: <$ty as OptionValue>::from_f64($default).expect("a default is a value"),)* }
            }
        }

        impl Options {
            /// Each option as a knob, for who shows and sets them by name ([`Options::get`],
            /// [`Options::with`]), with what it is called in words.
            pub const KNOBS: &'static [OptionDecl] = &[$(OptionDecl {
                words: $words,
                says: $says,
                knob: KnobDecl {
                    name: stringify!($name),
                    default: $default,
                    doc: $doc,
                    modes: <$ty as OptionValue>::MODES,
                    ..KnobDecl::NONE
                },
                get: |o| OptionValue::to_f64(&o.$name),
                put: |o, v| {
                    o.$name = OptionValue::from_f64(v)?;
                    Ok(())
                },
            },)*];
        }
    };
}

options! {
    /// How a graph is compiled.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Options {
        /// Apply the fusion rules (on by default). Off, every function runs with its outputs
        /// stored, whatever the graph's edges ask: the dynamic form fused builds are checked
        /// against.
        fuse: bool = 1.0, words "fuse", says ["fused", "unfused"],
            doc "apply the fusion rules; off, every function runs with its outputs stored, whatever the graph's edges ask";
        /// When fused code is built ([`Builds`]).
        builds: Builds = 0.0, words "builds", says ["", ""],
            doc "when fused code is built: in the background (the dynamic form runs until it is ready), or before the first run";
        /// On how many runs built code is run beside the dynamic form it replaces and their
        /// outputs compared (`Program::swap_checks`): built in the background (before the swap),
        /// built before the first run (from it), rebuilt for a knob change (from the next run).
        /// 0: none, at no cost. A difference is shown, not refused.
        swap_checks: u32 = 1.0, words "swap checks", says ["", ""],
            doc "on how many runs built code is run beside the dynamic form it replaces and their outputs compared; 0: none";
        /// Build for the machine the program runs on, with its own instruction set (on by
        /// default). Off, an API that chooses an instruction set builds for any machine of this
        /// one's architecture. Every valid graph runs either way.
        for_machine: bool = 1.0, words "for this machine", says ["builds for this machine", "baseline builds"],
            doc "build for this machine, with its own instruction set; off, for any of its architecture";
        /// Make every gated plain edge asynchronous where its input takes asynchronous edges
        /// (off by default); the edge report says which edges it changed and which it could not.
        gates_async: bool = 0.0, words "gates async", says ["gates as written", "gates async"],
            doc "make every gated edge asynchronous where its input takes asynchronous edges";
        /// Skip a pure function reading what it read when it last ran, its outputs keeping last
        /// run's values (on by default). Off, every function scheduled runs in every run.
        skip_unchanged: bool = 1.0, words "skip unchanged", says ["", "unchanged run"],
            doc "skip a pure function reading what it read when it last ran, its outputs keeping their values; off, every function runs each time";
        /// Remove from the code a back end makes what the values known when it is made decide
        /// (on by default). Off, the code is left as made; no result changes either way.
        fold: bool = 1.0, words "fold", says ["", "unfolded code"],
            doc "remove from the code a back end makes what the values known then decide; off, the code is left as made";
        /// Join a round's value into the rounds' before it on the device holding both, where its
        /// back end can and the host does not read it between rounds (on by default). Off, each
        /// round's value is read back and joined on the host.
        join_on_device: bool = 1.0, words "join rounds on device", says ["", "rounds joined on the host"],
            doc "join a round's value into those before it on the device holding them; off, each round's value is read back and joined on the host";
        /// Write to a device only the runs of words that changed since the buffer was last written,
        /// where its back end writes in place (on by default). Off, a value sent is uploaded whole.
        write_changed: bool = 1.0, words "write changed words", says ["", "values written whole"],
            doc "write to a device only the words that changed since it was last written; off, a value sent is uploaded whole";
        /// Measure the wall time of each function run in the process's own code (off by
        /// default): `Program::times`. Off, nothing is measured and nothing is paid for it.
        time_functions: bool = 0.0, words "time functions", says ["", "functions timed"],
            doc "measure the wall time of each function the last run ran in the process's own code; one on a device is said not measured";
        /// Run the producers of asynchronous edges on the caller's thread, after each run of its
        /// part, each once at most, in the order of the graph's parts (off by default): the same
        /// inputs give the same order of runs. Off, the scheduler runs each part when what it needs
        /// is there, on every core, in no order.
        deterministic: bool = 0.0, words "deterministic", says ["", "deterministic schedule"],
            doc "run the producers of asynchronous edges after each run of the caller's part, once at most, in a fixed order; off, whenever what each needs is there";
        /// Which parts in lockstep are merged into one ([`Merge`]): none, those on one unit (the
        /// default), or those on units of one machine too. The outputs are the same at each.
        merge: Merge = 1.0, words "merge parts", says ["", ""],
            doc "which parts in lockstep run as one: off, those on one unit, or those on units of one machine too; the outputs are the same at each";
        /// How many programs compiled for combinations of the switchable set are kept besides
        /// the present one and those a single switch away (`Program::switching`), the least
        /// recently used dropped beyond it.
        kept_paths: u32 = 2.0, words "kept paths", says ["", ""],
            doc "how many programs compiled for other combinations of the switchable features are kept besides those one switch away";
        /// Over how many runs fewer outputs must have been asked for (`Program::want_outputs`)
        /// before a program leaving out the others is compiled (`Program::asking`); 0: at once.
        /// An output asked for that the program does not compute is compiled for at once.
        narrow_after: u32 = 30.0, words "narrow after runs", says ["", ""],
            doc "over how many runs fewer outputs must be asked for before a program computing only those is compiled; 0: at once";
        /// How many seconds a read waits for a device to finish what was submitted to it before
        /// the program fails, naming the calls it submitted ([`crate::unfinished`]); 0: without
        /// end. Set per program, since how long its work may take is the program's to say, not
        /// the device's. The default is far beyond any one run and short enough to wait out. A
        /// device computed on the processor, slow without being stuck, has no limit.
        device_wait: u32 = 30.0, words "device wait (s)", says ["", ""],
            doc "how many seconds a device may take to finish what was submitted to it before the program fails, naming the calls; 0: no limit; a software device has none";
    }
}

/// An option as a knob.
#[derive(Clone, Debug)]
pub struct OptionDecl {
    /// What it is called where it is shown.
    pub words: &'static str,
    /// How a record of a run says it has its default and says it has another value (empty:
    /// not said).
    pub says: [&'static str; 2],
    /// Its name, default and modes as a knob's.
    pub knob: KnobDecl,
    /// Its value in options, as a knob's.
    pub get: fn(&Options) -> f64,
    /// Sets it, or says what the value must be.
    pub put: fn(&mut Options, f64) -> Result<(), String>,
}

impl Options {
    /// The longest a read waits for its device, if it has a limit ([`Options::device_wait`]).
    pub(crate) fn wait_limit(&self) -> Option<std::time::Duration> {
        (self.device_wait > 0).then(|| std::time::Duration::from_secs(self.device_wait.into()))
    }

    /// The option named `name` ([`Options::KNOBS`]).
    pub fn get(&self, name: &str) -> Option<f64> {
        Options::KNOBS.iter().find(|d| d.knob.name == name).map(|d| (d.get)(self))
    }

    /// With the option named `name` set to `value`, or why it cannot be.
    pub fn with(self, name: &str, value: f64) -> Result<Options, String> {
        let names = || Options::KNOBS.iter().map(|k| k.knob.name).collect::<Vec<_>>().join(", ");
        let decl = Options::KNOBS.iter().find(|d| d.knob.name == name).ok_or_else(|| format!("no option `{name}` (there are: {})", names()))?;
        let modes = decl.knob.modes;
        let one = |m: &Mode| format!("{} ({})", m.value, m.name);
        if !modes.is_empty() && !modes.iter().any(|m| m.value == value) {
            return Err(format!("option `{name}` is {}, not {value}", modes.iter().map(one).collect::<Vec<_>>().join(" or ")));
        }
        let mut to = self;
        (decl.put)(&mut to, value).map_err(|e| format!("option `{name}` is {e}, not {value}"))?;
        Ok(to)
    }

    /// With the option `NAME=VALUE` set, VALUE a number or the name of one of the option's modes.
    pub fn with_word(self, word: &str) -> Result<Options, String> {
        let (name, value) = word.split_once('=').ok_or_else(|| format!("`{word}` is not NAME=VALUE"))?;
        let mode = Options::KNOBS.iter().find(|d| d.knob.name == name).and_then(|d| d.knob.modes.iter().find(|m| m.name == value));
        let value = match mode {
            Some(m) => m.value,
            None => value.parse().map_err(|_| format!("bad value in `{word}`"))?,
        };
        self.with(name, value)
    }

    /// The options that are not at their defaults, as `(name, value)`.
    pub fn changed(&self) -> impl Iterator<Item = (&'static str, f64)> + '_ {
        Options::KNOBS.iter().map(|d| (d.knob.name, (d.get)(self), d.knob.default)).filter(|o| o.1 != o.2).map(|o| (o.0, o.1))
    }
}
