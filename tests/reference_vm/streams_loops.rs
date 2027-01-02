//! Testing VM: stream queries and `JumpLoop` (VM-1 plan package P4).
//!
//! Evidence used for the expected behaviour:
//! - Official Engine Specs contracts recorded in
//!   maintainer research record (not published): `StreamHas`,
//!   `StreamGetValue`, `StreamGetPreviousKey`, `StreamGetNextKey` take an id and a
//!   key. `StreamHas` returns 1 if the key exists and 0 otherwise. `StreamGetValue`
//!   returns the first value before the first key, the last value after the last
//!   key, the interpolated value between two keys, or 0 otherwise. The previous and
//!   next key queries return the neighbouring stored key if one exists, and the
//!   query key otherwise.
//! - Compatibility research on Sonolus 1.1.4 (`StreamGetValue`) for the empty-stream return
//!   of 0 and the endpoint behaviour (recorded in the same artifact; not a live
//!   differential).
//! - `JumpLoop` contract from `artifacts/conformance/watch-jump-loop.json`: execute
//!   branch 0, use each result to select the next branch, stop after the last
//!   branch and return its result, and return 0 when no branch is found.
//!
//! Sonolus 1.1.5 (compatibility research) settles the rest: NaN queries, duplicate keys
//! and binary32 interpolation.
//!
//! Stream tables are host-provided data. `StreamSet` is a no-op in 1.1.5 (see
//! `docs/VM_CONFORMANCE_AUDIT.md` section 8), so the test harness injects tables
//! through `RefVm::host_streams`. Linear interpolation between keys is the
//! standard reading of "interpolated"; the pinned pages do not give a formula.
//!
//! Checked on 1.1.5: ids match by exact Single value
//! (fractions included), and keys are searched as given, sorted or not. Production comparisons in
//! this file are consistency checks only; WatchVm output is never the expected value.

use super::*;

/// The table key of a stream id: its exact Single value, with -0 equal to 0.
fn stream_id(id: f64) -> u32 {
    let id = id as f32;
    if id == 0.0 {
        0
    } else {
        id.to_bits()
    }
}

impl RefVm<'_> {
    /// Adds a host stream table. A later table with the same id replaces the earlier one.
    pub(crate) fn add_stream(&mut self, id: f64, entries: Vec<(f64, f64)>) {
        self.host_streams.insert(stream_id(id), entries);
    }
}

