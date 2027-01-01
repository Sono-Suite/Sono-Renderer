#!/usr/bin/env python3
"""Generate the per-instruction, per-backend VM test report (VM-TEST-12).

Inputs (all tracked, none hand-kept in this script except the case-to-operation map):
  - docs/vm-conformance-matrix.json        official rows (routes, evidence, Testing VM status)
  - tests/reference_vm/backend_runs.rs     KNOWN_ARITY_DISCREPANCIES (compiled graph / interpreter vs RefVm)
  - tests/reference_vm/backend_runs.rs     KNOWN_BACKEND_FINDING_DISCREPANCIES (compiled graph / Sono-GCC)
  - tests/reference_vm/findings_dispositions.rs  KNOWN_INTERPRETER_DISCREPANCIES
  - web/scripts/watch-jit-parity-run.mjs   EXPECTED case names and KNOWN_DIVERGENCES (WASM JIT)
  - web/scripts/watch-jit-findings-run.mjs KNOWN_DIVERGENCES (WASM JIT findings module, VM-DISP-02)
  - web/crates/renderer-core/src/watch_wasm_jit.rs  JitFindingCase entries (findings module cases)
  - tests/reference_vm/mode_contracts.rs, mode_backends.rs  VM-TEST-09 mode test names

Outputs:
  - docs/vm-test-report.json   structured per-operation rows
  - docs/VM_TEST_REPORT.md     human-readable tables

Classification is derived from the rows and the registries; it does not prove semantic
correctness. Reproduce with:
  python3 scripts/generate_vm_test_report.py          # write both outputs
  python3 scripts/generate_vm_test_report.py --check  # exit 1 if the tracked outputs are stale

Stdlib only. Experimental registry entries (VM-EX-06) are not part of this report.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MATRIX = ROOT / "docs" / "vm-conformance-matrix.json"
BACKEND_RUNS = ROOT / "tests" / "reference_vm" / "backend_runs.rs"
FINDINGS = ROOT / "tests" / "reference_vm" / "findings_dispositions.rs"
JIT_RUNNER = ROOT / "web" / "scripts" / "watch-jit-parity-run.mjs"
JIT_FINDINGS_RUNNER = ROOT / "web" / "scripts" / "watch-jit-findings-run.mjs"
JIT_EMITTER = ROOT / "web" / "crates" / "renderer-core" / "src" / "watch_wasm_jit.rs"
MODE_SOURCES = [
    ROOT / "tests" / "reference_vm" / "mode_contracts.rs",
    ROOT / "tests" / "reference_vm" / "mode_backends.rs",
]
OUT_JSON = ROOT / "docs" / "vm-test-report.json"
OUT_MD = ROOT / "docs" / "VM_TEST_REPORT.md"

# Operations exercised by each WASM JIT runner case (EXPECTED name -> matrix names).
# Every runner case name must appear here; the generator fails otherwise.
RUNNER_CASE_OPS = {
    "add": ["Add"],
    "div_zero": ["Divide"],
    "not_nan": ["Not"],
    "if_nan": ["If"],
    "mod_neg": ["Mod"],
    "rem_neg": ["Rem"],
    "switch_int": ["SwitchIntegerWithDefault"],
    "block_break1": ["Block", "Break"],
    "block_break2": ["Block", "Break"],
    "while_false": ["While"],
    "dowhile_false": ["DoWhile"],
    "inc_pre_post": ["IncrementPre", "IncrementPost"],
    "dag_outlined": ["Add"],
    "jumploop": ["JumpLoop"],
    "slab_rw": ["Set", "Get"],
    "slab_oob": ["Get"],
    "round_pos_half": ["Round"],
    "round_neg_half": ["Round"],
    "round_2_5": ["Round"],
    "round_neg_2_5": ["Round"],
    "round_below_half": ["Round"],
    "mod_zero": ["Mod"],
    "sign_neg": ["Sign"],
    "sign_zero": ["Sign"],
    "sign_nan": ["Sign"],
    "frac_neg": ["Frac"],
    "lerp": ["Lerp"],
    "lerp_clamped": ["LerpClamped"],
    "unlerp": ["Unlerp"],
    "unlerp_clamped": ["UnlerpClamped"],
    "remap": ["Remap"],
    "remap_clamped": ["RemapClamped"],
    "unlerp_equal_bounds": ["Unlerp"],
    "remap_equal_bounds": ["Remap"],
    "min_nan": ["Min"],
    "max_nan": ["Max"],
    "clamp_reversed": ["Clamp"],
    "rem_large_quotient": ["Rem"],
    "mod_large_quotient": ["Mod"],
}

# Operations exercised by each WASM JIT findings case (finding ID -> matrix names). The
# cases are the B2-D*, B4-DV*, B5-DV* and B6-BR graphs emitted by `emits_findings_parity_test_module`.
FINDING_CASE_OPS = {
    "B2-D1": ["Divide"],
    "B2-D2": ["Unlerp"],
    "B2-D3a": ["Min"],
    "B2-D4": ["Clamp"],
    "B2-D5": ["Rem", "Mod"],
    "B4-DV1": ["Copy"],
    "B4-DV2": ["IncrementPre", "IncrementPost"],
    "B4-DV3": ["GetShifted"],
    "B4-DV4": ["SetShifted", "SetAddShifted"],
    "B4-DV5": ["SetAdd", "Set"],
    "B5-DV1": ["And"],
    "B5-DV2": ["Or"],
    "B5-DV3": ["JumpLoop"],
    "B5-DV4": ["JumpLoop"],
    "B6-BR": ["Break", "While"],
}


def read(path):
    return path.read_text(encoding="utf-8")


def rust_const_tuples(source, const_name):
    """Return the string tuples of a Rust `const NAME: &[...] = &[ ... ];` array."""
    m = re.search(
        r"const " + re.escape(const_name) + r"\b[^=]*=\s*&\[(.*?)\];", source, re.S
    )
    if not m:
        raise SystemExit(f"generator: const {const_name} not found")
    body = m.group(1)
    rows = []
    for tup in re.finditer(r"\(([^()]*)\)", body):
        strings = re.findall(r'"([^"]*)"', tup.group(1))
        rows.append(tuple(strings))
    return rows


def jit_known_and_cases(source):
    cases = [m.group(1) for m in re.finditer(r'\{ name: "([a-z0-9_]+)", root: \d+', source)]
    km = re.search(r"const KNOWN_DIVERGENCES = \{(.*?)\};", source, re.S)
    if not km:
        raise SystemExit("generator: KNOWN_DIVERGENCES not found")
    known = {}
    for m in re.finditer(r"^\s*([a-z0-9_]+):\s*\"([^\"]*)\"", km.group(1), re.M):
        known[m.group(1)] = m.group(2)
    return cases, known


def jit_findings_cases(source):
    return [
        (m.group(1), m.group(2))
        for m in re.finditer(
            r'JitFindingCase \{\s*finding: "([^"]+)",\s*name: "([^"]+)"', source
        )
    ]


def jit_findings_known(source):
    km = re.search(r"const KNOWN_DIVERGENCES = \[(.*?)\];", source, re.S)
    if not km:
        raise SystemExit("generator: findings KNOWN_DIVERGENCES not found")
    rows = []
    for m in re.finditer(
        r'finding: "([^"]+)",\s*name: "([^"]+)",\s*actual: "([^"]*)",\s*reason: "([^"]*)"',
        km.group(1),
    ):
        rows.append(m.groups())
    return rows


def mode_test_names():
    names = []
    for path in MODE_SOURCES:
        names += [f"{path.stem}::{m}" for m in re.findall(r"#\[test\]\s*fn (\w+)", read(path))]
    return names


def build():
    matrix = json.loads(read(MATRIX))
    rows = matrix["official"]
    names = [r["name"] for r in rows]
    name_set = set(names)

    backend_src = read(BACKEND_RUNS)
    findings_src = read(FINDINGS)
    jit_src = read(JIT_RUNNER)

    arity_known = rust_const_tuples(backend_src, "KNOWN_ARITY_DISCREPANCIES")
    backend_finding_known = rust_const_tuples(backend_src, "KNOWN_BACKEND_FINDING_DISCREPANCIES")
    interp_known = rust_const_tuples(findings_src, "KNOWN_INTERPRETER_DISCREPANCIES")
    jit_cases, jit_known = jit_known_and_cases(jit_src)
    findings_cases = jit_findings_cases(read(JIT_EMITTER))
    findings_known = jit_findings_known(read(JIT_FINDINGS_RUNNER))
    mode_tests = mode_test_names()

    errors = []
    for finding, name in findings_cases:
        if finding not in FINDING_CASE_OPS:
            errors.append(f"findings JIT case {finding} {name} has no operation mapping")
    for finding, ops in FINDING_CASE_OPS.items():
        for op in ops:
            if op not in name_set:
                errors.append(f"findings JIT finding {finding} maps to unknown operation {op}")
    for finding, name, _actual, _reason in findings_known:
        if (finding, name) not in findings_cases:
            errors.append(f"findings KNOWN_DIVERGENCES entry {finding} {name} has no case")
    unmapped = [c for c in jit_cases if c not in RUNNER_CASE_OPS]
    if unmapped:
        errors.append(f"runner cases without an operation mapping: {unmapped}")
    for case, ops in RUNNER_CASE_OPS.items():
        for op in ops:
            if op not in name_set:
                errors.append(f"runner case {case} maps to unknown operation {op}")
    for case in jit_known:
        if case not in RUNNER_CASE_OPS:
            errors.append(f"KNOWN_DIVERGENCES entry {case} has no mapping")
    if errors:
        raise SystemExit("generator: " + "; ".join(errors))

    # Registry entries per operation.
    registry = []  # (backend, operation or case, kind, reason)
    for name, reason in arity_known:
        registry.append(("interpreter / compiled-graph", name, "arity/value disagreement with RefVm", reason))
    for backend, finding, case in backend_finding_known:
        registry.append((backend, f"{finding} {case}", "finding case disagreement", ""))
    for finding, case in interp_known:
        registry.append(("interpreter", f"{finding} {case}", "finding case disagreement", ""))
    jit_op_discrepancy = {}
    for case, reason in jit_known.items():
        ops = RUNNER_CASE_OPS[case]
        registry.append(("wasm-jit", case, "runner mismatch against Testing VM expectation", reason))
        for op in ops:
            jit_op_discrepancy.setdefault(op, []).append(case)

    jit_findings_op_disc = {}
    for finding, name, _actual, reason in findings_known:
        registry.append(("wasm-jit (findings)", f"{finding} {name}", "findings case disagreement", reason))
        for op in FINDING_CASE_OPS[finding]:
            jit_findings_op_disc.setdefault(op, []).append(f"{finding} {name}")

    arity_ops = {}
    for name, reason in arity_known:
        arity_ops.setdefault(name, []).append(reason)

    jit_ops = {}
    for case in jit_cases:
        for op in RUNNER_CASE_OPS[case]:
            jit_ops.setdefault(op, []).append(case)

    out_rows = []
    for r in rows:
        name = r["name"]
        tvm = r.get("testing_vm")
        evidence = r.get("evidence")
        interp = "direct" if r.get("native_interpreter") else "absent"
        if tvm != "executed":
            classification = "unresolved: no Testing VM expectation"
        elif evidence == "independent":
            classification = "independently verified (literal expectation)"
        elif evidence == "partly-assumed":
            classification = "Testing VM executed; expectation partly assumed"
        else:
            classification = "production-derived; not conformance evidence"
        disc = []
        if name in jit_op_discrepancy:
            disc.append("wasm-jit: " + ", ".join(sorted(jit_op_discrepancy[name])))
        if name in arity_ops:
            disc.append("interpreter/compiled-graph arity: " + "; ".join(arity_ops[name]))
        if name in jit_findings_op_disc:
            disc.append("wasm-jit findings: " + ", ".join(sorted(jit_findings_op_disc[name])))
        out_rows.append(
            {
                "operation": name,
                "category": r.get("category"),
                "testing_vm": tvm,
                "evidence_class": evidence,
                "classification": classification,
                "backends": {
                    "interpreter": interp,
                    "compiled_graph": r.get("compiled_graph_route"),
                    "sono_gcc": r.get("sono_gcc_route"),
                    "wasm_jit_route": r.get("wasm_jit_route"),
                    "wasm_jit_runner_cases": jit_ops.get(name, []),
                    "wasm_jit_findings_cases": sorted(
                        f"{fn} {c}" for fn, c in findings_cases if name in FINDING_CASE_OPS[fn]
                    ),
                },
                "known_discrepancies": disc,
                "coverage_gaps": r.get("coverage_gap") or [],
                "evidence_assumptions": r.get("evidence_assumptions") or [],
            }
        )

    summary = {
        "official_operations": len(rows),
        "testing_vm_executed": sum(1 for r in out_rows if r["testing_vm"] == "executed"),
        "testing_vm_missing": sum(1 for r in out_rows if r["testing_vm"] != "executed"),
        "evidence_independent": sum(1 for r in out_rows if r["evidence_class"] == "independent"),
        "evidence_partly_assumed": sum(1 for r in out_rows if r["evidence_class"] == "partly-assumed"),
        "compiled_graph_direct": sum(1 for r in out_rows if r["backends"]["compiled_graph"] == "direct"),
        "compiled_graph_generic_fallback": sum(
            1 for r in out_rows if r["backends"]["compiled_graph"] == "generic-fallback"
        ),
        "sono_gcc_direct": sum(1 for r in out_rows if r["backends"]["sono_gcc"] == "direct"),
        "sono_gcc_fallback": sum(1 for r in out_rows if r["backends"]["sono_gcc"] == "fallback"),
        "wasm_jit_direct": sum(1 for r in out_rows if r["backends"]["wasm_jit_route"] == "direct"),
        "wasm_jit_host_bridge": sum(1 for r in out_rows if r["backends"]["wasm_jit_route"] == "host-bridge"),
        "wasm_jit_absent": sum(1 for r in out_rows if r["backends"]["wasm_jit_route"] == "absent"),
        "wasm_jit_runner_cases_total": len(jit_cases),
        "wasm_jit_runner_known_divergences": len(jit_known),
        "operations_with_wasm_jit_runner_case": sum(1 for r in out_rows if r["backends"]["wasm_jit_runner_cases"]),
        "wasm_jit_findings_cases_total": len(findings_cases),
        "wasm_jit_findings_known_divergences": len(findings_known),
        "operations_with_wasm_jit_findings_case": sum(
            1 for r in out_rows if r["backends"]["wasm_jit_findings_cases"]
        ),
        "operations_with_known_discrepancy": sum(1 for r in out_rows if r["known_discrepancies"]),
        "vm_test_09_mode_tests": len(mode_tests),
        "registry_entries": len(registry),
    }
    return {
        "source": "docs/vm-conformance-matrix.json and the registries named in the generator header",
        "generated_by": "scripts/generate_vm_test_report.py",
        "scope": "official operations (191 rows); experimental registry excluded (VM-EX-06)",
        "summary": summary,
        "operations": out_rows,
        "registry": [
            {"backend": b, "subject": s, "kind": k, "reason": why} for (b, s, k, why) in registry
        ],
        "testing_vm_mode_contracts": {
            "modes": ["Strict", "Additive", "FullExperimental"],
            "sources": [str(p.relative_to(ROOT)).replace("\\", "/") for p in MODE_SOURCES],
            "tests": mode_tests,
            "gaps": [
                "Override and Legacy precedence rows: the registry has no Override or Legacy entries",
                "Testing VM executes no Additive or FullExperimental instruction (RefVm is Strict-only)",
            ],
        },
    }


def md_escape(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def render_md(data):
    s = data["summary"]
    lines = [
        "# Testing VM test report (per instruction, per backend)",
        "",
        "<!-- Generated by scripts/generate_vm_test_report.py from docs/vm-conformance-matrix.json",
        "and the discrepancy registries in tests/reference_vm/. Do not edit by hand. -->",
        "",
        "Classification is derived from the matrix rows. `independently verified` requires a",
        "literal expectation (matrix `evidence = independent`). `partly assumed` means the Testing",
        "VM executes the operation but some convention, boundary or edge is assumed. `unresolved`",
        "means the Testing VM has no executed expectation yet. Routes are the matrix's source-read",
        "routes; `WASM JIT runner` lists the parity-runner cases that exercise the operation.",
        "A route is not execution evidence unless a test or runner case executed it.",
        "",
        "## Summary",
        "",
        f"- Official operations: {s['official_operations']}",
        f"- Testing VM executed: {s['testing_vm_executed']}; missing: {s['testing_vm_missing']}",
        f"- Evidence: independent {s['evidence_independent']}; partly assumed {s['evidence_partly_assumed']}",
        f"- Compiled graph routes: direct {s['compiled_graph_direct']}; generic fallback {s['compiled_graph_generic_fallback']}",
        f"- Sono-GCC routes: direct {s['sono_gcc_direct']}; fallback {s['sono_gcc_fallback']}",
        f"- WASM JIT routes: direct {s['wasm_jit_direct']}; host bridge {s['wasm_jit_host_bridge']}; absent {s['wasm_jit_absent']}",
        f"- WASM JIT runner: {s['wasm_jit_runner_cases_total']} cases, {s['wasm_jit_runner_known_divergences']} known divergences, covering {s['operations_with_wasm_jit_runner_case']} operations",
        f"- WASM JIT findings module (VM-DISP-02): {s['wasm_jit_findings_cases_total']} cases, {s['wasm_jit_findings_known_divergences']} known divergences, covering {s['operations_with_wasm_jit_findings_case']} operations",
        f"- Operations with a registered known discrepancy: {s['operations_with_known_discrepancy']}",
        f"- Mode contracts (VM-TEST-09): {s['vm_test_09_mode_tests']} tests keeping Strict, Additive and FullExperimental separate",
        "",
        "Compiled-graph and Sono-GCC finding-case execution (VM-DISP-02) is in",
        "`findings_compiled_graph_and_sono_gcc_agree_or_are_known` (tests/reference_vm/backend_runs.rs).",
        "Sono-GCC reports `fallback` for those roots, so they show VM-cut execution rather than a",
        "native callback.",
        "",
        "## Per operation",
        "",
        "| Operation | Testing VM | Evidence | Interpreter | Compiled graph | Sono-GCC | WASM JIT route | WASM JIT runner | WASM JIT findings | Known discrepancy | Classification | Coverage gap |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in data["operations"]:
        b = r["backends"]
        runner = ", ".join(b["wasm_jit_runner_cases"]) if b["wasm_jit_runner_cases"] else "not run"
        findings = ", ".join(b["wasm_jit_findings_cases"]) if b["wasm_jit_findings_cases"] else "not run"
        lines.append(
            "| "
            + " | ".join(
                md_escape(x)
                for x in [
                    r["operation"],
                    r["testing_vm"],
                    r["evidence_class"],
                    b["interpreter"],
                    b["compiled_graph"],
                    b["sono_gcc"],
                    b["wasm_jit_route"],
                    runner,
                    findings,
                    "; ".join(r["known_discrepancies"]) or "none registered",
                    r["classification"],
                    "; ".join(r["coverage_gaps"]) or "none listed",
                ]
            )
            + " |"
        )
    lines += [
        "",
        "## Registry of known discrepancies",
        "",
        "Entries are disagreements recorded for Phase 2. A registry entry is not a confirmed",
        "production defect until its expectation is established independently (see the reason",
        "column and REFERENCE_VM.md). Interpreter and compiled-graph entries come from the Rust",
        "tests; WASM JIT entries come from the parity runner.",
        "",
        "| Backend | Subject | Kind | Reason |",
        "| --- | --- | --- | --- |",
    ]
    for e in data["registry"]:
        lines.append(
            f"| {md_escape(e['backend'])} | {md_escape(e['subject'])} | {md_escape(e['kind'])} | {md_escape(e['reason'] or 'see test source')} |"
        )
    mode = data["testing_vm_mode_contracts"]
    lines += [
        "",
        "## Mode contracts (VM-TEST-09)",
        "",
        "Strict, Additive and FullExperimental are kept separate by literal contracts: the activation",
        "matrix, official precedence, cache namespaces, Sono-GCC and WASM JIT eligibility and FP64",
        "storage. The contract tables are in `tests/reference_vm/mode_contracts.rs`; the comparison",
        "against production `experimental_vm` is in `tests/reference_vm/mode_backends.rs`.",
        "",
        "Gaps:",
    ]
    lines += [f"- {g}" for g in mode["gaps"]]
    lines += ["", "| Test |", "| --- |"]
    lines += [f"| {md_escape(name)} |" for name in mode["tests"]]
    lines.append("")
    return "\n".join(lines)


def main(argv):
    data = build()
    json_text = json.dumps(data, indent=2, ensure_ascii=False) + "\n"
    md_text = render_md(data)
    if "--check" in argv:
        stale = []
        if not OUT_JSON.exists() or read(OUT_JSON) != json_text:
            stale.append(str(OUT_JSON.relative_to(ROOT)))
        if not OUT_MD.exists() or read(OUT_MD) != md_text:
            stale.append(str(OUT_MD.relative_to(ROOT)))
        if stale:
            print("stale generated report: " + ", ".join(stale) + " (run scripts/generate_vm_test_report.py)")
            return 1
        print("vm test report: up to date")
        return 0
    OUT_JSON.write_text(json_text, encoding="utf-8", newline="\n")
    OUT_MD.write_text(md_text, encoding="utf-8", newline="\n")
    s = data["summary"]
    print(
        f"vm test report: {s['official_operations']} operations, "
        f"{s['operations_with_known_discrepancy']} with known discrepancies, "
        f"{len(data['registry'])} registry entries"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
