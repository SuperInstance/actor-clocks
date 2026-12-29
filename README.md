# actor-clocks

Each actor on its own clock: two armies' watches, two sensors' counters, a
simulation and the room it models. How the clocks relate is known only
within a range; times from sources are windows, not points; what sources
pin down is often only an order.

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

## Proven against

- The Gettysburg reference (`gettys5/armyclock.py`, Stage 5 item 15): 80
  generated cases (48 consistent), every sample for `k` = 1..12, a pinned
  toggle, a 40-sample share and the 60 s-grid consistency range all match
  exactly (`tests/vectors/armyclock-ref.txt`, generator alongside).
- Properties over random networks of up to four clocks: every sample
  satisfies every window, offset range and constraint; samples repeat; each
  reported offset range is exact (its ends can be pinned, one past cannot).

## How it meshes

Clocks are `honest_core::ClockId`s and anchors are `honest_core::Window`s,
so a stamp from a `honest-silence` watch or a simulation tick clock places
directly. Each anchor carries a `Provenance` (`DRAWN` by default for
documents; mark sensor windows `REAL`), and `Network::provenance` gives the
least real label any sample may claim. Inconsistency is the shared
`REFUSE-INCONSISTENT` verdict.

## Licence

MIT.
