# actor-clocks 0.1 specification

Source: Gettysburg Stage 5 item 15 ("the two army clocks"), generalised from
two clocks and a ±20 min toggle to any number of clocks with declared
offset ranges.

## 1. Declarations

- `ClockSpec { id, offset_lo ≤ offset_hi }`; `reference(id)` is `[0, 0]`.
  A clock is *free* if `offset_lo < offset_hi`.
- `Anchor { id (non-empty), window (lo < hi, on a declared clock), source
  (non-empty), provenance (default DRAWN) }`.
- `Constraint { id, before, after, min_gap, max_gap ≥ min_gap (optional),
  source (non-empty), note }`; `before`/`after` name declared anchors.
- All values `|x| < 2^60`. Duplicate clock, anchor or constraint ids are
  refused.

## 2. The network

Nodes: `z` (world time 0), one per clock offset `o_c`, one per anchor
world time `t_a`. Edges (each `x_j − x_i ≤ w`):

- `o_c − z ≤ offset_hi`, `z − o_c ≤ −offset_lo`;
- for anchor `a` on clock `c`: `t_a − o_c ≤ hi`, `o_c − t_a ≤ −lo`;
- for a constraint: `t_before − t_after ≤ −min_gap` and, if given,
  `t_after − t_before ≤ max_gap`.

All-pairs shortest paths (Floyd–Warshall, `i64`); consistent iff no
negative diagonal. The interval of node `x` is `[−d[x][z], d[z][x]]`.
Pinning `x = v` adds `x − z ≤ v`, `z − x ≤ −v` and re-tightens in `O(n²)`.

## 3. Check

`check()` → `{consistent, offsets}`; each offset range is the node's
interval in the full network, which is the exact set of offsets that extend
to a consistent assignment (an STN's feasible set is convex).
`verdict()` is ACCEPT or REFUSE-INCONSISTENT.

## 4. Sampling

`radical_inverse(k, b) = num/den` exactly; `pick(lo, hi, k, b) = lo +
⌊(hi − lo)·num/den⌋`. Bases cycle through the first 20 primes. For sample
`k ≥ 1`:

1. clocks in declaration order: a free clock takes the next base; if pinned
   by the caller its value is the pin, else `pick(offset_lo, offset_hi, k,
   base)` clamped to its current interval (the nearest consistent value); a
   non-free clock takes its single value and no base;
2. anchors in id order: each takes the next base and `pick(lo, hi, k,
   base)` inside its current interval;
3. each choice is pinned before the next.

`count_before(a, b, n, pins)` counts samples `1..=n` with `t_a < t_b`.
`release(id)` is the network without one constraint.

## 5. Compatibility

With clocks `[reference US, CS ∈ [−1200, 1200]]` this reproduces the
reference `armyclock.py` exactly: `sample`, `sample(toggle_s=…)`, `share`,
and `check`'s 60 s grid (our exact range restricted to multiples of 60).
