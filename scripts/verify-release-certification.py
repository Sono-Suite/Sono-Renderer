"""Validate private, exact-source local release harness reports."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from test_harness import job_spec

FIXTURE_ROOT = ROOT

REQUIRED = {"native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "web-build", "real-chart", "scoring-benchmark", "native-wasm"}


def validate_report(report, revision):
    if report.get("schema") != 1 or report.get("suite") != "release": raise ValueError("expected schema 1 release report")
    if report.get("revision") != revision or report.get("source_verified") is not True or report.get("source_clean") is not True: raise ValueError("source must be clean and match requested SHA")
    rows = report.get("results")
    if not isinstance(rows, list) or len(rows) != len(REQUIRED): raise ValueError("release report must contain exactly one row per required job")
    by_name = {}
    for row in rows:
        name = row.get("name")
        if name not in REQUIRED or name in by_name: raise ValueError(f"unexpected or duplicate job row: {name!r}")
        if row.get("status") != "passed" or row.get("return_code") != 0: raise ValueError(f"{name}: job did not pass with return code 0")
        command, cwd = job_spec(name)
        if row.get("command") != command or row.get("cwd") != cwd.relative_to(ROOT).as_posix():
            raise ValueError(f"{name}: command or working directory does not match certified harness job")
        by_name[name] = row
    if set(by_name) != REQUIRED: raise ValueError("release report has missing required job rows")
    wasm_hashes = by_name["wasm-build"].get("wasm_artifact_hashes")
    packaged_hashes = by_name["web-build"].get("wasm_artifact_hashes")
    if not isinstance(wasm_hashes, dict) or not wasm_hashes or packaged_hashes != wasm_hashes:
        raise ValueError("web build WASM hashes do not match fresh WASM build evidence")
    summary = report.get("summary")
    if not isinstance(summary, dict) or summary != {s: (len(REQUIRED) if s == "passed" else 0) for s in ("passed", "failed", "skipped", "unsupported", "unverified")}:
        raise ValueError("summary counts do not match all-passed result rows")
    expected = {}
    manifest = json.loads((FIXTURE_ROOT / "scripts/test-harness.json").read_text(encoding="utf-8"))
    for item in manifest["fixtures"]:
        expected[item["path"]] = item["sha256"]
        for dependency in item.get("dependencies", []): expected[dependency["path"]] = dependency["sha256"]
    hashes = report.get("fixture_hashes")
    if not isinstance(hashes, dict) or not expected.keys() <= hashes.keys(): raise ValueError("report is missing pinned chart/engine/resource fixture digests")
    for path, digest in expected.items():
        if not isinstance(digest, str) or len(digest) != 64 or any(c not in "0123456789abcdef" for c in digest): raise ValueError(f"manifest digest invalid: {path}")
        if hashes[path] != digest: raise ValueError(f"fixture digest mismatch: {path}")
        actual_path = FIXTURE_ROOT / path
        if not actual_path.is_file() or hashlib.sha256(actual_path.read_bytes()).hexdigest() != digest: raise ValueError(f"local fixture missing or changed: {path}")
    return report.get("platform")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("revision", nargs="?", help="exact 40-character source commit")
    parser.add_argument("reports", nargs="*", type=Path)
    args = parser.parse_args()
    if args.self_test:
        global FIXTURE_ROOT
        revision = "a" * 40
        temporary = tempfile.TemporaryDirectory(prefix="certifier-self-test-")
        FIXTURE_ROOT = Path(temporary.name)
        (FIXTURE_ROOT / "scripts").mkdir(parents=True)
        fixture_items = []
        hashes = {}
        for index in range(7):
            files = [(f"fixtures/chart-{index}.bin", f"synthetic-chart-{index}"), (f"fixtures/engine-{index}.bin", f"synthetic-engine-{index}"), (f"fixtures/resource-{index}.bin", f"synthetic-resource-{index}")]
            item = {"path":files[0][0],"sha256":hashlib.sha256(files[0][1].encode()).hexdigest(),"dependencies":[]}
            for path, contents in files:
                target = FIXTURE_ROOT / path; target.parent.mkdir(parents=True, exist_ok=True); target.write_bytes(contents.encode())
                hashes[path] = hashlib.sha256(contents.encode()).hexdigest()
                if path != item["path"]: item["dependencies"].append({"path":path,"sha256":hashes[path]})
            fixture_items.append(item)
        (FIXTURE_ROOT / "scripts/test-harness.json").write_text(json.dumps({"fixtures":fixture_items}), encoding="utf-8")
        rows = []
        for name in sorted(REQUIRED):
            command, cwd = job_spec(name)
            rows.append({"name":name,"status":"passed","return_code":0,"command":command,"cwd":cwd.relative_to(ROOT).as_posix()})
        artifact_sample = {name: "a" * 64 for name in ("sono_renderer_renderer.js", "sono_renderer_renderer.d.ts", "sono_renderer_renderer_bg.wasm", "sono_renderer_renderer_bg.wasm.d.ts", "sono_renderer_renderer.manifest.json")}
        next(row for row in rows if row["name"] == "wasm-build")["wasm_artifact_hashes"] = artifact_sample
        next(row for row in rows if row["name"] == "web-build")["wasm_artifact_hashes"] = dict(artifact_sample)
        valid = {"schema":1,"suite":"release","revision":revision,"source_verified":True,"source_clean":True,"platform":"Windows-test","fixture_hashes":hashes,"results":rows,"summary":{"passed":len(REQUIRED),"failed":0,"skipped":0,"unsupported":0,"unverified":0}}
        assert validate_report(valid, revision)
        sample_path = FIXTURE_ROOT / next(iter(hashes)); sample_bytes = sample_path.read_bytes(); sample_path.unlink()
        try:
            try: validate_report(valid, revision)
            except ValueError: pass
            else: raise AssertionError("missing local fixture accepted")
        finally: sample_path.write_bytes(sample_bytes)
        sample_path.write_bytes(b"tampered fixture")
        try:
            try: validate_report(valid, revision)
            except ValueError: pass
            else: raise AssertionError("tampered local fixture accepted")
        finally: sample_path.write_bytes(sample_bytes)
        mutations = []
        for change in (
            lambda r: r.update(results=r["results"] + [r["results"][0]]),
            lambda r: r.update(results=r["results"][1:]),
            lambda r: r["results"][0].update(command=["false"]),
            lambda r: r["results"][0].update(return_code=1),
            lambda r: r.update(summary={**r["summary"],"passed":len(REQUIRED)-1}),
            lambda r: r["fixture_hashes"].update({next(iter(r["fixture_hashes"])):"0"*64}),
            lambda r: r["fixture_hashes"].pop(next(iter(r["fixture_hashes"]))),
            lambda r: next(row for row in r["results"] if row["name"] == "web-build")["wasm_artifact_hashes"].update({"sono_renderer_renderer_bg.wasm":"0"*64}),
        ):
            broken = json.loads(json.dumps(valid)); change(broken); mutations.append(broken)
        for broken in mutations:
            try: validate_report(broken, revision)
            except ValueError: continue
            raise AssertionError("malformed certification evidence accepted")
        print("certification verifier self-tests passed")
        temporary.cleanup()
        return 0
    if not args.revision or not args.reports: parser.error("REVISION and at least one report are required")
    if len(args.revision) != 40 or any(c not in "0123456789abcdef" for c in args.revision):
        parser.error("revision must be a lowercase full Git SHA")
    platforms = set()
    fixture_hashes = None
    for report_path in args.reports:
        try:
            report = json.loads(report_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            parser.error(f"cannot read {report_path}: {exc}")
        try: host = validate_report(report, args.revision)
        except (KeyError, TypeError, ValueError) as exc: parser.error(f"{report_path}: {exc}")
        if not isinstance(host, str) or not host: parser.error(f"{report_path}: platform is required")
        if fixture_hashes is not None and fixture_hashes != report["fixture_hashes"]:
            parser.error(f"{report_path}: fixture hashes differ across platforms")
        fixture_hashes = report["fixture_hashes"]
        platforms.add(host.split("-")[0].lower())
    if not {"windows", "linux"} <= platforms:
        parser.error("release certification requires successful Windows and Linux reports")
    print(f"validated clean release reports for {args.revision} on Windows and Linux")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
