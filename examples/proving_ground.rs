//! Prints every number in the README, from the crate's public API.
//!
//!     cargo run --release --example proving_ground          # tables
//!     cargo run --release --example proving_ground -- json  # data for docs/figures
//!
//! Sections: the quick-start network and its first samples; the simple
//! temporal network rebuilt by hand from SPEC §2 and checked against
//! `Network::check` and `Network::bounds`; exact consistent offset ranges as
//! one constraint tightens; Proposition 10 (the sampler's measure depends on
//! which anchor id sorts first) against the uniform measure; and three
//! properties of the sampler that follow from SPEC §4.
use actor_clocks::{pick, radical_inverse, Anchor, ClockSpec, Constraint, Network, PRIMES};
use honest_core::ClockId;

const US: ClockId = ClockId(0);
const CS: ClockId = ClockId(1);

/// The README's quick-start network: Vincent on the Union watch, Hood on the
/// Confederate watch, the watches within ±20 minutes, Vincent first.
fn quick_start(gap: Option<i64>) -> Network {
    let clocks = vec![
        ClockSpec::reference(US),
        ClockSpec::new(CS, -1200, 1200).unwrap(),
    ];
    let anchors = vec![
        Anchor::new("vincent", US, 58_800, 60_000, "dossier: Vincent's brigade").unwrap(),
        Anchor::new("hood", CS, 58_500, 60_300, "dossier: Hood's assault").unwrap(),
    ];
    let constraints = match gap {
        Some(g) => vec![
            Constraint::new("vincent-first", "vincent", "hood", g, "Stage 1 C10")
                .unwrap()
                .note("about 10 minutes"),
        ],
        None => vec![],
    };
    Network::new(clocks, anchors, constraints).unwrap()
}

/// SPEC §2 by hand: nodes z, o_US, o_CS, t_hood, t_vincent (anchors in id
/// order); entry [i][j] bounds x_j − x_i. Floyd–Warshall in i64.
const INF: i64 = i64::MAX / 4;
fn stn_by_hand(gap: i64) -> Vec<Vec<i64>> {
    let n = 5;
    let mut d = vec![vec![INF; n]; n];
    for (i, row) in d.iter_mut().enumerate() {
        row[i] = 0;
    }
    let mut e = |i: usize, j: usize, w: i64| d[i][j] = d[i][j].min(w);
    // clocks: o − z ≤ hi, z − o ≤ −lo
    e(0, 1, 0);
    e(1, 0, 0);
    e(0, 2, 1200);
    e(2, 0, 1200);
    // anchors: t − o ≤ hi, o − t ≤ −lo
    e(2, 3, 60_300); // hood on CS
    e(3, 2, -58_500);
    e(1, 4, 60_000); // vincent on US
    e(4, 1, -58_800);
    // constraint vincent → hood: t_vincent − t_hood ≤ −gap
    e(3, 4, -gap);
    for k in 0..n {
        for i in 0..n {
            for j in 0..n {
                if d[i][k] < INF && d[k][j] < INF && d[i][k] + d[k][j] < d[i][j] {
                    d[i][j] = d[i][k] + d[k][j];
                }
            }
        }
    }
    d
}

/// Two anchors on the reference clock, both in [0, 1000], `before` no later
/// than `after` (Proposition 10 of "The mathematics under the fleet").
fn two_anchor_net(before: &str, after: &str) -> Network {
    let c0 = ClockId(0);
    Network::new(
        vec![ClockSpec::reference(c0)],
        vec![
            Anchor::new(before, c0, 0, 1000, "test").unwrap(),
            Anchor::new(after, c0, 0, 1000, "test").unwrap(),
        ],
        vec![Constraint::new("order", before, after, 0, "test").unwrap()],
    )
    .unwrap()
}

/// The k-th point of the uniform measure on {0 ≤ a ≤ b ≤ 1000}: a 2-D Halton
/// point (bases 2, 3) in the square, folded onto the triangle by sorting.
fn uniform_pair(k: u64) -> (f64, f64) {
    let u = |b| {
        let (n, d) = radical_inverse(k, b);
        1000.0 * n as f64 / d as f64
    };
    let (x, y) = (u(2), u(3));
    (x.min(y), x.max(y))
}

/// SPEC §2's last line: pin node `u` to `v` and re-tighten in O(n²).
fn pin(d: &mut [Vec<i64>], u: usize, v: i64) {
    let n = d.len();
    for (a, b, w) in [(0usize, u, v), (u, 0usize, -v)] {
        if w >= d[a][b] {
            continue;
        }
        for i in 0..n {
            for j in 0..n {
                if d[i][a] < INF && d[b][j] < INF && d[i][a] + w + d[b][j] < d[i][j] {
                    d[i][j] = d[i][a] + w + d[b][j];
                }
            }
        }
    }
}

