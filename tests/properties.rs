//! Properties over random networks with up to four clocks: every sample
//! satisfies every declaration; the reported offset ranges are exact; the
//! same k gives the same sample; and the C10 gate's shape (a constraint
//! survives every sample; released, the order splits).
mod common;
use actor_clocks::{Anchor, ClockError, ClockSpec, Constraint, Network};
use honest_core::{ClockId, Provenance, Verdict};

fn random_net(r: &mut common::Rng) -> Network {
    let nc = 1 + r.below(4) as u32;
    let mut clocks = vec![ClockSpec::reference(ClockId(0))];
    for c in 1..nc {
        let lo = r.range(-2000, 500);
        clocks.push(ClockSpec::new(ClockId(c), lo, lo + r.range(0, 2500)).unwrap());
    }
    let na = 2 + r.below(5) as usize;
    let anchors: Vec<Anchor> = (0..na)
        .map(|i| {
            let lo = r.range(0, 5000);
            Anchor::new(
                &format!("a{i}"),
                ClockId(r.below(nc as u64) as u32),
                lo,
                lo + r.range(1, 2000),
                "src",
            )
            .unwrap()
        })
        .collect();
    let constraints: Vec<Constraint> = (0..r.below(4))
        .map(|j| {
            let b = r.below(na as u64);
            let a = (b + 1 + r.below(na as u64 - 1)) % na as u64;
            let c = Constraint::new(
                &format!("c{j}"),
                &format!("a{b}"),
                &format!("a{a}"),
                r.range(-500, 1500),
                "src",
            )
            .unwrap();
            if r.coin() {
                let m = c.min_gap + r.range(0, 2000);
                c.max_gap(m).unwrap()
            } else {
                c
            }
        })
        .collect();
    Network::new(clocks, anchors, constraints).unwrap()
}

fn satisfies(net: &Network, s: &actor_clocks::Sample) -> bool {
    let off = |c: ClockId| s.offset(c).unwrap();
    net.clocks()
        .iter()
        .all(|c| (c.offset_lo..=c.offset_hi).contains(&off(c.id)))
        && net.anchors().iter().all(|a| {
            let local = s.time(&a.id).unwrap() - off(a.window.clock());
            a.window.lo() <= local && local <= a.window.hi()
        })
        && net.constraints().iter().all(|c| {
            let gap = s.time(&c.after).unwrap() - s.time(&c.before).unwrap();
            gap >= c.min_gap && c.max_gap.map_or(true, |m| gap <= m)
        })
}

#[test]
fn prop_samples_satisfy_everything_and_repeat() {
    let mut consistent = 0;
    common::check(51, 600, |r| {
        let net = random_net(r);
        let chk = net.check();
        if !chk.consistent {
            assert_eq!(net.sample(1), Err(ClockError::Inconsistent));
            assert_eq!(
                chk.verdict(),
                Verdict::refuse(honest_core::Refusal::Inconsistent)
            );
            return;
        }
        consistent += 1;
        for k in 1..=8 {
            let s = net.sample(k).unwrap();
            assert!(satisfies(&net, &s), "k={k}");
            assert_eq!(s, net.sample(k).unwrap(), "deterministic");
        }
        // exactness of each offset range: the ends are reachable, one past is not
        for rg in &chk.offsets {
            for (v, ok) in [
                (rg.lo, true),
                (rg.hi, true),
                (rg.lo - 1, false),
                (rg.hi + 1, false),
            ] {
                let spec = net.clocks().iter().find(|c| c.id == rg.clock).unwrap();
                if v < spec.offset_lo || v > spec.offset_hi {
                    continue;
                }
                let got = net.sample_pinned(3, &[(rg.clock, v)]);
                assert_eq!(
                    got.is_ok(),
                    ok,
                    "clock {} value {v} range {:?}",
                    rg.clock.0,
                    rg
                );
                if let Ok(s) = got {
                    assert!(satisfies(&net, &s));
                }
            }
        }
    });
    assert!(consistent > 150, "enough consistent cases ({consistent})");
}

#[test]
fn the_c10_gate_shape() {
    let (us, cs) = (ClockId(0), ClockId(1));
    let clocks = vec![
        ClockSpec::reference(us),
        ClockSpec::new(cs, -1200, 1200).unwrap(),
    ];
    let anchors = vec![
        Anchor::new("hood", cs, 58_500, 60_300, "synthetic").unwrap(),
        Anchor::new("vincent", us, 58_800, 60_000, "synthetic").unwrap(),
    ];
    let c = Constraint::new("vincent-first", "vincent", "hood", 1, "synthetic")
        .unwrap()
        .note("about 10 minutes");
    let net = Network::new(clocks, anchors, vec![c]).unwrap();
    assert!(net.check().offsets[1].full);
    assert_eq!(net.count_before("vincent", "hood", 300, &[]).unwrap(), 300);
    for tog in [-1200, 1200] {
        assert_eq!(
            net.count_before("vincent", "hood", 100, &[(cs, tog)])
                .unwrap(),
            100
        );
    }
    let released = net.release("vincent-first").unwrap();
    let hood_first = released.count_before("hood", "vincent", 300, &[]).unwrap();
    assert!(hood_first > 0 && hood_first < 300, "{hood_first}");
    assert_eq!(net.provenance(), Some(Provenance::Drawn));
}

#[test]
fn refusals() {
    let c = ClockId(0);
    assert!(matches!(
        Anchor::new("x", c, 5, 5, "s"),
        Err(ClockError::NotAWindow(_))
    ));
    assert!(matches!(
        Anchor::new("x", c, 5, 6, ""),
        Err(ClockError::Missing(_))
    ));
    assert!(matches!(
        Anchor::new("x", c, 0, 1 << 61, "s"),
        Err(ClockError::Range)
    ));
    assert!(matches!(
        Constraint::new("c", "a", "b", 5, "s").unwrap().max_gap(4),
        Err(ClockError::BadRange(_))
    ));
    assert!(matches!(
        ClockSpec::new(c, 1, 0),
        Err(ClockError::BadRange(_))
    ));
    let a = || Anchor::new("a", c, 0, 10, "s").unwrap();
    let clocks = || vec![ClockSpec::reference(c)];
    assert!(matches!(
        Network::new(clocks(), vec![a(), a()], vec![]),
        Err(ClockError::Duplicate(_))
    ));
    let k = Constraint::new("k", "a", "zz", 1, "s").unwrap();
    assert!(matches!(
        Network::new(clocks(), vec![a()], vec![k]),
        Err(ClockError::Unknown(_))
    ));
    let other = Anchor::new("b", ClockId(9), 0, 10, "s").unwrap();
    assert!(matches!(
        Network::new(clocks(), vec![other], vec![]),
        Err(ClockError::Unknown(_))
    ));
    let net = Network::new(clocks(), vec![a()], vec![]).unwrap();
    assert_eq!(net.sample(0), Err(ClockError::SampleIndex));
    assert!(matches!(net.release("nope"), Err(ClockError::Unknown(_))));
}
