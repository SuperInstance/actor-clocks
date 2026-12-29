//! # actor-clocks
//!
//! Each actor on its own clock.
//!
//! Two armies' watches, two sensors' counters, a simulation and the room it
//! models: each keeps its own time, and how the clocks relate is known only
//! within a range. Times that come from sources are windows, not points.
//! What the sources do pin down is often an *order*: this happened before
//! that, by at least a minute.
//!
//! This crate keeps all three as stated and solves them together, exactly,
//! in integers:
//!
//! - **Clocks.** Every clock `c` has an unknown offset `o_c` inside a
//!   declared range: world time = local time + `o_c`. The reference clock's
//!   range is `[0, 0]`.
//! - **Anchors.** A sourced window `[lo, hi]` (`lo < hi`; a point is refused)
//!   on one clock.
//! - **Constraints.** A sourced ordering in world time:
//!   `after − before >= min_gap` (and `<= max_gap` if given). "About ten
//!   minutes" stays a note on the constraint, never two invented times.
//!
//! Offsets are nodes of the network, not a parameter swept on a grid, so the
//! offsets that keep the whole set consistent come out as exact intervals
//! ([`Network::check`]). An inconsistent set is refused with the
//! `REFUSE-INCONSISTENT` verdict.
//!
//! **Sampling has no dice.** Sample `k` takes each free offset, then each
//! anchor in id order, at the radical inverse of `k` in a fixed prime base,
//! inside its interval as tightened by everything chosen so far. The same
//! `k` gives the same sample on any machine. For one free offset this
//! reproduces, sample for sample, the Gettysburg reference
//! (`gettys5/armyclock.py`, Stage 5 item 15), which the tests check.
//!
//! The same network serves a simulation's actors and real sensors whose
//! counters are not synchronised.
//!
//! ```
//! use actor_clocks::{Anchor, ClockSpec, Constraint, Network};
//! use honest_core::ClockId;
//!
//! let (us, cs) = (ClockId(0), ClockId(1));
//! let clocks = vec![ClockSpec::reference(us), ClockSpec::new(cs, -1200, 1200).unwrap()];
//! let anchors = vec![
//!     Anchor::new("vincent", us, 58_200, 59_400, "OR Vincent").unwrap(),
//!     Anchor::new("hood", cs, 58_500, 60_000, "OR Hood").unwrap(),
//! ];
//! let constraints = vec![Constraint::new("vincent-first", "vincent", "hood", 1, "Stage 1 C10")
//!     .unwrap()
//!     .note("about ten minutes")];
//! let net = Network::new(clocks, anchors, constraints).unwrap();
//! let check = net.check();
//! assert!(check.consistent);
//! let s = net.sample(1).unwrap();
//! assert!(s.time("vincent").unwrap() < s.time("hood").unwrap());
//! ```
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use honest_core::{ClockId, Provenance, Refusal, Verdict, Window};

/// The prime bases used for sampling, cycled: the first free offset uses
/// 2, the next 3, ..., then anchors in id order continue the cycle.
pub const PRIMES: [u64; 20] = [
    2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71,
];

const INF: i64 = i64::MAX / 4;

/// Why a set of declarations was refused.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ClockError {
    /// A window is a point or inverted.
    NotAWindow(String),
    /// An id, a source or a reference is empty.
    Missing(String),
    /// An anchor or a clock appears twice.
    Duplicate(String),
    /// A constraint or an anchor names something not declared.
    Unknown(String),
    /// `max_gap < min_gap`, or an offset range with `hi < lo`.
    BadRange(String),
    /// The declarations contradict each other for every offset.
    Inconsistent,
    /// Samples are numbered from 1.
    SampleIndex,
    /// A value leaves the safe integer range (`|x| < 2^60`).
    Range,
}

impl core::fmt::Display for ClockError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotAWindow(id) => write!(f, "anchor {id} is a point, not a window"),
            Self::Missing(what) => write!(f, "{what} is missing"),
            Self::Duplicate(id) => write!(f, "{id} appears twice"),
            Self::Unknown(id) => write!(f, "{id} is not declared"),
            Self::BadRange(id) => write!(f, "{id} has its upper bound below its lower bound"),
            Self::Inconsistent => f.write_str("the declarations contradict each other"),
            Self::SampleIndex => f.write_str("samples are numbered from 1"),
            Self::Range => f.write_str("a value leaves the safe integer range"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for ClockError {}

const LIMIT: i64 = 1 << 60;

fn safe(x: i64) -> Result<i64, ClockError> {
    if x.abs() < LIMIT {
        Ok(x)
    } else {
        Err(ClockError::Range)
    }
}

/// A clock and the range its offset to world time is known to lie in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClockSpec {
    /// The clock.
    pub id: ClockId,
    /// Least possible offset.
    pub offset_lo: i64,
    /// Greatest possible offset.
    pub offset_hi: i64,
}

