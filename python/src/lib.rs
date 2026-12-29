//! Python bindings for actor-clocks. Declarations are plain dicts.
use ::actor_clocks as ac;
use honest_core::{ClockId, Provenance};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::collections::BTreeMap;

mod wire;

fn err(e: ac::ClockError) -> PyErr {
    PyValueError::new_err(e.to_string())
}

fn req<'py>(d: &Bound<'py, PyDict>, k: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(k)?
        .ok_or_else(|| PyValueError::new_err(format!("missing {k:?}")))
}

fn opt<'py>(d: &Bound<'py, PyDict>, k: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    Ok(d.get_item(k)?.filter(|v| !v.is_none()))
}

fn pair(v: Bound<'_, PyAny>, what: &str) -> PyResult<(i64, i64)> {
    let x: Vec<i64> = v.extract()?;
    match x.as_slice() {
        [a, b] => Ok((*a, *b)),
        _ => Err(PyValueError::new_err(format!("{what} must be [lo, hi]"))),
    }
}

fn pins(p: Option<BTreeMap<u32, i64>>) -> Vec<(ClockId, i64)> {
    p.unwrap_or_default()
        .into_iter()
        .map(|(c, v)| (ClockId(c), v))
        .collect()
}

/// Clocks with bounded offsets, sourced windows and orderings, as one exact
/// integer temporal network.
///
/// clocks: [{"id": int, "offset": [lo, hi]}]  ([0, 0] for the reference clock)
/// anchors: [{"id": str, "clock": int, "window": [lo, hi], "source": str, "provenance"?: str}]
/// constraints: [{"id", "before", "after", "min_gap", "max_gap"?, "source", "note"?}]
#[pyclass(module = "actor_clocks")]
struct Network(ac::Network);

#[pymethods]
impl Network {
    #[new]
    #[pyo3(signature = (clocks, anchors, constraints=None))]
    fn new(
        clocks: Vec<Bound<'_, PyDict>>,
        anchors: Vec<Bound<'_, PyDict>>,
        constraints: Option<Vec<Bound<'_, PyDict>>>,
    ) -> PyResult<Self> {
        let mut cs = Vec::new();
        for c in &clocks {
            let (lo, hi) = pair(req(c, "offset")?, "offset")?;
            cs.push(ac::ClockSpec::new(ClockId(req(c, "id")?.extract()?), lo, hi).map_err(err)?);
        }
        let mut an = Vec::new();
        for a in &anchors {
            let (lo, hi) = pair(req(a, "window")?, "window")?;
            let id: String = req(a, "id")?.extract()?;
            let src: String = req(a, "source")?.extract()?;
            let mut x = ac::Anchor::new(&id, ClockId(req(a, "clock")?.extract()?), lo, hi, &src)
                .map_err(err)?;
            if let Some(p) = opt(a, "provenance")? {
                let p: String = p.extract()?;
                x =
                    x.with_provenance(Provenance::from_code(&p).ok_or_else(|| {
                        PyValueError::new_err(format!("unknown provenance {p:?}"))
                    })?);
            }
            an.push(x);
        }
        let mut co = Vec::new();
        for c in constraints.unwrap_or_default() {
            let id: String = req(&c, "id")?.extract()?;
            let b: String = req(&c, "before")?.extract()?;
            let a: String = req(&c, "after")?.extract()?;
            let src: String = req(&c, "source")?.extract()?;
            let mut x = ac::Constraint::new(&id, &b, &a, req(&c, "min_gap")?.extract()?, &src)
                .map_err(err)?;
            if let Some(m) = opt(&c, "max_gap")? {
                x = x.max_gap(m.extract()?).map_err(err)?;
            }
            if let Some(n) = opt(&c, "note")? {
                x = x.note(&n.extract::<String>()?);
            }
            co.push(x);
        }
        ac::Network::new(cs, an, co).map(Self).map_err(err)
    }

    /// {"consistent": bool, "offsets": [{"clock", "lo", "hi", "full"}], "verdict": {...}}
    fn check<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let c = self.0.check();
        let d = PyDict::new(py);
        d.set_item("consistent", c.consistent)?;
        let mut offs = Vec::new();
        for o in &c.offsets {
            let x = PyDict::new(py);
            x.set_item("clock", o.clock.0)?;
            x.set_item("lo", o.lo)?;
            x.set_item("hi", o.hi)?;
            x.set_item("full", o.full)?;
            offs.push(x);
        }
        d.set_item("offsets", offs)?;
        d.set_item("verdict", wire::verdict(py, &c.verdict())?)?;
        Ok(d)
    }

    /// Sample k (from 1): {"k", "offsets": {clock: offset}, "times": {anchor: world time}}.
    /// `pinned` fixes some offsets by hand: {clock: offset}.
    #[pyo3(signature = (k, pinned=None))]
    fn sample<'py>(
        &self,
        py: Python<'py>,
        k: u64,
        pinned: Option<BTreeMap<u32, i64>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let s = self.0.sample_pinned(k, &pins(pinned)).map_err(err)?;
        let d = PyDict::new(py);
        d.set_item("k", s.k)?;
        let offs: BTreeMap<u32, i64> = s.offsets.iter().map(|(c, v)| (c.0, *v)).collect();
        let times: BTreeMap<String, i64> = s.times.into_iter().collect();
        d.set_item("offsets", offs)?;
        d.set_item("times", times)?;
        Ok(d)
    }

    /// Tightened world-time interval of each anchor with offsets pinned, or None.
    #[pyo3(signature = (pinned=None))]
    fn bounds(&self, pinned: Option<BTreeMap<u32, i64>>) -> Option<BTreeMap<String, (i64, i64)>> {
        self.0
            .bounds(&pins(pinned))
            .map(|v| v.into_iter().map(|(id, lo, hi)| (id, (lo, hi))).collect())
    }

    /// In samples 1..=n, how many put `first` strictly before `second`.
    #[pyo3(signature = (first, second, n=200, pinned=None))]
    fn count_before(
        &self,
        first: &str,
        second: &str,
        n: u64,
        pinned: Option<BTreeMap<u32, i64>>,
    ) -> PyResult<u64> {
        self.0
            .count_before(first, second, n, &pins(pinned))
            .map_err(err)
    }

    /// The same declarations without one constraint.
    fn release(&self, constraint_id: &str) -> PyResult<Self> {
        self.0.release(constraint_id).map(Self).map_err(err)
    }

    /// The least real provenance among the anchors.
    fn provenance(&self) -> Option<&'static str> {
        self.0.provenance().map(|p| p.code())
    }
}

/// (num, den) of the base-b radical inverse of k, exact.
#[pyfunction]
fn radical_inverse(k: u64, base: u64) -> (u128, u128) {
    ac::radical_inverse(k, base)
}

#[pymodule]
fn actor_clocks(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Network>()?;
    m.add_function(wrap_pyfunction!(radical_inverse, m)?)?;
    m.add("PRIMES", ac::PRIMES.to_vec())?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
