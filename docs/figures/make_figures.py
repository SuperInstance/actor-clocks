"""Rebuild every README figure from the crate's own output.

    python3 docs/figures/make_figures.py

Runs `cargo run --release --example proving_ground -- json` and draws the SVGs
next to this file. Standard library only; svgkit.py is the drawing helper.
"""

import json
import math
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from svgkit import (AXIS, CRITICAL, GOOD, GRID, INK, INK2, PANEL, SERIES, Svg, seq)  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
out = subprocess.run(
    ["cargo", "run", "--quiet", "--release", "--example", "proving_ground", "--", "json"],
    cwd=ROOT, check=True, capture_output=True, text=True).stdout
D = json.loads(out)


def save(svg, name):
    svg.save(os.path.join(HERE, name))
    print("wrote", name)


# ------------------------------------------------ 1. the STN and its matrix
names = D["names"]
M = D["matrix"]
A = {a["id"]: a for a in D["anchors"]}
s = Svg(930, 400, "The quick-start network as a simple temporal network",
        "Left: five nodes (world zero z, two clock offsets, two anchor times) with each "
        "declaration drawn as a directed edge x to y of weight w, meaning y minus x is at most w. "
        "Right: the all-pairs shortest-path matrix Floyd-Warshall computes; row z and column z "
        "give each node's exact interval.")
s.text(24, 28, "Every declaration is an edge; shortest paths give the exact intervals", size=14, weight=600)
s.text(24, 48, "edge x → y with weight w means  y − x ≤ w", size=12, fill=INK2, mono=True)
pos = {"z": (200, 120), "o_US": (80, 230), "o_CS": (320, 230), "t_vincent": (80, 345), "t_hood": (320, 345)}
lab = {"z": "z  (world 0)", "o_US": "o_US", "o_CS": "o_CS", "t_vincent": "t_vincent", "t_hood": "t_hood"}
for k, (x, y) in pos.items():
    acc = SERIES[0] if k.startswith("o_") else (SERIES[1] if k.startswith("t_") else INK2)
    s.rect(x - 52, y - 16, 104, 32, fill=PANEL, stroke=acc, sw=1.5)
    s.text(x, y + 5, lab[k] if k != "z" else "z", size=13, anchor="middle", weight=600, mono=True)


def edge(a, b, w, curve, lx, ly, anchor="middle"):
    (x1, y1), (x2, y2) = pos[a], pos[b]
    dx, dy = x2 - x1, y2 - y1
    L = math.hypot(dx, dy)
    ux, uy = dx / L, dy / L
    # start and end on the box edges (approximate by 20 px vertical / 54 px horizontal)
    t1 = min(54 / abs(ux) if ux else 1e9, 18 / abs(uy) if uy else 1e9)
    s.arrow(x1 + ux * t1, y1 + uy * t1, x2 - ux * t1, y2 - uy * t1, curve=curve)
    s.text(lx, ly, str(w), size=11, fill=INK, mono=True, anchor=anchor)


v, h = A["vincent"], A["hood"]
edge("z", "o_US", 0, 10, 126, 168, "end")
edge("o_US", "z", 0, 10, 150, 192, "start")
edge("z", "o_CS", 1200, -10, 276, 166, "start")
edge("o_CS", "z", 1200, -10, 246, 194, "end")
edge("o_US", "t_vincent", v["hi"], -12, 40, 290, "end")
edge("t_vincent", "o_US", -v["lo"], -12, 120, 290, "start")
edge("o_CS", "t_hood", h["hi"], -12, 280, 290, "end")
edge("t_hood", "o_CS", -h["lo"], -12, 360, 290, "start")
edge("t_hood", "t_vincent", -1, 0, 200, 338)
s.text(200, 384, "vincent-first: t_vincent − t_hood ≤ −1", size=11, fill=INK2, anchor="middle")
# matrix
x0, y0, cw, ch = 440, 110, 76, 34
s.text(x0, 82, "d[i][j] after Floyd–Warshall (bound on x_j − x_i, seconds)", size=12, fill=INK2)
order = names
for j, nm in enumerate(order):
    s.text(x0 + 90 + j * cw + cw / 2, y0 - 8, nm, size=11, fill=INK2, anchor="middle", mono=True)