impl ClockSpec {
    /// The reference clock: world time is its time (offset `[0, 0]`).
    pub const fn reference(id: ClockId) -> Self {
        Self {
            id,
            offset_lo: 0,
            offset_hi: 0,
        }
    }

    /// A clock whose offset lies in `[lo, hi]`.
    pub fn new(id: ClockId, lo: i64, hi: i64) -> Result<Self, ClockError> {
        if hi < lo {
            return Err(ClockError::BadRange(alloc::format!("clock {}", id.0)));
        }
        Ok(Self {
            id,
            offset_lo: safe(lo)?,
            offset_hi: safe(hi)?,
        })
    }

    /// Whether the offset is free to vary (sampled).
    pub const fn is_free(&self) -> bool {
        self.offset_hi > self.offset_lo
    }
}

/// A sourced window on one clock.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Anchor {
    /// Unique id; anchors are processed in id order.
    pub id: String,
    /// The window, on its own clock.
    pub window: Window,
    /// Where it comes from.
    pub source: String,
    /// What kind of source.
    pub provenance: Provenance,
}

impl Anchor {
    /// A window `[lo, hi]` on `clock`, with its source. Refuses a point.
    /// Provenance defaults to `DRAWN` (taken from a document).
    pub fn new(
        id: &str,
        clock: ClockId,
        lo: i64,
        hi: i64,
        source: &str,
    ) -> Result<Self, ClockError> {
        if id.is_empty() {
            return Err(ClockError::Missing("anchor id".into()));
        }
        if source.is_empty() {
            return Err(ClockError::Missing(alloc::format!("source of anchor {id}")));
        }
        safe(lo)?;
        safe(hi)?;
        let window = Window::new(clock, lo, hi).map_err(|_| ClockError::NotAWindow(id.into()))?;
        Ok(Self {
            id: id.into(),
            window,
            source: source.into(),
            provenance: Provenance::Drawn,
        })
    }

    /// Set the provenance label (a sensor reading is `REAL`).
    pub fn with_provenance(mut self, p: Provenance) -> Self {
        self.provenance = p;
        self
    }
}

/// A sourced ordering: `t(after) − t(before)` in world time is at least
/// `min_gap` and, if given, at most `max_gap`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Constraint {
    /// Unique id.
    pub id: String,
    /// The anchor that comes first.
    pub before: String,
    /// The anchor that comes after.
    pub after: String,
    /// Least gap.
    pub min_gap: i64,
    /// Greatest gap, if any.
    pub max_gap: Option<i64>,
    /// Where it comes from.
    pub source: String,
    /// A note kept with it (for example "about ten minutes").
    pub note: String,
}

impl Constraint {
    /// `after − before >= min_gap`, with a source.
    pub fn new(
        id: &str,
        before: &str,
        after: &str,
        min_gap: i64,
        source: &str,
    ) -> Result<Self, ClockError> {
        for (v, what) in [
            (id, "constraint id"),
            (before, "before"),
            (after, "after"),
            (source, "source"),
        ] {
            if v.is_empty() {
                return Err(ClockError::Missing(alloc::format!(
                    "{what} of constraint {id}"
                )));
            }
        }
        Ok(Self {
            id: id.into(),
            before: before.into(),
            after: after.into(),
            min_gap: safe(min_gap)?,
            max_gap: None,
            source: source.into(),
            note: String::new(),
        })
    }

    /// Add an upper bound on the gap.
    pub fn max_gap(mut self, max: i64) -> Result<Self, ClockError> {
        if max < self.min_gap {
            return Err(ClockError::BadRange(self.id.clone()));
        }
        self.max_gap = Some(safe(max)?);
        Ok(self)
    }

    /// Attach a note.
    pub fn note(mut self, note: &str) -> Self {
        self.note = note.into();
        self
    }
}

/// An offset range that stays consistent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OffsetRange {
    /// The clock.
    pub clock: ClockId,
    /// Least consistent offset.
    pub lo: i64,
    /// Greatest consistent offset.
    pub hi: i64,
    /// Whether this is the whole declared range.
    pub full: bool,
}

