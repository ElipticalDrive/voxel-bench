//! Regions of an edge type's values, which ports state they accept or give.
use super::*;

/// A region of the values of one edge type, stated by the edge type: a name for reports and a
/// test of a value. A technique states the regions of inputs it
/// accepts ([`Port::within`]); a generator states the regions it can be asked to stay inside,
/// and how. A region may take a number (a tolerance) from a knob of the node stating it
/// ([`Takes::Knob`]): the test and the generator staying inside are given the knob's value.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    /// The region's name, for reports.
    pub name: &'static str,
    /// The carried type of the values it is a region of.
    pub ty: fn() -> TypeId,
    /// The number it takes, if any.
    pub takes: Takes,
    /// Whether a value lies inside, given the number (0 when it takes none).
    pub test: fn(&Value, f64) -> bool,
}

/// The number a [`Region`] takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Takes {
    /// None.
    Nothing,
    /// The value of this knob of the node stating the region.
    Knob(&'static str),
    /// This number.
    Number(f64),
}

impl Region {
    /// The region of a node whose knobs have the values `knob` gives.
    pub fn at(self, knob: impl Fn(&str) -> f64) -> Region {
        match self.takes {
            Takes::Knob(k) => Region { takes: Takes::Number(knob(k)), ..self },
            _ => self,
        }
    }
    /// Whether `v` lies inside; panics while its number is a knob's whose value is not given
    /// ([`Region::at`]).
    pub fn contains(&self, v: &Value) -> bool {
        match self.takes {
            Takes::Nothing => (self.test)(v, 0.0),
            Takes::Number(n) => (self.test)(v, n),
            Takes::Knob(k) => panic!("region `{}` takes the value of knob `{k}`, which is not given", self.name),
        }
    }
}

/// The same region of the same type, whatever its number.
impl PartialEq for Region {
    fn eq(&self, other: &Region) -> bool {
        self.name == other.name && (self.ty)() == (other.ty)()
    }
}

/// A port's region and the knob setting of its node it holds under (each knob at the value
/// given; empty: always).
#[derive(Clone, Copy, Debug)]
pub struct Within {
    /// The region.
    pub region: Region,
    /// The (knob, value) settings of the node under which it holds; all must match.
    pub when: &'static [(&'static str, f64)],
}

impl Within {
    /// Whether it holds for a node made with `knobs`, `default` giving the value of each knob
    /// not in them.
    pub fn holds(&self, knobs: &[(&str, f64)], default: impl Fn(&str) -> f64) -> bool {
        self.when.iter().all(|(k, v)| knobs.iter().find(|(n, _)| n == k).map_or_else(|| default(k), |(_, x)| *x) == *v)
    }
}