fn fr(k: u64, b: u64) -> String {
    let (n, d) = radical_inverse(k, b);
    let g = gcd(n, d);
    format!("{}/{}", n / g, d / g)
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn main() {
    let json = std::env::args().any(|a| a == "json");

    // ---------------------------------------------------------- quick start
    let net = quick_start(Some(1));
    let chk = net.check();
    let r = chk.offsets[1];
    let kept = net.count_before("vincent", "hood", 200, &[]).unwrap();
    let branch = net.release("vincent-first").unwrap();
    let hood_first = branch.count_before("hood", "vincent", 200, &[]).unwrap();

    // ------------------------------------------------------- the STN by hand
    let d = stn_by_hand(1);
    let names = ["z", "o_US", "o_CS", "t_hood", "t_vincent"];
    let crate_bounds = net.bounds(&[]).unwrap();

    // ------------------------------------------ consistent offsets by gap
    let gaps: [Option<i64>; 6] = [None, Some(1), Some(600), Some(1200), Some(2700), Some(2701)];

    // ----------------------------------------------------- Proposition 10
    let share = |net: &Network, before: &str, n: u64| {
        (1..=n)
            .filter(|&k| net.sample(k).unwrap().time(before).unwrap() < 300)
            .count() as f64
            / n as f64
    };
    let a_first = two_anchor_net("a", "b");
    let b_first = two_anchor_net("z", "b");
    let uni = |n: u64| (1..=n).filter(|&k| uniform_pair(k).0 < 300.0).count() as f64 / n as f64;
    let exact_a = 0.3;
    let exact_b = 0.3 * (1.0 + (10.0f64 / 3.0).ln());
    let exact_u = 1.0 - 0.7 * 0.7;

    if json {
        print_json(&net, &d, &names, &gaps, &a_first, &b_first);
        return;
    }

    println!("## Quick start (README example)\n");
    println!("| Question | Answer |");
    println!("|---|---|");
    println!("| consistent | {} |", chk.consistent);
    println!("| verdict | {} |", chk.verdict().code());
    println!(
        "| Confederate offset range that stays consistent | [{}, {}] s, full declared range: {} |",
        r.lo, r.hi, r.full
    );
    println!("| samples 1..200 with Vincent before Hood, constraint kept | {kept} of 200 |");
    println!(
        "| samples 1..200 with Hood before Vincent, constraint released | {hood_first} of 200 |"
    );
    println!(
        "| least real provenance any sample may claim | {} |",
        net.provenance().unwrap().code()
    );

    println!("\n## The first samples of the quick-start network\n");
    println!("| k | u for o_CS (base 2) | o_CS | u for hood (base 3) | t_hood | u for vincent (base 5) | t_vincent |");
    println!("|---|---|---|---|---|---|---|");
    for k in 1..=6 {
        let s = net.sample(k).unwrap();
        println!(
            "| {k} | {} | {} | {} | {} | {} | {} |",
            fr(k, 2),
            s.offset(CS).unwrap(),
            fr(k, 3),
            s.time("hood").unwrap(),
            fr(k, 5),
            s.time("vincent").unwrap()
        );
    }

    println!("\n## The distance matrix, by hand from SPEC §2 (gap 1 s)\n");
    println!("| d[i][j] bounds x_j − x_i | {} |", names.join(" | "));
    println!("|---|---|---|---|---|---|");
    for (i, row) in d.iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|v| v.to_string()).collect();
        println!("| {} | {} |", names[i], cells.join(" | "));
    }
    println!("\n| Node | interval [−d[x][z], d[z][x]] by hand | interval from the crate |");
    println!("|---|---|---|");
    for (i, name) in names.iter().enumerate().skip(1) {
        let mine = (-d[i][0], d[0][i]);
        let theirs = match i {
            1 => (chk.offsets[0].lo, chk.offsets[0].hi),
            2 => (chk.offsets[1].lo, chk.offsets[1].hi),
            _ => {
                let (_, lo, hi) = &crate_bounds[i - 3];
                (*lo, *hi)
            }
        };
        assert_eq!(mine, theirs, "{name}");
        println!(
            "| {name} | [{}, {}] | [{}, {}] |",
            mine.0, mine.1, theirs.0, theirs.1
        );
    }

    println!("\n## Sample k = 1, step by step on the matrix above\n");
    println!("| Step | Node | Interval before the pick | u | pick = lo + ⌊(hi − lo)·u⌋ |");
    println!("|---|---|---|---|---|");
    let mut m = d.clone();
    let s1 = net.sample(1).unwrap();
    // a free clock picks over its declared range, then clamps (SPEC §4.1)
    let (lo, hi) = (-m[2][0], m[0][2]);
    let o = pick(-1200, 1200, 1, 2).clamp(lo, hi);
    println!("| 1 | o_CS | [{lo}, {hi}] | {} | {o} |", fr(1, 2));
    pin(&mut m, 2, o);
    let (lo, hi) = (-m[3][0], m[0][3]);
    let th = pick(lo, hi, 1, 3);
    println!("| 2 | t_hood | [{lo}, {hi}] | {} | {th} |", fr(1, 3));
    pin(&mut m, 3, th);
    let (lo, hi) = (-m[4][0], m[0][4]);
    let tv = pick(lo, hi, 1, 5);
    println!("| 3 | t_vincent | [{lo}, {hi}] | {} | {tv} |", fr(1, 5));
    assert_eq!(
        (o, th, tv),
        (
            s1.offset(CS).unwrap(),
            s1.time("hood").unwrap(),
            s1.time("vincent").unwrap()
        )
    );

    println!("\n## Exact consistent offset range as the ordering tightens\n");
    println!("| Constraint on t_hood − t_vincent | Verdict | Consistent o_CS range (s) | Full declared range |");
    println!("|---|---|---|---|");
    for g in gaps {
        let n = quick_start(g);
        let c = n.check();
        let label = match g {
            None => "none (released)".to_string(),
            Some(g) => format!("≥ {g}"),
        };
        if c.consistent {
            let o = c.offsets[1];
            println!(
                "| {label} | {} | [{}, {}] | {} |",
                c.verdict().code(),
                o.lo,
                o.hi,
                o.full
            );
        } else {
            println!("| {label} | {} | empty | false |", c.verdict().code());
        }
    }

    println!("\n## Proposition 10: the measure depends on which anchor id sorts first\n");
    println!("Two anchors on one clock, both in [0, 1000], `before` no later than `after`.");
    println!("Share of samples with t(before) < 300.\n");
    println!("| Sampler | n = 100 | n = 1000 | n = 4000 | exact (continuous) |");
    println!("|---|---|---|---|---|");
    println!(
        "| ids a, b: the earlier anchor is picked first | {:.3} | {:.3} | {:.3} | {:.4} |",
        share(&a_first, "a", 100),
        share(&a_first, "a", 1000),
        share(&a_first, "a", 4000),
        exact_a
    );
    println!(
        "| ids z, b: the later anchor is picked first | {:.3} | {:.3} | {:.3} | {:.4} |",
        share(&b_first, "z", 100),
        share(&b_first, "z", 1000),
        share(&b_first, "z", 4000),
        exact_b
    );
    println!(
        "| uniform on feasible schedules (sorted Halton pair) | {:.3} | {:.3} | {:.3} | {:.4} |",
        uni(100),
        uni(1000),
        uni(4000),
        exact_u
    );

    println!("\n## Three more properties of the sampler (SPEC §4)\n");
    // (1) clamping puts an atom at the end of a narrowed offset range
    let n1200 = quick_start(Some(1200));
    let lo = n1200.check().offsets[1].lo;
    let at_lo = (1..=2400)
        .filter(|&k| n1200.sample(k).unwrap().offset(CS).unwrap() == lo)
        .count();
    // (2) the top of a window is never drawn: u = radical inverse < 1
    let c0 = ClockId(0);
    let one = Network::new(
        vec![ClockSpec::reference(c0)],
        vec![Anchor::new("x", c0, 0, 10, "test").unwrap()],
        vec![],
    )
    .unwrap();
    let xs: Vec<i64> = (1..=10_000)
        .map(|k| one.sample(k).unwrap().time("x").unwrap())
        .collect();
    // (3) bases repeat after 20 sampled nodes
    let many = Network::new(
        vec![ClockSpec::reference(c0)],
        (0..21)
            .map(|i| Anchor::new(&format!("a{i:02}"), c0, 0, 1000, "test").unwrap())
            .collect(),
        vec![],
    )
    .unwrap();
    let eq = |i: &str, j: &str| {
        (1..=1000)
            .filter(|&k| {
                let s = many.sample(k).unwrap();
                s.time(i) == s.time(j)
            })
            .count()
    };
    println!("| Property | Measured |");
    println!("|---|---|");
    println!(
        "| gap ≥ 1200: samples 1..2400 whose o_CS sits on the clamped end {lo} | {at_lo} of 2400 |"
    );
    println!(
        "| one anchor [0, 10], samples 1..10000: least and greatest time drawn | {} and {} |",
        xs.iter().min().unwrap(),
        xs.iter().max().unwrap()
    );
    println!(
        "| 21 anchors [0, 1000], samples 1..1000: 1st and 21st anchor equal | {} of 1000 |",
        eq("a00", "a20")
    );
    println!(
        "| 21 anchors [0, 1000], samples 1..1000: 1st and 2nd anchor equal | {} of 1000 |",
        eq("a00", "a01")
    );
    println!(
        "| bases used by the 1st and 21st sampled node | {} and {} |",
        PRIMES[0],
        PRIMES[20 % PRIMES.len()]
    );
}

