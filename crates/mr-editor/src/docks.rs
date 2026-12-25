//! Where the panes are: in the centre, in one of three docks around it (the right one of two
//! groups of tabs, one above the other), or in windows of their own. Every pane is in exactly
//! one place. The values taken out of the View are panes among them while their programs are open:
//! where each is, is kept with its program ([`crate::boundary::Around::panes`]), not here.
use std::collections::HashSet;

use crate::ui::panes::{PANES, Pane};

/// A dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Bottom,
}

/// A group of tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Left,
    Right,
    RightLower,
    Bottom,
}

/// Where a pane can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Centre,
    Group(Group),
    /// In a window of its own.
    Window,
}

impl Side {
    pub const ALL: [(Side, &'static str); 3] = [(Side::Left, "left"), (Side::Right, "right"), (Side::Bottom, "bottom")];

    /// Its groups.
    pub fn groups(self) -> &'static [Group] {
        match self {
            Side::Left => &[Group::Left],
            Side::Right => &[Group::Right, Group::RightLower],
            Side::Bottom => &[Group::Bottom],
        }
    }

    pub fn named(name: &str) -> Option<Side> {
        Side::ALL.iter().find(|s| s.1 == name).map(|s| s.0)
    }
}

impl Group {
    pub const ALL: [(Group, &'static str); 4] =
        [(Group::Left, "left"), (Group::Right, "right"), (Group::RightLower, "right-lower"), (Group::Bottom, "bottom")];

    pub fn side(self) -> Side {
        match self {
            Group::Left => Side::Left,
            Group::Right | Group::RightLower => Side::Right,
            Group::Bottom => Side::Bottom,
        }
    }

    pub fn named(name: &str) -> Option<Group> {
        Group::ALL.iter().find(|g| g.1 == name).map(|g| g.0)
    }

    pub fn name(self) -> &'static str {
        Group::ALL[self as usize].1
    }
}

impl Place {
    pub const ALL: [Place; 6] = [
        Place::Centre,
        Place::Group(Group::Left),
        Place::Group(Group::Right),
        Place::Group(Group::RightLower),
        Place::Group(Group::Bottom),
        Place::Window,
    ];

    pub fn named(name: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Place::Centre => "centre",
            Place::Group(g) => g.name(),
            Place::Window => "window",
        }
    }
}

/// A group's panes, the one in front counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabs {
    pub panes: Vec<Pane>,
    pub front: usize,
}

/// A pane in a window of its own, and the group it returns to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Torn {
    pub pane: Pane,
    pub back: Group,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Docks {
    pub centre: Option<Pane>,
    pub windows: Vec<Torn>,
    tabs: [Tabs; 4],
    collapsed: [bool; 3],
    /// Each dock's share of the window, the upper right group's of its dock.
    sizes: [f32; 3],
    split: f32,
}

/// The shares of the window a dock can have.
const SHARES: std::ops::RangeInclusive<f32> = 0.05..=0.85;

impl Docks {
    /// No pane anywhere.
    fn empty() -> Docks {
        Docks { centre: None, windows: vec![], tabs: Default::default(), collapsed: [false; 3], sizes: [0.28, 0.45, 0.2], split: 0.58 }
    }
}

impl Default for Docks {
    /// Every pane where it starts.
    fn default() -> Docks {
        let mut d = Docks::empty();
        PANES.iter().for_each(|a| d.add(a.pane));
        d.collapsed = [true, false, true];
        d
    }
}

impl Docks {
    /// Adds a pane that is nowhere, where it starts.
    fn add(&mut self, p: Pane) {
        match p.about().home {
            Place::Centre if self.centre.is_none() => self.centre = Some(p),
            Place::Window => self.windows.push(Torn { pane: p, back: home(p) }),
            _ => self.tabs[home(p) as usize].panes.push(p),
        }
    }

    pub fn tabs(&self, g: Group) -> &Tabs {
        &self.tabs[g as usize]
    }

    pub fn collapsed(&self, s: Side) -> bool {
        self.collapsed[s as usize]
    }

    /// The share of the window `s` has.
    pub fn size(&self, s: Side) -> f32 {
        self.sizes[s as usize]
    }

    /// The upper group's share of the right dock.
    pub fn split(&self) -> f32 {
        self.split
    }

    /// Whether no pane is in it.
    pub fn is_empty(&self, s: Side) -> bool {
        s.groups().iter().all(|g| self.tabs(*g).panes.is_empty())
    }

