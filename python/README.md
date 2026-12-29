# actor-clocks (Python)

Python wheel of the Rust crate [`actor-clocks`](https://crates.io/crates/actor-clocks):
each actor (an army, a sensor, a simulation) keeps its own clock, known
relative to world time only within a range. Sourced times are windows,
sourced orderings are constraints, and the whole set is solved exactly as
one integer temporal network. Sampling uses no dice: sample `k` is the same
on every machine.

```python
import actor_clocks as ac

net = ac.Network(
    clocks=[{"id": 0, "offset": [0, 0]}, {"id": 1, "offset": [-1200, 1200]}],
    anchors=[
        {"id": "vincent", "clock": 0, "window": [58_800, 60_000], "source": "dossier"},
        {"id": "hood", "clock": 1, "window": [58_500, 60_300], "source": "dossier"},
    ],
    constraints=[{"id": "vincent-first", "before": "vincent", "after": "hood",
                  "min_gap": 1, "source": "Stage 1 C10", "note": "about 10 minutes"}],
)
assert net.check()["consistent"]
assert net.count_before("vincent", "hood", 200) == 200          # survives every sample
branch = net.release("vincent-first")
assert 0 < branch.count_before("hood", "vincent", 200) < 200     # released: the order splits
assert net.sample(7) == net.sample(7)                             # no dice
```

Verdicts and provenance labels use the `honest-core` shapes.

MIT licence.