fn print_json(
    net: &Network,
    d: &[Vec<i64>],
    names: &[&str],
    gaps: &[Option<i64>],
    a_first: &Network,
    b_first: &Network,
) {
    let mut o = String::from("{");
    // matrix
    o += "\"names\":[";
    o += &names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(",");
    o += "],\"matrix\":[";
    o += &d
        .iter()
        .map(|r| {
            format!(
                "[{}]",
                r.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    o += "],";
    // windows and the gap scenarios
    o += "\"anchors\":[";
    o += &net
        .anchors()
        .iter()
        .map(|a| {
            format!(
                "{{\"id\":\"{}\",\"clock\":{},\"lo\":{},\"hi\":{}}}",
                a.id,
                a.window.clock().0,
                a.window.lo(),
                a.window.hi()
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    o += "],\"gaps\":[";
    o += &gaps
        .iter()
        .map(|g| {
            let n = quick_start(*g);
            let c = n.check();
            let gs = g.map_or("null".to_string(), |v| v.to_string());
            if c.consistent {
                let b = n.bounds(&[]).unwrap();
                format!(
                    "{{\"gap\":{gs},\"verdict\":\"{}\",\"lo\":{},\"hi\":{},\"hood\":[{},{}],\"vincent\":[{},{}]}}",
                    c.verdict().code(),
                    c.offsets[1].lo,
                    c.offsets[1].hi,
                    b[0].1,
                    b[0].2,
                    b[1].1,
                    b[1].2
                )
            } else {
                format!("{{\"gap\":{gs},\"verdict\":\"{}\"}}", c.verdict().code())
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    // scatter points for the three measures
    let pts = |f: &dyn Fn(u64) -> (f64, f64)| {
        (1..=600)
            .map(|k| {
                let (a, b) = f(k);
                format!("[{a:.0},{b:.0}]")
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let af = |k: u64| {
        let s = a_first.sample(k).unwrap();
        (s.time("a").unwrap() as f64, s.time("b").unwrap() as f64)
    };
    let bf = |k: u64| {
        let s = b_first.sample(k).unwrap();
        (s.time("z").unwrap() as f64, s.time("b").unwrap() as f64)
    };
    o += "],\"scatter\":{\"a_first\":[";
    o += &pts(&af);
    o += "],\"b_first\":[";
    o += &pts(&bf);
    o += "],\"uniform\":[";
    o += &pts(&uniform_pair);
    o += "]},";
    // running share for the convergence chart
    let ns: Vec<u64> = (0..=40)
        .map(|i| (10f64 * 1000f64.powf(i as f64 / 40.0)).round() as u64)
        .collect();
    let run = |f: &dyn Fn(u64) -> f64| {
        let mut hits = 0u64;
        let mut out = Vec::new();
        let mut j = 0;
        for k in 1..=*ns.last().unwrap() {
            if f(k) < 300.0 {
                hits += 1;
            }
            if k == ns[j] {
                out.push(format!("[{k},{:.4}]", hits as f64 / k as f64));
                j += 1;
            }
        }
        out.join(",")
    };
    o += "\"running\":{\"a_first\":[";
    o += &run(&|k| af(k).0);
    o += "],\"b_first\":[";
    o += &run(&|k| bf(k).0);
    o += "],\"uniform\":[";
    o += &run(&|k| uniform_pair(k).0);
    o += &format!(
        "]}},\"exact\":{{\"a_first\":0.3,\"b_first\":{:.6},\"uniform\":0.51}}}}",
        0.3 * (1.0 + (10.0f64 / 3.0).ln())
    );
    println!("{o}");
}