    /// The group of `s` a pane put there goes to.
    pub fn main(&self, s: Side) -> Group {
        let full = s.groups().iter().find(|g| !self.tabs(**g).panes.is_empty());
        *full.unwrap_or(&s.groups()[0])
    }

    /// Whether `p` is anywhere: every pane of the table is.
    pub fn holds(&self, p: Pane) -> bool {
        self.place(p) != Place::Window || self.windows.iter().any(|t| t.pane == p)
    }

    /// The values taken out of the View that are panes here.
    pub fn taken(&self) -> Vec<Pane> {
        let all = self.tabs.iter().flat_map(|t| &t.panes).chain(&self.centre).chain(self.windows.iter().map(|t| &t.pane));
        all.copied().filter(|p| matches!(p, Pane::View(_))).collect()
    }

    /// The values taken out of the View are `all` and no others, each where it says. One new
    /// here comes behind the tabs there are, its dock as it is.
    pub fn take_out(&mut self, all: &[(Pane, Place)]) {
        for p in self.taken().into_iter().filter(|p| !all.iter().any(|a| a.0 == *p)) {
            self.remove(p);
        }
        for &(p, to) in all {
            match to {
                Place::Group(g) if !self.holds(p) => self.tabs[g as usize].panes.push(p),
                _ => self.put(p, to),
            }
        }
    }

    /// Where `p` is.
    pub fn place(&self, p: Pane) -> Place {
        if self.centre == Some(p) {
            return Place::Centre;
        }
        match Group::ALL.iter().find(|g| self.tabs(g.0).panes.contains(&p)) {
            Some(g) => Place::Group(g.0),
            None => Place::Window,
        }
    }

    /// Whether `p` is drawn as it is (not behind another, in an open dock).
    pub fn visible(&self, p: Pane) -> bool {
        match self.place(p) {
            Place::Group(g) => !self.collapsed(g.side()) && self.tabs(g).panes.get(self.tabs(g).front) == Some(&p),
            _ => true,
        }
    }

    /// Takes `p` out of where it is: the group and place in it another goes to in its stead.
    fn remove(&mut self, p: Pane) -> (Group, usize) {
        if self.centre == Some(p) {
            self.centre = None;
            return (home(p), usize::MAX);
        }
        if let Some(i) = self.windows.iter().position(|t| t.pane == p) {
            return (self.windows.remove(i).back, usize::MAX);
        }
        let Place::Group(g) = self.place(p) else { return (home(p), usize::MAX) };
        let t = &mut self.tabs[g as usize];
        let i = t.panes.iter().position(|q| *q == p).unwrap_or(0);
        t.panes.remove(i);
        if t.front > i || t.front >= t.panes.len() {
            t.front = t.front.saturating_sub(1);
        }
        if self.is_empty(g.side()) {
            self.collapsed[g.side() as usize] = false;
        }
        (g, i)
    }

    fn insert(&mut self, p: Pane, g: Group, at: usize) {
        let t = &mut self.tabs[g as usize];
        let at = at.min(t.panes.len());
        t.panes.insert(at, p);
        t.front = at;
        self.collapsed[g.side() as usize] = false;
    }

    /// Takes `p` to `to`; a pane in the centre before goes where `p` was.
    pub fn put(&mut self, p: Pane, to: Place) {
        if self.holds(p) && self.place(p) == to {
            return;
        }
        let from = self.remove(p);
        match to {
            Place::Centre => {
                if let Some(q) = self.centre.replace(p) {
                    self.insert(q, from.0, from.1);
                }
            }
            Place::Group(g) => self.insert(p, g, usize::MAX),
            Place::Window => self.windows.push(Torn { pane: p, back: from.0 }),
        }
    }

    /// Takes `p`'s tab into `g` before the tab now `at`-th there (counted with `p` where it is),
    /// in front.
    pub fn put_at(&mut self, p: Pane, g: Group, at: usize) {
        let mut at = at;
        if let Some(i) = self.tabs(g).panes.iter().position(|q| *q == p) {
            at -= usize::from(i < at);
        }
        self.remove(p);
        self.insert(p, g, at);
    }

    /// Brings `p` in front, its dock opened.
    pub fn show(&mut self, p: Pane) {
        if let Place::Group(g) = self.place(p) {
            let t = &mut self.tabs[g as usize];
            t.front = t.panes.iter().position(|q| *q == p).unwrap_or(0);
            self.collapsed[g.side() as usize] = false;
        }
    }

