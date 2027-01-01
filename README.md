# actor-clocks

Each actor on its own clock: two armies' watches, two sensors' counters, a
simulation and the room it models. How the clocks relate is known only
within a range; times from sources are windows, not points; what sources
pin down is often only an order.

![The quick-start network as a simple temporal network: every declaration is an edge, and shortest paths give each node's exact interval](docs/figures/stn.svg)

`actor-clocks` keeps all three as stated and solves them together, exactly,
in integers:

- **Clocks**: each has an unknown offset in a declared range
  (world = local + offset); the reference clock's range is `[0, 0]`.
- **Anchors**: sourced windows `[lo, hi]` on one clock (a point is refused).
- **Constraints**: sourced orderings in world time, `after − before ≥ min`
  and optionally `≤ max`. "About ten minutes" stays a note.

Offsets are nodes of one simple temporal network, so `check` returns the
**exact** offset ranges that keep everything consistent (not a grid sweep),
or `REFUSE-INCONSISTENT`. Sampling has no dice: sample `k` places each free
offset and then each anchor at the radical inverse of `k` in a fixed prime
base, inside its interval as tightened so far. Same `k`, same sample, any
machine.

`no_std` + `alloc`, MSRV 1.70, depends only on `honest-core`.

**What it is for.** You have events reported by sources that each read their
own clock: a brigade's report on the Union watch, an assault timed on the
Confederate watch, a sensor whose counter was never synchronised. You know
each time only as a window, you know the clocks agree only to within some
minutes, and you know a few orderings ("Vincent was in position before Hood
attacked"). You want to know whether all of that can be true at once, which
clock offsets it still allows, and, for a question like "who came first?",
a reproducible set of schedules to count over.

**What it is not.** It is not a clock-synchronisation protocol (it never
estimates an offset from messages), not a scheduler for controllable events
(no STNU controllability), and its samples are **not** drawn uniformly from
the feasible schedules: they follow the measure set by the order in which
nodes are picked, which depends on the anchors' ids. `count_before` is a
frequency under that measure, by design, as in the Gettysburg reference.
Read [Proposition 10](#proposition-10-the-sampler-follows-the-declaration-order-measure)
and [What this version does and does not do](#what-this-version-does-and-does-not-do)
before reading a `count_before` as a probability.

## Example

```rust
use actor_clocks::{Anchor, ClockSpec, Constraint, Network};
use honest_core::ClockId;

let (union, confed) = (ClockId(0), ClockId(1));
let clocks = vec![
    ClockSpec::reference(union),
    ClockSpec::new(confed, -1200, 1200).unwrap(), // ±20 min between the armies' watches
];
let anchors = vec![
    Anchor::new("vincent", union, 58_800, 60_000, "dossier: Vincent's brigade").unwrap(),
    Anchor::new("hood", confed, 58_500, 60_300, "dossier: Hood's assault").unwrap(),
];
let order = Constraint::new("vincent-first", "vincent", "hood", 1, "Stage 1 C10")
    .unwrap()
    .note("about 10 minutes");
let net = Network::new(clocks, anchors, vec![order]).unwrap();

let check = net.check();
assert!(check.consistent && check.offsets[1].full);
// the ordering survives every sample...
assert_eq!(net.count_before("vincent", "hood", 200, &[]).unwrap(), 200);
// ...and released, the branch reports how often Hood comes first
let branch = net.release("vincent-first").unwrap();
let hood_first = branch.count_before("hood", "vincent", 200, &[]).unwrap();
assert!(0 < hood_first && hood_first < 200);
```

This block runs as a doctest. `cargo run --release --example proving_ground`
builds the same network and prints:

| Question | Answer |
|---|---|
| consistent | true |
| verdict | ACCEPT |
| Confederate offset range that stays consistent | [-1200, 1200] s, full declared range: true |
| samples 1..200 with Vincent before Hood, constraint kept | 200 of 200 |
| samples 1..200 with Hood before Vincent, constraint released | 101 of 200 |
| least real provenance any sample may claim | DRAWN |

Times are seconds on each clock (58 800 s is 16:20 on the Union watch).

## The idea, from intuition to equations

### The intuition

Two officers write down when things happened, each by their own watch. Neither
watch is wrong in any way you can fix: you only know they agreed to within
twenty minutes. Every report is a window ("between 16:20 and 16:40"), and some
reports say only *which came first*. Each statement is a bound on a
difference of two unknowns: "Hood's local time plus the Confederate offset,
minus Vincent's time, is at least one second". A set of such bounds is
consistent exactly when no chain of them adds up to a contradiction, the way
a set of "A is at most 5 km from B" statements is consistent only if no
round trip claims to be shorter than zero. Shortest paths find those chains.

### Definitions

- **Clock** `c` with an unknown **offset** `o_c` in `[offset_lo, offset_hi]`
  (seconds, or any integer unit): world time = local time + `o_c`. The
  reference clock has `[0, 0]`. A clock is *free* if its range has more than
  one value.
- **Anchor** `a`: a window `[lo, hi]`, `lo < hi`, on one clock, with a source
  and a provenance label (`DRAWN` by default). Its world time `t_a` satisfies
  `lo ≤ t_a − o_c ≤ hi`.
- **Constraint**: `min_gap ≤ t_after − t_before` and, if given, `≤ max_gap`.
- **The network** (SPEC §2): nodes `z` (world time 0), one per offset, one per
  anchor in id order; each bound `x_j − x_i ≤ w` is an edge `i → j` of weight
  `w`. This is a **simple temporal network** (Dechter, Meiri and Pearl 1991).
- **Distance matrix** `d`: all-pairs shortest paths by Floyd–Warshall in
  `i64`. `d[i][j]` is the tightest bound on `x_j − x_i` the declarations imply.
- **Radical inverse** `φ_b(k)`: write `k` in base `b` and mirror its digits
  about the point, so `φ_2(1, 2, 3, 4, …) = 1/2, 1/4, 3/4, 1/8, …`. Using the
  `i`-th prime for the `i`-th coordinate gives the **Halton sequence**, a
  low-discrepancy sequence in the unit cube. `pick(lo, hi, k, b) = lo + ⌊(hi −
  lo)·φ_b(k)⌋`, computed exactly as a fraction.

### The precise statements

**Proposition A (consistency).** The declarations are consistent (some
offsets and anchor times satisfy all of them) if and only if the network has
no negative cycle, that is, every diagonal entry `d[i][i]` is `≥ 0`.
*Status: proven* (Dechter, Meiri and Pearl 1991, cited from memory; it is
the classic negative-cycle criterion for systems of difference constraints). `check` reports
`REFUSE-INCONSISTENT` otherwise.

**Proposition B (exact ranges).** If the network is consistent, the set of
values a node `x` takes over all consistent assignments is exactly the
integer interval `[−d[x][z], d[z][x]]`, and *any* value in it extends to a
full consistent assignment. So `check().offsets` is the exact set of clock
offsets that keep everything consistent, not an approximation and not a grid.
*Status: proven* (the STN is decomposable after all-pairs shortest paths, same
reference; integrality holds because all weights are integers). *Tested:*
600 random networks with up to four clocks (`tests/properties.rs`): each
reported range's ends can be pinned and sampled, one past either end cannot;
and against the Gettysburg reference's 60 s grid (80 generated cases).

The matrix in the figure at the top is the quick-start network. The proving
ground rebuilds it by hand from SPEC §2 and checks every interval against the
crate:

| d[i][j] bounds x_j − x_i | z | o_US | o_CS | t_hood | t_vincent |
|---|---|---|---|---|---|
| z | 0 | 0 | 1200 | 61500 | 60000 |
| o_US | 0 | 0 | 1200 | 61500 | 60000 |
| o_CS | 1200 | 1200 | 0 | 60300 | 60299 |
| t_hood | -58801 | -58801 | -58500 | 0 | -1 |
| t_vincent | -58800 | -58800 | -57600 | 2700 | 0 |

| Node | interval [−d[x][z], d[z][x]] by hand | interval from the crate |
|---|---|---|
| o_US | [0, 0] | [0, 0] |
| o_CS | [-1200, 1200] | [-1200, 1200] |
| t_hood | [58801, 61500] | [58801, 61500] |
| t_vincent | [58800, 60000] | [58800, 60000] |

**Proposition C (pinning).** Pinning one node to a value `v` inside its
interval adds the two edges `x − z ≤ v` and `z − x ≤ −v`; re-tightening the
matrix through those two edges alone (`O(n²)`) gives the shortest paths of the
pinned network, and it stays consistent. *Status: proven* (a new shortest path
uses each new edge at most once; standard incremental all-pairs shortest
paths), and it is what makes sequential sampling never fail: every pick lies
in an interval that Proposition B says extends.

**The sampler (SPEC §4).** Sample `k` visits the free clocks in declaration
order, then the anchors in **id order**. Node number `i` (counting from 0)
takes base `PRIMES[i mod 20]`. A free clock takes `pick` over its *declared*
range, clamped into its current interval; an anchor takes `pick` over its
current interval. Each value is pinned before the next node is visited.

### Proposition 10: the sampler follows the declaration-order measure

This is Proposition 10 of "The mathematics under the fleet", stated here with
the crate's own numbers.

Take two anchors `a` (before) and `b` (after) on one clock, both in
`[0, 1000]`, with `a ≤ b`. Ask how often `a < 300`.

- If `a`'s id sorts first, `a` is picked from `[0, 1000]`, then `b` from
  `[a, 1000]`. In the limit `a` is uniform, so **P(a < 300) = 0.30**.
- If `b`'s id sorts first, `b` is picked from `[0, 1000]`, then `a` from
  `[0, b]`, so P(a < 300) = ∫ min(1, 300/b) db / 1000 = 0.3·(1 + ln(10/3))
  ≈ **0.66**.
- Under the **uniform** measure on the feasible triangle `0 ≤ a ≤ b ≤ 1000`,
  P(a ≥ 300) = 0.7² (the area of the smaller triangle), so **P(a < 300) =
  0.51**.

*Status:* the three values are **proven** for the continuous limit (above).
That the crate's frequencies converge to the first two is a proof sketch: the
Halton points are equidistributed in the unit square, the sample is a fixed
map of the Halton point, and the preimage of `{a < 300}` is a region with a
null boundary, so its frequency tends to its area; flooring to integers moves
it by `O(1/1000)`. *Tested:* the proving ground prints

| Sampler | n = 100 | n = 1000 | n = 4000 | exact (continuous) |
|---|---|---|---|---|
| ids a, b: the earlier anchor is picked first | 0.320 | 0.302 | 0.300 | 0.3000 |
| ids z, b: the later anchor is picked first | 0.680 | 0.664 | 0.663 | 0.6612 |
| uniform on feasible schedules (sorted Halton pair) | 0.530 | 0.513 | 0.510 | 0.5100 |

![Six hundred samples under each of the two pick orders and the uniform measure](docs/figures/measure.svg)

The same constraints, three different clouds. Picking the earlier anchor
first spreads it evenly and crowds the later one against the diagonal;
picking the later anchor first crowds both into the bottom-left corner. The
uniform measure (right; drawn by sorting a 2-D Halton pair, which is uniform on
the triangle) is neither. More samples do not help: the frequencies converge
quickly, each to its own order's value.

![Running share of samples with a < 300, for n from 10 to 10,000](docs/figures/convergence.svg)

**So: `count_before(a, b, n)` is a frequency under the declaration-order
measure**, the push-forward of the uniform measure on the cube through the
sequential "uniform inside what is left" map. It equals the uniform measure on
feasible schedules only when no pick narrows a later node's interval (no
constraint couples them). Rosenblatt's transformation (1952) would pick each
node from its true conditional distribution under the uniform measure (for
`a` first, a density falling linearly from 0 to 1000) and would be
order-free; picking *uniformly* inside what is left is what makes the order
matter. The Gettysburg reference `armyclock.py` samples the
same way and the crate matches it sample for sample (`tests/reference.rs`), so
this is by design. A sampler with the uniform measure would be invariant
under renaming the anchors; this one is not, and the table above is the
check. Read a `count_before` as "in this deterministic,
reproducible family of schedules", not as "the probability that".

### A worked example

Sample `k = 1` of the quick-start network, on the matrix above. The nodes in
sampling order are `o_CS` (the only free clock, base 2), then the anchors in
id order: `hood` (base 3), `vincent` (base 5).

| Step | Node | Interval before the pick | u | pick = lo + ⌊(hi − lo)·u⌋ |
|---|---|---|---|---|
| 1 | o_CS | [-1200, 1200] | 1/2 | 0 |
| 2 | t_hood | [58801, 60300] | 1/3 | 59300 |
| 3 | t_vincent | [58800, 59299] | 1/5 | 58899 |

`o_CS` is pinned to 0, so Hood's world window is its local window
`[58500, 60300]` cut by "at least one second after Vincent", whose earliest is
58800: `[58801, 60300]`. Hood lands at 59300, which caps Vincent at 59299. The
first six samples:

| k | u for o_CS (base 2) | o_CS | u for hood (base 3) | t_hood | u for vincent (base 5) | t_vincent |
|---|---|---|---|---|---|---|
| 1 | 1/2 | 0 | 1/3 | 59300 | 1/5 | 58899 |
| 2 | 1/4 | -600 | 2/3 | 59400 | 2/5 | 59039 |
| 3 | 3/4 | 600 | 1/9 | 59300 | 3/5 | 59099 |
| 4 | 1/8 | -900 | 4/9 | 59067 | 4/5 | 59012 |
| 5 | 5/8 | 300 | 7/9 | 60200 | 1/25 | 58848 |
| 6 | 3/8 | -300 | 2/9 | 59067 | 6/25 | 58863 |

### Consistent windows tighten exactly

Raise the minimum gap between Vincent and Hood, and the range of Confederate
watch offsets that keeps the story consistent shrinks from the left
(Hood's latest world time is 60 300 + o_CS, Vincent's earliest is 58 800, so
`o_CS ≥ gap − 1500`), until no offset is left:

| Constraint on t_hood − t_vincent | Verdict | Consistent o_CS range (s) | Full declared range |
|---|---|---|---|
| none (released) | ACCEPT | [-1200, 1200] | true |
| ≥ 1 | ACCEPT | [-1200, 1200] | true |
| ≥ 600 | ACCEPT | [-900, 1200] | false |
| ≥ 1200 | ACCEPT | [-300, 1200] | false |
| ≥ 2700 | ACCEPT | [1200, 1200] | false |
| ≥ 2701 | REFUSE-INCONSISTENT | empty | false |

![Declared and exactly consistent offset ranges for six gaps](docs/figures/windows.svg)

## Measured, not claimed

Besides the tables above, three properties of SPEC §4's sampler that a reader
should know before trusting a frequency:

| Property | Measured |
|---|---|
| gap ≥ 1200: samples 1..2400 whose o_CS sits on the clamped end -300 | 902 of 2400 |
| one anchor [0, 10], samples 1..10000: least and greatest time drawn | 0 and 9 |
| 21 anchors [0, 1000], samples 1..1000: 1st and 21st anchor equal | 1000 of 1000 |
| 21 anchors [0, 1000], samples 1..1000: 1st and 2nd anchor equal | 1 of 1000 |
| bases used by the 1st and 21st sampled node | 2 and 2 |

1. **Clamping puts an atom on the end of a narrowed range.** A free clock is
   picked over its *declared* range and then clamped, so with gap ≥ 1200 every
   pick in `[−1200, −300]` lands on −300: 900 of 2400 seconds of the declared
   range, 37.5%, and 902 of 2400 samples. The reference does the same (SPEC §4:
   "the nearest consistent value").
2. **The top of a window is never drawn.** `φ_b(k) < 1`, so `pick` returns
   `lo ..= hi − 1`; an anchor `[0, 10]` gives 0 to 9 over ten thousand samples.
   `check` and `bounds` still report the closed interval.
3. **Bases repeat after 20 sampled nodes.** `PRIMES` holds the first 20 primes,
   cycled, so the 21st sampled node reuses base 2 and moves in lockstep with the
   first: equal in 1000 of 1000 samples when their windows are equal, against 1
   of 1000 for two nodes with different bases.

The crate's own test suite (`cargo test`): the Gettysburg cross-check (80
cases, 48 consistent, every sample for `k = 1..12`, a pinned toggle, a 40-sample
share, the 60 s grid), 600 random networks of up to four clocks, the refusals,
and the C10 gate shape.

## When to reach for it

- **Reconciling sourced timelines**: reports on different clocks, each a
  window, plus orderings, and you need to know if they can all hold and which
  clock offsets survive.
- **Unsynchronised sensors** whose counters drift within a known bound: mark
  their windows `REAL`, and `provenance()` tells you what any derived schedule
  may claim.
- **Reproducible what-ifs**: `release` a constraint and count how the order
  splits, with the same samples on every machine and in CI.

**Look elsewhere** for uniformly distributed schedules (a hit-and-run or
other MCMC sampler over the polytope), for controllability of events you
choose under uncertain durations (STNU controllability algorithms), for estimating offsets from message exchanges (NTP, PTP, Cristian's
algorithm), or for disjunctive orderings ("A before B *or* B before A"), which
make the problem NP-hard and are not expressible here.

**Cost.** With `n = 1 + clocks + anchors` nodes: `Network::new` runs
Floyd–Warshall once, `O(n³)` time and `n²` `i64`s. Each sample clones the
matrix and re-tightens once per sampled node, `O(n²)` each, so `O(n³)` per
sample; `count_before(.., N, ..)` draws `N` samples. `no_std` with `alloc`; no
floating point anywhere. (Read from the code.)

## How it fits the fleet

Row 12 of the fleet's recurring structures, "per-actor clocks with bounded
offsets": `honest-core`'s `Stamp` refuses to compare readings on different
clocks, and this crate is where a declared skew bound between two clocks
comes from. In the fleet doc's terms, each anchor is an honest quantity whose
certified set is a window on a named clock with a reality label and a source;
`check` is the information order at work (a tighter constraint can only shrink
a consistent range, never widen it, and an inconsistent set is refused rather
than guessed around); `provenance()` is the reality order's meet (the least
real anchor bounds what any sample may claim). The never-rules it enforces:
a sourced time is a window, never a point; "about ten minutes" stays a note,
never two invented times; an inconsistent set is `REFUSE-INCONSISTENT`, the
shared verdict.

Clocks are `honest_core::ClockId`s and anchors are `honest_core::Window`s,
so a stamp from a `honest-silence` watch or a simulation tick clock places
directly. Each anchor carries a `Provenance` (`DRAWN` by default for
documents; mark sensor windows `REAL`), and `Network::provenance` gives the
least real label any sample may claim. Inconsistency is the shared
`REFUSE-INCONSISTENT` verdict. A `tick-tape` world can take an actor-clocks
sample to place each actor's events on its ticks.

## Proven against

- The Gettysburg reference (`gettys5/armyclock.py`, Stage 5 item 15): 80
  generated cases (48 consistent), every sample for `k` = 1..12, a pinned
  toggle, a 40-sample share and the 60 s-grid consistency range all match
  exactly (`tests/vectors/armyclock-ref.txt`, generator alongside).
- Properties over random networks of up to four clocks: every sample
  satisfies every window, offset range and constraint; samples repeat; each
  reported offset range is exact (its ends can be pinned, one past cannot).

## What this version does and does not do

Checked against 0.1.3 (the `main` branch on 2027-01-01) by the proving ground
and the test suite. Items 2 to 4 are what SPEC §4 specifies, not departures
from it; they are listed because a reader of a sample or a frequency should
know them.

1. **Samples are not uniform over feasible schedules.** They follow the
   declaration-order measure (Proposition 10): renaming anchors so a different
   one sorts first changes `count_before`, 0.300 against 0.663 at n = 4000 for
   the same question, where the uniform measure gives 0.51. By design: it
   matches `armyclock.py` sample for sample.
2. **A narrowed offset range gets an atom at its clamped end** (37.5% of
   samples on −300 in the table above), because offsets are picked over the
   declared range and then clamped. (The opening paragraph's "inside its
   interval as tightened so far" is exact for anchors; for offsets it means
   "picked over the declared range, then moved to the nearest consistent
   value", as SPEC §4 says.)
3. **A window's upper end is never sampled**; samples lie in `[lo, hi − 1]`,
   because SPEC §4's `pick` floors `(hi − lo)·φ_b(k)` and `φ_b(k) < 1` (the
   reported intervals are closed and exact, and an interval pinned down to one
   value still yields that value).
4. **More than 20 sampled nodes reuse prime bases** ("Bases cycle through the
   first 20 primes", SPEC §4), so node 21 moves in lockstep with node 1, node 22
   with node 2, and so on. For networks with more than 20 free clocks and
   anchors the samples are strongly correlated across those pairs.
5. **`count_before` counts strict precedence**; samples where the two times are
   equal count as "not before".
6. **Only conjunctions of difference bounds.** No disjunctions, no durations
   chosen by nature (STNU), no offset that drifts over time (each clock has one
   constant offset).

## Reproduce the numbers and figures

```text
cargo test                                        # unit, property and reference tests, README doctest
cargo run --release --example proving_ground      # every table in this README
python3 docs/figures/make_figures.py              # redraw every figure from the same run
```

The figure script needs only the Python standard library; `docs/figures/svgkit.py`
draws the SVGs.

## References

Cited from memory, not re-checked against the papers.

- R. Dechter, I. Meiri, J. Pearl. Temporal constraint networks. *Artificial Intelligence* 49, 61–95, 1991.
- R. W. Floyd. Algorithm 97: Shortest path. *Communications of the ACM* 5(6), 345, 1962.
- J. H. Halton. On the efficiency of certain quasi-random sequences of points in evaluating multi-dimensional integrals. *Numerische Mathematik* 2, 84–90, 1960.
- J. G. van der Corput. Verteilungsfunktionen. *Proc. Ned. Akad. v. Wetensch.* 38, 813–821, 1935.
- H. Niederreiter. *Random Number Generation and Quasi-Monte Carlo Methods*. SIAM, 1992 (Koksma–Hlawka; correlation of high Halton dimensions).
- M. Rosenblatt. Remarks on a multivariate transformation. *Annals of Mathematical Statistics* 23(3), 470–472, 1952 (sequential conditional maps from the unit cube).
- R. L. Smith. Efficient Monte Carlo procedures for generating points uniformly distributed over bounded regions. *Operations Research* 32(6), 1296–1308, 1984 (hit-and-run).
- "The mathematics under the fleet" (2026-12-29), structure row 12 and Proposition 10.

## Licence

MIT OR Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`).