/// The result of [`Network::check`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Check {
    /// Whether any assignment satisfies every declaration.
    pub consistent: bool,
    /// Per clock, in declaration order: the exact range of offsets that
    /// stays consistent (empty if inconsistent).
    pub offsets: Vec<OffsetRange>,
}

impl Check {
    /// `ACCEPT` if consistent, else `REFUSE-INCONSISTENT`.
    pub fn verdict(&self) -> Verdict {
        if self.consistent {
            Verdict::Accept
        } else {
            Verdict::refuse(Refusal::Inconsistent)
        }
    }
}

/// One deterministic sample.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sample {
    /// The sample number.
    pub k: u64,
    /// Offset per clock, in declaration order.
    pub offsets: Vec<(ClockId, i64)>,
    /// World time per anchor, in id order.
    pub times: Vec<(String, i64)>,
}

impl Sample {
    /// The world time of an anchor.
    pub fn time(&self, id: &str) -> Option<i64> {
        self.times.iter().find(|(a, _)| a == id).map(|(_, t)| *t)
    }

    /// The offset of a clock.
    pub fn offset(&self, c: ClockId) -> Option<i64> {
        self.offsets.iter().find(|(x, _)| *x == c).map(|(_, o)| *o)
    }
}

/// The declarations, validated, as one simple temporal network.
///
/// Node 0 is world time zero; nodes `1..=C` are the clock offsets in
/// declaration order; the rest are anchors in id order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    clocks: Vec<ClockSpec>,
    anchors: Vec<Anchor>,
    constraints: Vec<Constraint>,
    base: Vec<i64>,
    n: usize,
}

/// `num/den` = radical inverse of `k` in `base`, exact.
pub fn radical_inverse(mut k: u64, base: u64) -> (u128, u128) {
    let (mut num, mut den) = (0u128, 1u128);
    while k > 0 {
        let digit = k % base;
        k /= base;
        num = num * base as u128 + digit as u128;
        den *= base as u128;
    }
    (num, den)
}

/// `lo + ⌊(hi − lo) · num / den⌋`: the point at the radical inverse of `k`.
pub fn pick(lo: i64, hi: i64, k: u64, base: u64) -> i64 {
    let (num, den) = radical_inverse(k, base);
    let span = (hi as i128 - lo as i128) as u128;
    lo + (span * num / den) as i64
}

