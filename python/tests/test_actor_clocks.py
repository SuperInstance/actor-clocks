import pathlib

import actor_clocks as ac
import pytest

VEC = pathlib.Path(__file__).resolve().parents[2] / "tests" / "vectors" / "armyclock-ref.txt"
CLOCKS = [{"id": 0, "offset": [0, 0]}, {"id": 1, "offset": [-1200, 1200]}]


def cases():
    cur = None
    for line in VEC.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        w = line.split()
        if w[0] == "case":
            cur = {"anchors": [], "constraints": [], "lines": []}
        elif w[0] == "anchor":
            cur["anchors"].append({"id": w[1], "clock": 0 if w[2] == "US" else 1,
                                   "window": [int(w[3]), int(w[4])], "source": "s"})
        elif w[0] == "constraint":
            cur["constraints"].append({"id": w[1], "before": w[2], "after": w[3], "min_gap": int(w[4]),
                                       "max_gap": None if w[5] == "-" else int(w[5]), "source": "s"})
        elif w[0] == "end":
            yield cur
        else:
            cur["lines"].append(w)


def test_matches_gettysburg_reference():
    n = 0
    for c in cases():
        net = ac.Network(CLOCKS, c["anchors"], c["constraints"])
        for w in c["lines"]:
            if w[0] == "sample":
                s = net.sample(int(w[1]))
                assert s["offsets"][1] == int(w[2])
                assert s["times"] == {kv.split("=")[0]: int(kv.split("=")[1]) for kv in w[3:]}
                n += 1
            elif w[0] == "pinned":
                s = net.sample(5, pinned={1: int(w[2])})
                assert s["times"] == {kv.split("=")[0]: int(kv.split("=")[1]) for kv in w[3:]}
            elif w[0] == "pinned-refused":
                with pytest.raises(ValueError):
                    net.sample(5, pinned={1: int(w[2])})
            elif w[0] == "share":
                assert net.count_before(w[1], w[2], int(w[3])) == int(w[4])
            elif w[0] == "check":
                assert net.check()["consistent"] or w[1] == "0"
    assert n > 400


def test_refusals_and_verdicts():
    with pytest.raises(ValueError):
        ac.Network(CLOCKS, [{"id": "a", "clock": 0, "window": [5, 5], "source": "s"}])
    with pytest.raises(ValueError):
        ac.Network(CLOCKS, [{"id": "a", "clock": 0, "window": [5, 9], "source": ""}])
    bad = ac.Network(
        CLOCKS,
        [{"id": "a", "clock": 0, "window": [0, 10], "source": "s"},
         {"id": "b", "clock": 0, "window": [0, 10], "source": "s"}],
        [{"id": "c", "before": "a", "after": "b", "min_gap": 50, "source": "s"}],
    )
    assert bad.check()["verdict"]["code"] == "REFUSE-INCONSISTENT"
    real = ac.Network(CLOCKS, [{"id": "a", "clock": 0, "window": [0, 10], "source": "s", "provenance": "REAL"},
                               {"id": "b", "clock": 1, "window": [0, 10], "source": "s"}])
    assert real.provenance() == "DRAWN"


def test_readme_example():
    text = (pathlib.Path(__file__).resolve().parents[1] / "README.md").read_text()
    exec(compile(text.split("```python")[1].split("```")[0], "README.md", "exec"), {})