for i, ni in enumerate(order):
    s.text(x0 + 84, y0 + i * ch + 22, ni, size=11, fill=INK2, anchor="end", mono=True)
    for j in range(len(order)):
        val = M[i][j]
        hl = (i == 0 or j == 0) and i != j
        s.rect(x0 + 90 + j * cw + 1, y0 + i * ch + 1, cw - 2, ch - 2,
               fill="#e8f1fc" if hl else PANEL, stroke="none", rx=4)
        s.text(x0 + 90 + j * cw + cw / 2, y0 + i * ch + 22, val, size=12, anchor="middle", mono=True)
yb = y0 + 5 * ch + 26
s.text(x0, yb, "Interval of node x = [ −d[x][z], d[z][x] ]  (shaded row and column):", size=12, fill=INK)
iv = [(nm, -M[i][0], M[0][i]) for i, nm in enumerate(order) if i > 0]
for k, (nm, lo, hi) in enumerate(iv):
    s.text(x0 + (k % 2) * 210, yb + 22 + (k // 2) * 18, f"{nm} in [{lo}, {hi}]", size=12, fill=INK2)
save(s, "stn.svg")

# --------------------------------------- 2. consistent offsets as the gap grows
G = D["gaps"]
s = Svg(760, 330, "Exact consistent offset range as one ordering tightens",
        "For each minimum gap between Vincent and Hood, the grey bar is the declared range of the "
        "Confederate watch offset and the blue bar the exact range that keeps every declaration "
        "consistent. A gap of 2701 s is refused as inconsistent.")
s.text(24, 28, "Which watch offsets stay consistent? Exact, not a grid sweep", size=14, weight=600)
s.text(24, 48, "declared o_CS in [−1200, 1200] s;  constraint  t_hood − t_vincent ≥ gap", size=12, fill=INK2)
X0, X1 = 190, 520


def px(o):
    return X0 + (o + 1200) / 2400 * (X1 - X0)


for t in (-1200, -600, 0, 600, 1200):
    s.line(px(t), 66, px(t), 286, stroke=GRID)
    s.text(px(t), 304, f"{t:+d}" if t else "0", size=11, fill=INK2, anchor="middle")
s.text((X0 + X1) / 2, 322, "Confederate watch offset o_CS (s)", size=12, fill=INK2, anchor="middle")
for r, g in enumerate(G):
    y = 80 + r * 36
    label = "no constraint" if g["gap"] is None else f"gap ≥ {g['gap']} s"
    s.text(X0 - 14, y + 13, label, size=12, anchor="end")
    s.rect(px(-1200), y + 2, px(1200) - px(-1200), 16, fill="#eef0f3", rx=4)
    if g["verdict"] == "ACCEPT":
        lo, hi = g["lo"], g["hi"]
        w = max(px(hi) - px(lo), 6)
        s.rect(px(lo) - (3 if hi == lo else 0), y + 2, w, 16, fill=SERIES[0], rx=4)
        txt = f"[{lo}, {hi}]"
        s.text(X1 + 14, y + 14, "ACCEPT", size=11, weight=600, fill=INK)
        s.circle(X1 + 8, y + 10, r=3, fill=GOOD, stroke="none")
        s.text(X1 + 76, y + 14, txt, size=11, fill=INK2, mono=True)
    else:
        s.rect(px(-1200), y + 2, px(1200) - px(-1200), 16, fill="none", stroke=CRITICAL, rx=4,
               extra='stroke-dasharray="4 3"')
        s.circle(X1 + 8, y + 10, r=3, fill=CRITICAL, stroke="none")
        s.text(X1 + 14, y + 14, "REFUSE-INCONSISTENT", size=11, weight=600, fill=INK)
save(s, "windows.svg")

# ---------------------------------------- 3. three measures, as scatter plots
SC = D["scatter"]
EX = D["exact"]
RUN = D["running"]
panels = [("a_first", "earlier anchor picked first", "ids a, b"),
          ("b_first", "later anchor picked first", "ids z, b"),
          ("uniform", "uniform on feasible schedules", "sorted Halton pair")]
P, pad = 210, 34
s = Svg(3 * (P + pad) + pad + 6, P + 150, "Same constraints, three sampling measures",
        "600 samples each of two times a (before) and b (after) in [0, 1000] with a no later than b. "
        "Left: the crate with the earlier anchor's id sorting first. Middle: with the later anchor's id "
        "sorting first. Right: the uniform measure on the feasible triangle. The shaded strip is a < 300.")
s.text(24, 28, "Proposition 10: the order of picks sets the measure", size=14, weight=600)
s.text(24, 48, "a, b in [0, 1000], a ≤ b; 600 samples each; shaded strip: a < 300", size=12, fill=INK2)
for k, (key, head, sub) in enumerate(panels):
    ox, oy = pad + k * (P + pad), 66
    s.rect(ox, oy, P, P, fill="#fbfcfd", stroke=GRID, rx=4)
    # feasible triangle a <= b: points (a, b) with x = a, y = b (up)
    tri = [(ox, oy + P), (ox, oy), (ox + P, oy)]
    s.poly(tri, stroke=AXIS, sw=1, fill="#f2f4f7", closed=True)
    s.rect(ox, oy, P * 0.3, P, fill=SERIES[0], rx=0, extra='fill-opacity="0.08"')
    col = SERIES[0] if key != "uniform" else INK2
    for a, b in SC[key]:
        s.add(f'<circle cx="{ox + a / 1000 * P:.1f}" cy="{oy + (1 - b / 1000) * P:.1f}" r="1.6" fill="{col}"/>')
    s.text(ox + P / 2, oy + P + 18, "a (before) →", size=11, fill=INK2, anchor="middle")
    s.text(ox - 8, oy + P / 2, "b ↑", size=11, fill=INK2, anchor="end")
    s.text(ox, oy + P + 42, head, size=12, weight=600)
    s.text(ox, oy + P + 60, sub, size=11, fill=INK2)
    s.text(ox, oy + P + 78, f"P(a < 300) = {EX[key]:.2f}", size=12, fill=INK, mono=True)
save(s, "measure.svg")

# ---------------------------------------- 4. running share converges, but where?
s = Svg(760, 384, "The Halton frequency converges to the measure of the pick order",
        "Share of samples 1..n with a < 300, for n from 10 to 10,000 on a log axis, under the "
        "two declaration orders and the uniform measure. Dashed lines are the exact values "
        "0.30, 0.66 and 0.51.")
s.text(24, 28, "count_before converges fast, to the pick order's answer", size=14, weight=600)
s.text(24, 48, "share of samples 1..n with a < 300", size=12, fill=INK2)
lx = lambda n: math.log10(n)  # noqa: E731
m = s.frame(70, 66, 560, 300, (1, 4), (0.2, 0.9), [1, 2, 3, 4], [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9],
            xlabel="samples n (log scale)", xfmt=lambda t: f"{10 ** t:,.0f}", yfmt=lambda v: f"{v:.1f}")
labels = []
for key, col, name in (("a_first", SERIES[0], "earlier picked first"), ("b_first", SERIES[1], "later picked first"),
                       ("uniform", SERIES[2], "uniform")):
    e = EX[key]
    _, ye = m(1, e)
    s.line(70, ye, 560, ye, stroke=INK2, dash="3 4")
    pts = [m(lx(n), v) for n, v in RUN[key]]
    s.poly(pts, stroke=col, sw=2)
    s.circle(*pts[-1], r=4, fill=col)
    labels.append((ye, col, f"{name}  →  {e:.4f}"))
for ye, col, t in labels:
    s.rect(574, ye - 9, 10, 10, fill=col, rx=2)
    s.text(590, ye, t, size=11, fill=INK)
s.text(70, 370, "Dashed: exact values 0.3, 0.3·(1 + ln(10/3)) and 1 − 0.7². More samples never move a line to another.",
       size=11, fill=INK2)
save(s, "convergence.svg")