impl Network {
    /// Validate and build. Refuses empty sources, points, duplicates, unknown
    /// names and inverted ranges; does **not** refuse an inconsistent set
    /// (that is what [`Network::check`] reports).
    pub fn new(
        clocks: Vec<ClockSpec>,
        mut anchors: Vec<Anchor>,
        constraints: Vec<Constraint>,
    ) -> Result<Self, ClockError> {
        for (i, c) in clocks.iter().enumerate() {
            if clocks[..i].iter().any(|d| d.id == c.id) {
                return Err(ClockError::Duplicate(alloc::format!("clock {}", c.id.0)));
            }
        }
        anchors.sort_by(|a, b| a.id.cmp(&b.id));
        for w in anchors.windows(2) {
            if w[0].id == w[1].id {
                return Err(ClockError::Duplicate(w[0].id.clone()));
            }
        }
        for a in &anchors {
            if !clocks.iter().any(|c| c.id == a.window.clock()) {
                return Err(ClockError::Unknown(alloc::format!(
                    "clock of anchor {}",
                    a.id
                )));
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for c in &constraints {
            if seen.contains(&c.id.as_str()) {
                return Err(ClockError::Duplicate(c.id.clone()));
            }
            seen.push(&c.id);
            for name in [&c.before, &c.after] {
                if anchors
                    .binary_search_by(|a| a.id.as_str().cmp(name))
                    .is_err()
                {
                    return Err(ClockError::Unknown(name.clone()));
                }
            }
        }
        let n = 1 + clocks.len() + anchors.len();
        let mut net = Self {
            clocks,
            anchors,
            constraints,
            base: Vec::new(),
            n,
        };
        net.base = net.build();
        Ok(net)
    }

    fn clock_node(&self, c: ClockId) -> usize {
        1 + self.clocks.iter().position(|x| x.id == c).unwrap_or(0)
    }

    fn anchor_node(&self, id: &str) -> Option<usize> {
        self.anchors
            .binary_search_by(|a| a.id.as_str().cmp(id))
            .ok()
            .map(|i| 1 + self.clocks.len() + i)
    }

    /// The all-pairs shortest-path matrix; `d[i·n + j]` bounds `t_j − t_i`.
    fn build(&self) -> Vec<i64> {
        let n = self.n;
        let mut d = vec![INF; n * n];
        for i in 0..n {
            d[i * n + i] = 0;
        }
        let edge = |d: &mut Vec<i64>, i: usize, j: usize, w: i64| {
            if w < d[i * n + j] {
                d[i * n + j] = w;
            }
        };
        for (ci, c) in self.clocks.iter().enumerate() {
            edge(&mut d, 0, 1 + ci, c.offset_hi);
            edge(&mut d, 1 + ci, 0, -c.offset_lo);
        }
        for (ai, a) in self.anchors.iter().enumerate() {
            let (o, t) = (
                self.clock_node(a.window.clock()),
                1 + self.clocks.len() + ai,
            );
            // lo <= t - o <= hi
            edge(&mut d, o, t, a.window.hi());
            edge(&mut d, t, o, -a.window.lo());
        }
        for c in &self.constraints {
            let b = self.anchor_node(&c.before).unwrap_or(0);
            let a = self.anchor_node(&c.after).unwrap_or(0);
            edge(&mut d, a, b, -c.min_gap);
            if let Some(m) = c.max_gap {
                edge(&mut d, b, a, m);
            }
        }
        for k in 0..n {
            for i in 0..n {
                let dik = d[i * n + k];
                if dik >= INF {
                    continue;
                }
                for j in 0..n {
                    let dkj = d[k * n + j];
                    if dkj >= INF {
                        continue;
                    }
                    let v = dik + dkj;
                    if v < d[i * n + j] {
                        d[i * n + j] = v;
                    }
                }
            }
        }
        d
    }

    fn consistent(&self, d: &[i64]) -> bool {
        (0..self.n).all(|i| d[i * self.n + i] >= 0)
    }

    /// Pin node `u` to world value `v` and re-tighten in O(n²).
    fn fix(&self, d: &mut [i64], u: usize, v: i64) {
        let n = self.n;
        for (a, b, w) in [(0usize, u, v), (u, 0usize, -v)] {
            if w >= d[a * n + b] {
                continue;
            }
            for i in 0..n {
                let dia = d[i * n + a];
                if dia >= INF {
                    continue;
                }
                for j in 0..n {
                    let dbj = d[b * n + j];
                    if dbj >= INF {
                        continue;
                    }
                    let cand = dia + w + dbj;
                    if cand < d[i * n + j] {
                        d[i * n + j] = cand;
                    }
                }
            }
        }
    }

    fn interval(&self, d: &[i64], node: usize) -> (i64, i64) {
        (-d[node * self.n], d[node])
    }

    /// Whether the set is consistent, and the exact range of each clock's
    /// offset over all consistent assignments.
    pub fn check(&self) -> Check {
        let d = &self.base;
        if !self.consistent(d) {
            return Check {
                consistent: false,
                offsets: Vec::new(),
            };
        }
        let offsets = self
            .clocks
            .iter()
            .enumerate()
            .map(|(ci, c)| {
                let (lo, hi) = self.interval(d, 1 + ci);
                OffsetRange {
                    clock: c.id,
                    lo,
                    hi,
                    full: lo == c.offset_lo && hi == c.offset_hi,
                }
            })
            .collect();
        Check {
            consistent: true,
            offsets,
        }
    }

    /// The tightened world-time interval of every anchor (id order) with the
    /// given offsets pinned, or `None` if that is inconsistent.
    pub fn bounds(&self, pinned: &[(ClockId, i64)]) -> Option<Vec<(String, i64, i64)>> {
        let mut d = self.base.clone();
        if !self.consistent(&d) {
            return None;
        }
        for &(c, v) in pinned {
            if !self.clocks.iter().any(|x| x.id == c) {
                return None;
            }
            self.fix(&mut d, self.clock_node(c), v);
            if !self.consistent(&d) {
                return None;
            }
        }
        Some(
            self.anchors
                .iter()
                .enumerate()
                .map(|(ai, a)| {
                    let (lo, hi) = self.interval(&d, 1 + self.clocks.len() + ai);
                    (a.id.clone(), lo, hi)
                })
                .collect(),
        )
    }

    /// Sample `k` (from 1). Free offsets first, in declaration order, each at
    /// the radical-inverse point of its *declared* range moved to the nearest
    /// consistent value; then anchors in id order inside their tightened
    /// intervals.
    pub fn sample(&self, k: u64) -> Result<Sample, ClockError> {
        self.sample_pinned(k, &[])
    }

    /// Like [`Network::sample`] with some offsets pinned by the caller (the
    /// toggle set by hand). A pinned clock is not sampled but keeps its prime
    /// base, so the anchors' bases do not shift.
    pub fn sample_pinned(&self, k: u64, pinned: &[(ClockId, i64)]) -> Result<Sample, ClockError> {
        if k == 0 {
            return Err(ClockError::SampleIndex);
        }
        let mut d = self.base.clone();
        if !self.consistent(&d) {
            return Err(ClockError::Inconsistent);
        }
        for &(c, v) in pinned {
            let spec = self
                .clocks
                .iter()
                .find(|x| x.id == c)
                .ok_or_else(|| ClockError::Unknown(alloc::format!("clock {}", c.0)))?;
            if v < spec.offset_lo || v > spec.offset_hi {
                return Err(ClockError::BadRange(alloc::format!(
                    "pinned offset of clock {}",
                    c.0
                )));
            }
            self.fix(&mut d, self.clock_node(c), v);
            if !self.consistent(&d) {
                return Err(ClockError::Inconsistent);
            }
        }
        let mut prime = 0usize;
        let mut offsets = Vec::with_capacity(self.clocks.len());
        for (ci, c) in self.clocks.iter().enumerate() {
            let node = 1 + ci;
            let (lo, hi) = self.interval(&d, node);
            let v = if !c.is_free() {
                lo
            } else {
                // every free clock owns its base, pinned or not, so pinning
                // one clock does not reshuffle the bases of the others
                let base = PRIMES[prime % PRIMES.len()];
                prime += 1;
                if pinned.iter().any(|p| p.0 == c.id) {
                    lo
                } else {
                    pick(c.offset_lo, c.offset_hi, k, base).clamp(lo, hi)
                }
            };
            self.fix(&mut d, node, v);
            offsets.push((c.id, v));
        }
        let mut times = Vec::with_capacity(self.anchors.len());
        for (ai, a) in self.anchors.iter().enumerate() {
            let node = 1 + self.clocks.len() + ai;
            let (lo, hi) = self.interval(&d, node);
            let v = pick(lo, hi, k, PRIMES[prime % PRIMES.len()]);
            prime += 1;
            self.fix(&mut d, node, v);
            times.push((a.id.clone(), v));
        }
        if !self.consistent(&d) {
            return Err(ClockError::Inconsistent);
        }
        Ok(Sample { k, offsets, times })
    }

    /// In samples `1..=n`, how many put `first` strictly before `second`.
    pub fn count_before(
        &self,
        first: &str,
        second: &str,
        n: u64,
        pinned: &[(ClockId, i64)],
    ) -> Result<u64, ClockError> {
        for name in [first, second] {
            if self.anchor_node(name).is_none() {
                return Err(ClockError::Unknown(name.into()));
            }
        }
        let mut hits = 0;
        for k in 1..=n {
            let s = self.sample_pinned(k, pinned)?;
            if s.time(first) < s.time(second) {
                hits += 1;
            }
        }
        Ok(hits)
    }

    /// The branch: the same declarations without one constraint.
    pub fn release(&self, constraint_id: &str) -> Result<Self, ClockError> {
        if !self.constraints.iter().any(|c| c.id == constraint_id) {
            return Err(ClockError::Unknown(constraint_id.into()));
        }
        Self::new(
            self.clocks.clone(),
            self.anchors.clone(),
            self.constraints
                .iter()
                .filter(|c| c.id != constraint_id)
                .cloned()
                .collect(),
        )
    }

    /// The least real provenance among the anchors: what any sample's times
    /// may claim to be.
    pub fn provenance(&self) -> Option<Provenance> {
        Provenance::of_inputs(self.anchors.iter().map(|a| a.provenance))
    }

    /// The anchors, in id order.
    pub fn anchors(&self) -> &[Anchor] {
        &self.anchors
    }

    /// The constraints, in declaration order.
    pub fn constraints(&self) -> &[Constraint] {
        &self.constraints
    }

    /// The clocks, in declaration order.
    pub fn clocks(&self) -> &[ClockSpec] {
        &self.clocks
    }
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