    /// `p`'s tab in front, its dock as it is.
    pub fn front(&mut self, p: Pane) {
        if let Place::Group(g) = self.place(p) {
            let t = &mut self.tabs[g as usize];
            t.front = t.panes.iter().position(|q| *q == p).unwrap_or(0);
        }
    }

    /// The view in the centre, the text where it was; or back.
    pub fn swap(&mut self) {
        let to = if self.centre == Some(Pane::VIEW) { Pane::TEXT } else { Pane::VIEW };
        self.put(to, Place::Centre);
    }

    pub fn collapse(&mut self, s: Side, on: bool) {
        self.collapsed[s as usize] = on && !self.is_empty(s);
    }

    pub fn resize(&mut self, s: Side, share: f32) {
        self.sizes[s as usize] = share.clamp(*SHARES.start(), *SHARES.end());
    }

    pub(crate) fn set_split(&mut self, share: f32) {
        self.split = share.clamp(*SHARES.start(), *SHARES.end());
    }

    /// Its text form, of the panes of the table.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let kept = |p: &&Pane| matches!(p, Pane::Of(_));
        if let Some(p) = self.centre.as_ref().filter(kept) {
            out += &format!("centre {}\n", p.name());
        }
        for (g, name) in Group::ALL {
            let t = self.tabs(g);
            let names: String = t.panes.iter().filter(kept).map(|p| format!(" {}", p.name())).collect();
            if !names.is_empty() {
                out += &format!("tabs {name}{names}\n");
            }
            if let Some(p) = t.panes.get(t.front).filter(kept) {
                out += &format!("front {name} {}\n", p.name());
            }
        }
        for t in self.windows.iter().filter(|t| kept(&&t.pane)) {
            out += &format!("window {} {}\n", t.pane.name(), t.back.name());
        }
        for (s, name) in Side::ALL {
            out += &format!("size {name} {}\n", self.size(s));
            if self.collapsed(s) {
                out += &format!("collapsed {name}\n");
            }
        }
        out + &format!("split {}\n", self.split)
    }

    /// Read from its text form. A pane no longer known is left out, one not said or said again
    /// is where it starts or first was; where the centre's is no longer known, the pane that
    /// starts there takes it.
    pub fn parse(text: &str) -> Result<Docks, String> {
        let mut d = Docks::empty();
        let mut fronts = vec![];
        let mut seen = HashSet::new();
        let mut gone = false;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let bad = || format!("`{line}` says no place of a pane");
            let group = |g: &str| Group::named(g).ok_or_else(bad);
            let side = |s: &str| Side::named(s).ok_or_else(bad);
            let share = |v: &str| v.parse().ok().filter(|v: &f32| v.is_finite()).ok_or_else(bad);
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["centre", p] => {
                    d.centre = Pane::named(p).filter(|p| seen.insert(*p));
                    gone = d.centre.is_none();
                }
                ["tabs", g, panes @ ..] => {
                    let known = panes.iter().filter_map(|p| Pane::named(p)).filter(|p| seen.insert(*p));
                    d.tabs[group(g)? as usize].panes.extend(known);
                }
                ["front", g, p] => fronts.push((group(g)?, Pane::named(p))),
                ["window", p, g] => {
                    let back = group(g)?;
                    d.windows.extend(Pane::named(p).filter(|p| seen.insert(*p)).map(|pane| Torn { pane, back }));
                }
                ["size", s, v] => d.resize(side(s)?, share(v)?),
                ["split", v] => d.set_split(share(v)?),
                ["collapsed", s] => d.collapsed[side(s)? as usize] = true,
                _ => return Err(bad()),
            }
        }
        Pane::all().filter(|p| !seen.contains(p)).for_each(|p| d.add(p));
        for (g, p) in fronts {
            let t = &mut d.tabs[g as usize];
            t.front = t.panes.iter().position(|q| Some(*q) == p).unwrap_or(0);
        }
        Side::ALL.iter().for_each(|s| d.collapse(s.0, d.collapsed(s.0)));
        if gone && let Some(p) = Pane::all().find(|p| p.about().home == Place::Centre) {
            d.put(p, Place::Centre);
        }
        Ok(d)
    }
}

/// The group `p` goes to when it is nowhere else.
fn home(p: Pane) -> Group {
    match p.about().home {
        Place::Group(g) => g,
        _ => Group::Right,
    }
}
