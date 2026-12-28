#!/usr/bin/env python3
"""Consistency checker for docs/vm-conformance-matrix.json (VM-INV).

Stdlib only. Fails on contradictions between gap flags, executed-probe fields,
routing fields, evidence classes, aggregate counts and inventory identity. It
checks record consistency; it does not prove semantic correctness.

Usage:
  python3 scripts/check_vm_matrix.py            # check the tracked matrix
  python3 scripts/check_vm_matrix.py --self-test  # verify the checker itself
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MATRIX = ROOT / "docs" / "vm-conformance-matrix.json"
ORACLE = ROOT / "tests" / "reference_vm_oracle.rs"
REF_DIR = ROOT / "tests" / "reference_vm"

GAP_TVM = "Testing VM missing"
GAP_SONO = "sono_gcc absent"
GAP_WASM = "WASM JIT absent"
GAP_NOTEST = "no test mentions"
ROUTES_WASM = {"direct", "host-bridge", "absent"}
ROUTES_SONO = {"direct", "fallback"}
ROUTES_CG = {"direct", "generic-fallback"}
EVIDENCE = {"independent", "partly-assumed", "production-derived"}


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def literal_fn_names(root):
    names = set()
    paths = [ORACLE] + sorted(REF_DIR.glob("*.rs"))
    for path in paths:
        if path.exists():
            names.update(re.findall(r"fn (literal_\w+)\s*\(", path.read_text(encoding="utf-8")))
    return names


def literal_expectation_test(name, literal_names):
    """Return the literal expectation test that proves a row, or None.

    Only the two canonical names for the row are accepted, exactly. A prefix
    match is not accepted: a row named Set must not be satisfied by an unrelated
    literal_set_add_* test, and GreaterOr must not be satisfied by
    literal_greater_or_* when Greater has no test of its own.
    """
    stem = snake(name)
    canonical = (
        f"literal_{stem}_expectations_hold_for_reference_and_watch_vm",
        f"literal_{stem}_expectations",
    )
    found = [candidate for candidate in canonical if candidate in literal_names]
    return found[0] if found else None


def check(matrix, literal_names):
    errors = []
    official = matrix.get("official", [])
    experimental = matrix.get("experimental", [])

    # Inventory identity.
    for label, rows in (("official", official), ("experimental", experimental)):
        names = [r.get("name") for r in rows]
        dupes = sorted({n for n in names if names.count(n) > 1})
        if dupes:
            errors.append(f"{label}: duplicate names {dupes}")
        if any(not n for n in names):
            errors.append(f"{label}: row without a name")
    overlap = {r["name"] for r in official} & {r["name"] for r in experimental}
    if overlap:
        errors.append(f"official and experimental share names {sorted(overlap)}")

    counts = matrix.get("counts", {})
    if counts.get("official_inventory") != len(official):
        errors.append(f"counts.official_inventory={counts.get('official_inventory')} but rows={len(official)}")
    if counts.get("experimental") != len(experimental):
        errors.append(f"counts.experimental={counts.get('experimental')} but rows={len(experimental)}")

    executed = [r for r in official if r.get("testing_vm") == "executed"]
    missing = [r for r in official if r.get("testing_vm") == "missing"]
    other = [r["name"] for r in official if r.get("testing_vm") not in ("executed", "missing")]
    if other:
        errors.append(f"testing_vm must be executed or missing: {other}")
    if len(executed) + len(missing) != len(official):
        errors.append("testing_vm classification does not cover every row")

    implemented_ev = {k: 0 for k in ("independent", "partly-assumed", "production-derived")}
    for r in executed:
        ev = r.get("evidence")
        if ev not in EVIDENCE:
            errors.append(f"{r['name']}: executed row has evidence {ev!r}")
        else:
            implemented_ev[ev] += 1
    recorded_ev = matrix.get("evidence_counts_official_implemented", {})
    for key, value in implemented_ev.items():
        if recorded_ev.get(key) != value:
            errors.append(f"evidence_counts_official_implemented[{key}]={recorded_ev.get(key)} but rows give {value}")
    if matrix.get("evidence_counts_official_missing") != len(missing):
        errors.append(
            f"evidence_counts_official_missing={matrix.get('evidence_counts_official_missing')} but rows give {len(missing)}"
        )

    for r in official:
        name = r["name"]
        gaps = set(r.get("coverage_gap", []))
        # Testing VM: executed status, recorded arities and gap flag must agree.
        if r.get("testing_vm") == "missing":
            if r.get("testing_vm_accepted_arities"):
                errors.append(f"{name}: missing but accepted arities recorded")
            if GAP_TVM not in gaps:
                errors.append(f"{name}: missing without '{GAP_TVM}' gap flag")
            if r.get("evidence") is not None:
                errors.append(f"{name}: missing Testing VM row carries evidence {r.get('evidence')!r}")
        else:
            if not r.get("testing_vm_accepted_arities") and not r.get("testing_vm_rejected_arities"):
                errors.append(f"{name}: executed without any arity result from the probe")
            if GAP_TVM in gaps:
                errors.append(f"{name}: executed but flagged '{GAP_TVM}'")
        # Sono-GCC routing.
        if r.get("sono_gcc_route") not in ROUTES_SONO:
            errors.append(f"{name}: sono_gcc_route {r.get('sono_gcc_route')!r} invalid")
        eligible = bool(r.get("sono_gcc_eligible_arities"))
        if (r.get("sono_gcc_route") == "direct") != eligible:
            errors.append(f"{name}: sono_gcc_route disagrees with eligible arities")
        if (GAP_SONO in gaps) == eligible:
            errors.append(f"{name}: '{GAP_SONO}' flag disagrees with eligible arities")
        if r.get("sono_gcc") != r.get("sono_gcc_route"):
            errors.append(f"{name}: sono_gcc field disagrees with sono_gcc_route")
        # WASM JIT routing (source-read route table).
        if r.get("wasm_jit_route") not in ROUTES_WASM:
            errors.append(f"{name}: wasm_jit_route {r.get('wasm_jit_route')!r} invalid")
        if (GAP_WASM in gaps) != (r.get("wasm_jit_route") == "absent"):
            errors.append(f"{name}: '{GAP_WASM}' flag disagrees with wasm_jit_route")
        if r.get("compiled_graph_route") not in ROUTES_CG:
            errors.append(f"{name}: compiled_graph_route {r.get('compiled_graph_route')!r} invalid")
        # Test mentions.
        if (GAP_NOTEST in gaps) != (not r.get("tests_mentioning")):
            errors.append(f"{name}: '{GAP_NOTEST}' flag disagrees with tests_mentioning")
        # Evidence: independent needs an executed row and a literal expectation test.
        if r.get("evidence") == "independent":
            if r.get("testing_vm") != "executed":
                errors.append(f"{name}: independent without an executed Testing VM row")
            if literal_expectation_test(name, literal_names) is None:
                errors.append(f"{name}: independent without a literal expectation test")
        # Wiki consultation record.
        url = r.get("spec_source_url", "")
        if not url.startswith("https://wiki.sonolus.com/engine-specs/functions/"):
            errors.append(f"{name}: spec_source_url missing or not an official function page")
        if not r.get("spec_source_accessed"):
            errors.append(f"{name}: spec_source_accessed missing")
        if "uncertain: no pinned wiki" in str(r.get("expected_semantics", "")):
            errors.append(f"{name}: stale 'no pinned wiki' expectation text")

    for r in experimental:
        if r.get("testing_vm") != "missing" or GAP_TVM not in r.get("coverage_gap", []):
            errors.append(f"experimental {r.get('name')}: Testing VM status must be missing and flagged")
    return errors


def load_matrix():
    return json.loads(MATRIX.read_text(encoding="utf-8"))


def self_test():
    def base_row(name, **kw):
        row = {
            "name": name, "testing_vm": "executed", "testing_vm_accepted_arities": [1],
            "sono_gcc_route": "direct", "sono_gcc_eligible_arities": [1], "sono_gcc": "direct",
            "testing_vm_rejected_arities": [],
            "wasm_jit_route": "direct", "compiled_graph_route": "direct",
            "coverage_gap": [], "tests_mentioning": ["x"], "evidence": "partly-assumed",
            "spec_source_url": "https://wiki.sonolus.com/engine-specs/functions/" + snake(name),
            "spec_source_accessed": "2026-12-27", "expected_semantics": "documented: x",
        }
        row.update(kw)
        return row

    def build(rows, experimental=(), **counts):
        executed = [r for r in rows if r.get("testing_vm") == "executed"]
        missing = [r for r in rows if r.get("testing_vm") == "missing"]
        ev = {k: 0 for k in EVIDENCE}
        for r in executed:
            if r.get("evidence") in ev:
                ev[r["evidence"]] += 1
        exp_rows = list(experimental)
        return {
            "official": rows, "experimental": exp_rows,
            "counts": {"official_inventory": len(rows), "experimental": len(exp_rows)},
            "evidence_counts_official_implemented": ev,
            "evidence_counts_official_missing": len(missing),
        }

    literal = {"literal_abs_expectations_hold_for_reference_and_watch_vm"}
    good = build([base_row("Abs")])
    assert check(good, literal) == [], check(good, literal)

    cases = {
        "duplicate name": build([base_row("Abs"), base_row("Abs")]),
        "stale count": {**build([base_row("Abs")]), "counts": {"official_inventory": 2, "experimental": 0}},
        "gap flag without missing": build([base_row("Abs", coverage_gap=[GAP_TVM], sono_gcc="direct")]),
        "executed without probe record": build([base_row("Abs", testing_vm_accepted_arities=[])]),
        "missing without gap flag": build([base_row("Abs", testing_vm="missing", testing_vm_accepted_arities=[], evidence=None, coverage_gap=[GAP_TVM], sono_gcc_route="fallback", sono_gcc_eligible_arities=[], sono="fallback", sono_gcc="fallback", wasm_jit_route="absent")]),
        "independent without literal test": build([base_row("Floor", evidence="independent")]),
        "independent without executed row": build([base_row("Abs", evidence="independent", testing_vm="missing", testing_vm_accepted_arities=[], coverage_gap=[GAP_TVM], evidence_extra=None)]),
        "sono route vs eligibility": build([base_row("Abs", sono_gcc_eligible_arities=[])]),
        "wasm absent flag mismatch": build([base_row("Abs", wasm_jit_route="absent")]),
        "stale no-wiki text": build([base_row("Abs", expected_semantics="uncertain: no pinned wiki text in repo")]),
        "evidence count mismatch": {**build([base_row("Abs")]), "evidence_counts_official_implemented": {"independent": 1, "partly-assumed": 0, "production-derived": 0}},
    }
    for label, matrix in cases.items():
        errors = check(matrix, literal)
        if not errors:
            raise SystemExit(f"self-test: seeded violation not detected: {label}")
    # Prefix-only literal names must not satisfy an independent row.
    prefix_only = build([base_row("Set", evidence="independent")])
    if not check(prefix_only, {"literal_set_add_expectations"}):
        raise SystemExit("self-test: prefix-only literal_set_* accepted for independent row Set")
    if check(build([base_row("Set", evidence="independent")]), {"literal_set_expectations"}):
        raise SystemExit("self-test: exact literal_set_expectations rejected for independent row Set")
    # Literal-name pattern must find a real test name in the tree.
    names = literal_fn_names(ROOT)
    if not any(n.startswith("literal_equal_") for n in names):
        raise SystemExit("self-test: literal test discovery found no literal_equal_* test")
    print(f"self-test passed ({len(cases)} seeded violations detected)")


def main(argv):
    if "--self-test" in argv:
        self_test()
        return 0
    matrix = load_matrix()
    errors = check(matrix, literal_fn_names(ROOT))
    for e in errors:
        print(f"ERROR: {e}")
    print(f"vm matrix: {len(matrix.get('official', []))} official, "
          f"{len(matrix.get('experimental', []))} experimental, {len(errors)} finding(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