/// The halving search every query uses: the first position where `below` stops holding.
/// The probe order matters, because a host may give keys that are not sorted.
fn search(entries: &[(f64, f64)], below: impl Fn(f64) -> bool) -> usize {
    let (mut low, mut high) = (0, entries.len());
    while low < high {
        let middle = (low + high) / 2;
        if below(entries[middle].0) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// Index of the last key at or before `key`; none for a NaN query.
fn last_at_or_before(entries: &[(f64, f64)], key: f64) -> Option<usize> {
    search(entries, |k| k <= key).checked_sub(1)
}

fn stream_has(entries: &[(f64, f64)], key: f64) -> bool {
    last_at_or_before(entries, key).is_some_and(|i| entries[i].0 == key)
}

/// Linear interpolation in binary32; before the first key (or NaN) the first value.
fn stream_get_value(entries: &[(f64, f64)], key: f64) -> f64 {
    let Some(&(_, first)) = entries.first() else {
        return 0.0;
    };
    let Some(i) = last_at_or_before(entries, key) else {
        return first;
    };
    let (k0, v0) = entries[i];
    let Some(&(k1, v1)) = entries.get(i + 1) else {
        return v0;
    };
    if k0 == key {
        return v0;
    }
    let t = f32_boundary(f32_boundary(key - k0) / f32_boundary(k1 - k0));
    f32_boundary(v0 + f32_boundary(t * f32_boundary(v1 - v0)))
}

fn stream_previous_key(entries: &[(f64, f64)], key: f64) -> f64 {
    search(entries, |k| k < key)
        .checked_sub(1)
        .map_or(key, |i| entries[i].0)
}

/// The key after the last one at or before `key`, so a NaN query gives the first key.
fn stream_next_key(entries: &[(f64, f64)], key: f64) -> f64 {
    let next = search(entries, |k| k <= key);
    entries.get(next).map_or(key, |&(k, _)| k)
}

/// Dispatch for the four stream queries (two operands, evaluated left to right).
pub(super) fn eval_stream(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    require_arity(func, count, 2)?;
    let args = vm.eval_all_args(index)?;
    // 1.1.5 looks the id up by exact Single value; an id with no table is not an error.
    let key = args[1];
    let entries = vm
        .host_streams
        .get(&stream_id(args[0]))
        .cloned()
        .unwrap_or_default();
    match func {
        "StreamHas" => Ok(if stream_has(&entries, key) { 1.0 } else { 0.0 }),
        "StreamGetValue" => Ok(stream_get_value(&entries, key)),
        "StreamGetPreviousKey" => Ok(stream_previous_key(&entries, key)),
        "StreamGetNextKey" => Ok(stream_next_key(&entries, key)),
        other => Err(format!("stream dispatch received {other}")),
    }
}

/// `JumpLoop(branch0, branch1, ...)`: branch selection as documented.
pub(super) fn eval_jump_loop(vm: &mut RefVm<'_>, index: usize) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    if count == 0 {
        return Ok(0.0);
    }
    let mut branch = 0usize;
    loop {
        let result = vm.eval_arg(index, branch)?;
        if vm.break_signal.is_some() {
            return Ok(result);
        }
        if branch == count - 1 {
            return Ok(result);
        }
        // Only an integral selector with a matching branch continues. Fractional,
        // negative, non-finite and out-of-range results return 0 (documented).
        let in_range = result.is_finite()
            && result.fract() == 0.0
            && result >= 0.0
            && (result as usize) < count;
        if !in_range {
            return Ok(0.0);
        }
        branch = result as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [(f64, f64); 4] = [(1.0, 10.0), (2.0, 20.0), (4.0, 0.0), (8.0, -8.0)];

    fn with_stream(vm: &mut RefVm<'_>) {
        vm.add_stream(7.0, KEYS.to_vec());
    }

    #[test]
    fn ref_stream_searches_unsorted_keys_and_takes_any_single_id() {
        let run = |func: &str, id: f64, key: f64| {
            let mut g = Graph::new();
            let args = [g.val(id), g.val(key)];
            let entry = g.call(func, &args);
            let mut vm = RefVm::new(&g.nodes);
            vm.add_stream(2.5, vec![(5.0, 1.0), (2.0, 2.0), (3.0, 3.0), (-7.0, 4.0)]);
            vm.execute(entry)
        };
        assert_eq!(run("StreamGetNextKey", 2.5, -7.0), Ok(5.0));
        assert_eq!(run("StreamGetValue", 2.5, -7.0), Ok(1.0));
        assert_eq!(run("StreamHas", 2.5, -7.0), Ok(0.0));
        assert_eq!(run("StreamGetPreviousKey", 2.5, 2.0), Ok(2.0));
        assert_eq!(run("StreamHas", 2.0, 5.0), Ok(0.0));
    }

    /// RefVm result for `func(7, key)` with the fixture stream.
    fn ref_stream(func: &str, key: f64) -> Result<f64, String> {
        let mut g = Graph::new();
        let id = g.val(7.0);
        let k = g.val(key);
        let entry = g.call(func, &[id, k]);
        let nodes = g.nodes;
        let mut vm = RefVm::new(&nodes);
        with_stream(&mut vm);
        vm.execute(entry)
    }

    /// Production consistency value (not an expected value) for `func(7, key)`.
    fn prod_stream(func: &str, key: f64) -> Result<f64, String> {
        let mut g = Graph::new();
        let id = g.val(7.0);
        let k = g.val(key);
        let entry = g.call(func, &[id, k]);
        let nodes = g.nodes;
        let mut vm = WatchVm::new(&nodes);
        vm.context
            .streams
            .write()
            .unwrap()
            .insert((7, 0), KEYS.to_vec());
        vm.execute(entry).map_err(|e| e.to_string())
    }

    #[test]
    fn ref_stream_has_exact_key_membership() {
        assert_eq!(ref_stream("StreamHas", 2.0).unwrap(), 1.0);
        assert_eq!(ref_stream("StreamHas", 3.0).unwrap(), 0.0);
        assert_eq!(ref_stream("StreamHas", 0.0).unwrap(), 0.0);
    }

    #[test]
    fn ref_stream_get_value_endpoints_interpolation_and_empty() {
        // Before the first key and after the last key: endpoint values.
        assert_eq!(ref_stream("StreamGetValue", -5.0).unwrap(), 10.0);
        assert_eq!(ref_stream("StreamGetValue", 9.0).unwrap(), -8.0);
        // Exact key: stored value.
        assert_eq!(ref_stream("StreamGetValue", 4.0).unwrap(), 0.0);
        // Interpolation between 2 (20) and 4 (0): at 3 -> 10.
        assert_eq!(ref_stream("StreamGetValue", 3.0).unwrap(), 10.0);
        // Interpolation between 4 (0) and 8 (-8): at 5 -> -2.
        assert!((ref_stream("StreamGetValue", 5.0).unwrap() + 2.0).abs() < 1e-12);
        // Missing stream id yields an empty stream and therefore 0.
        let mut g = Graph::new();
        let id = g.val(99.0);
        let k = g.val(1.0);
        let entry = g.call("StreamGetValue", &[id, k]);
        let nodes = g.nodes;
        assert_eq!(RefVm::new(&nodes).execute(entry).unwrap(), 0.0);
    }

    #[test]
    fn ref_stream_neighbour_keys_return_query_when_absent() {
        assert_eq!(ref_stream("StreamGetPreviousKey", 4.0).unwrap(), 2.0);
        assert_eq!(ref_stream("StreamGetNextKey", 4.0).unwrap(), 8.0);
        assert_eq!(ref_stream("StreamGetPreviousKey", 1.5).unwrap(), 1.0);
        assert_eq!(ref_stream("StreamGetNextKey", 1.5).unwrap(), 2.0);
        // No previous key before the first key, and no next key after the last.
        assert_eq!(ref_stream("StreamGetPreviousKey", 0.5).unwrap(), 0.5);
        assert_eq!(ref_stream("StreamGetNextKey", 9.0).unwrap(), 9.0);
    }

    #[test]
    fn ref_stream_queries_reject_wrong_arity() {
        let mut g = Graph::new();
        let id = g.val(7.0);
        let entry = g.call("StreamHas", &[id]);
        let nodes = g.nodes;
        assert!(RefVm::new(&nodes).execute(entry).is_err());
    }

    #[test]
    fn differential_stream_queries_match_watchvm() {
        for key in [-1.0, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 8.0, 9.0] {
            for func in [
                "StreamHas",
                "StreamGetValue",
                "StreamGetPreviousKey",
                "StreamGetNextKey",
            ] {
                let r = ref_stream(func, key).unwrap();
                let p = prod_stream(func, key).unwrap();
                assert_f64_same_value(p, r, &format!("{func}(7, {key})"));
            }
        }
    }

    fn jump_graph(branches: &[(f64, bool)]) -> (Vec<EngineNode>, usize) {
        // Each branch is (result value, whether it logs a side effect).
        let mut g = Graph::new();
        let ids: Vec<usize> = branches
            .iter()
            .map(|&(v, logs)| {
                if logs {
                    let inner = g.val(v);
                    let log = g.call("DebugLog", &[inner]);
                    g.call("Execute", &[log, inner])
                } else {
                    g.val(v)
                }
            })
            .collect();
        let entry = g.call("JumpLoop", &ids);
        (g.nodes, entry)
    }

    #[test]
    fn ref_jump_loop_follows_selected_branches_to_last() {
        // Branch 0 yields 2, which selects the last branch; its result (42) is returned.
        let (nodes, entry) = jump_graph(&[(2.0, false), (2.0, false), (42.0, false)]);
        assert_eq!(RefVm::new(&nodes).execute(entry).unwrap(), 42.0);
    }

    #[test]
    fn ref_jump_loop_unmatched_integer_selector_returns_zero_without_running_next_branch() {
        // Official contract: "return 0 if no branch is found". Only integer selectors with no
        // branch are asserted here. Fractional, NaN and infinite selectors are not asserted:
        // the official page is silent on them, and their 0 is a convention shared with
        // production (VM-REF-01; matrix row JumpLoop, partly-assumed).
        for bad in ["-1", "5"] {
            let mut g = Graph::new();
            let sel = g.val(bad.parse::<f64>().unwrap());
            let logged = g.val(9.0);
            let log = g.call("DebugLog", &[logged]);
            let last = g.val(3.0);
            let entry = g.call("JumpLoop", &[sel, log, last]);
            let nodes = g.nodes;
            let mut vm = RefVm::new(&nodes);
            assert_eq!(vm.execute(entry).unwrap(), 0.0, "selector {bad}");
            assert!(vm.effects.is_empty(), "selector {bad} ran branch 1");
        }
    }

    #[test]
    fn differential_jump_loop_matches_watchvm() {
        let (nodes, entry) = jump_graph(&[(2.0, true), (0.0, true), (7.5, false)]);
        let r = RefVm::new(&nodes).execute(entry).unwrap();
        let p = WatchVm::new(&nodes).execute(entry).unwrap();
        assert_f64_same_value(p, r, "JumpLoop nested branches");

        // Consistency only (no expected value): a fractional selector's result is not asserted.
        let (nodes, entry) = jump_graph(&[(1.5, false), (0.0, false)]);
        let r = RefVm::new(&nodes).execute(entry).unwrap();
        let p = WatchVm::new(&nodes).execute(entry).unwrap();
        assert_f64_same_value(p, r, "JumpLoop fractional selector");
    }
}
