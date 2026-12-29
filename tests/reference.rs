//! Cross-check against the Gettysburg reference (gettys5/armyclock.py):
//! for one free offset (the toggle, ±1200 s) every sample, pinned sample and
//! share must match exactly, and the reference's 60 s grid of consistent
//! toggles must be exactly the grid points inside our exact range.
use actor_clocks::{Anchor, ClockError, ClockSpec, Constraint, Network};
use honest_core::ClockId;

const US: ClockId = ClockId(0);
const CS: ClockId = ClockId(1);

struct Case {
    anchors: Vec<Anchor>,
    constraints: Vec<Constraint>,
    lines: Vec<Vec<String>>,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let mut cur: Option<Case> = None;
    for line in include_str!("vectors/armyclock-ref.txt").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let w: Vec<String> = line.split_whitespace().map(String::from).collect();
        match w[0].as_str() {
            "case" => {
                cur = Some(Case {
                    anchors: vec![],
                    constraints: vec![],
                    lines: vec![],
                })
            }
            "anchor" => {
                let clock = if w[2] == "US" { US } else { CS };
                cur.as_mut().unwrap().anchors.push(
                    Anchor::new(
                        &w[1],
                        clock,
                        w[3].parse().unwrap(),
                        w[4].parse().unwrap(),
                        "s",
                    )
                    .unwrap(),
                );
            }
            "constraint" => {
                let mut c =
                    Constraint::new(&w[1], &w[2], &w[3], w[4].parse().unwrap(), "s").unwrap();
                if w[5] != "-" {
                    c = c.max_gap(w[5].parse().unwrap()).unwrap();
                }
                cur.as_mut().unwrap().constraints.push(c);
            }
            "end" => out.push(cur.take().unwrap()),
            _ => cur.as_mut().unwrap().lines.push(w),
        }
    }
    out
}

fn times(w: &[String]) -> Vec<(String, i64)> {
    w.iter()
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap();
            (k.to_string(), v.parse().unwrap())
        })
        .collect()
}

#[test]
fn matches_the_gettysburg_reference() {
    let all = cases();
    assert_eq!(all.len(), 80);
    let mut samples = 0;
    for (i, c) in all.into_iter().enumerate() {
        let clocks = vec![
            ClockSpec::reference(US),
            ClockSpec::new(CS, -1200, 1200).unwrap(),
        ];
        let net = Network::new(clocks, c.anchors, c.constraints).unwrap();
        let chk = net.check();
        for w in &c.lines {
            match w[0].as_str() {
                "check" if w[1] == "1" => {
                    assert!(chk.consistent, "case {i}");
                    let r = chk.offsets[1];
                    let grid_lo = (r.lo as f64 / 60.0).ceil() as i64 * 60;
                    let grid_hi = (r.hi as f64 / 60.0).floor() as i64 * 60;
                    assert_eq!(
                        (grid_lo, grid_hi),
                        (w[2].parse().unwrap(), w[3].parse().unwrap()),
                        "case {i}"
                    );
                }
                "check" => {
                    // the reference sweeps a 60 s grid; an exact range may hold no grid point
                    if chk.consistent {
                        let r = chk.offsets[1];
                        assert!(
                            (r.lo as f64 / 60.0).ceil() > (r.hi as f64 / 60.0).floor(),
                            "case {i}"
                        );
                    }
                }
                "sample" => {
                    let k: u64 = w[1].parse().unwrap();
                    let s = net.sample(k).unwrap();
                    assert_eq!(
                        s.offset(CS),
                        Some(w[2].parse().unwrap()),
                        "case {i} k {k} toggle"
                    );
                    assert_eq!(s.times, times(&w[3..]), "case {i} k {k}");
                    samples += 1;
                }
                "pinned" => {
                    let s = net
                        .sample_pinned(5, &[(CS, w[2].parse().unwrap())])
                        .unwrap();
                    assert_eq!(s.times, times(&w[3..]), "case {i} pinned");
                }
                "pinned-refused" => {
                    assert_eq!(
                        net.sample_pinned(5, &[(CS, w[2].parse().unwrap())]),
                        Err(ClockError::Inconsistent)
                    );
                }
                "share" => {
                    let n: u64 = w[3].parse().unwrap();
                    assert_eq!(
                        net.count_before(&w[1], &w[2], n, &[]).unwrap(),
                        w[4].parse::<u64>().unwrap(),
                        "case {i}"
                    );
                }
                other => panic!("unknown line {other}"),
            }
        }
    }
    assert!(samples > 400);
}
