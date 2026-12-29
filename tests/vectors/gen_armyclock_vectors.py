"""Generate cross-check vectors for actor-clocks from the Gettysburg
reference implementation gettys5/armyclock.py (Stage 5 item 15)."""
import random, sys
sys.path.insert(0, sys.argv[1])
from gettys5 import armyclock as ac

rng = random.Random(20261229)
out = ["# actor-clocks cross-check vectors, generated from gettys5/armyclock.py (Stage 5 item 15)",
       "# by scripts/gen_armyclock_vectors.py, seed 20261229. US = reference clock, CS = offset in [-1200, 1200]."]
cases = 0
while cases < 80:
    n = rng.randint(2, 5)
    anchors = []
    for i in range(n):
        lo = 57600 + rng.randint(0, 3600)
        hi = lo + rng.randint(60, 1800)
        anchors.append({"id": f"a{i}", "army": rng.choice(["US", "CS"]), "window": [lo, hi], "source": "s"})
    cons = []
    for j in range(rng.randint(0, 3)):
        b, a = rng.sample(range(n), 2)
        mn = rng.randint(1, 900)
        mx = mn + rng.randint(0, 1200) if rng.random() < 0.4 else None
        cons.append({"id": f"c{j}", "before": f"a{b}", "after": f"a{a}", "min_gap_s": mn, "max_gap_s": mx, "source": "s"})
    chk = ac.check(anchors, cons)
    out.append(f"case {cases}")
    for a in anchors:
        out.append(f"anchor {a['id']} {a['army']} {a['window'][0]} {a['window'][1]}")
    for c in cons:
        out.append(f"constraint {c['id']} {c['before']} {c['after']} {c['min_gap_s']} {'-' if c['max_gap_s'] is None else c['max_gap_s']}")
    if chk["consistent"]:
        out.append(f"check 1 {chk['toggle_ok_s'][0]} {chk['toggle_ok_s'][1]}")
        for k in range(1, 13):
            s = ac.sample(anchors, cons, k)
            out.append(f"sample {k} {s['toggle_s']} " + " ".join(f"{aid}={t}" for aid, t in sorted(s['times'].items())))
        tog = rng.choice([-1200, -300, 0, 450, 1200])
        try:
            s = ac.sample(anchors, cons, 5, toggle_s=tog)
            out.append(f"pinned 5 {tog} " + " ".join(f"{aid}={t}" for aid, t in sorted(s['times'].items())))
        except ac.ClockError:
            out.append(f"pinned-refused 5 {tog}")
        sh = ac.share(anchors, cons, first="a0", second="a1", n=40)
        out.append(f"share a0 a1 40 {sh['first_before_second']}")
    else:
        out.append("check 0 - -")
    out.append("end")
    cases += 1
print("\n".join(out))
