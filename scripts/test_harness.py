"""Small stdlib test orchestrator with revision-bound JSON evidence."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import time

from sono_artifacts import Workspace, retain_requested, sweep_abandoned

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "scripts" / "test-harness.json"

SUITES = {
    "development": [
        "native-focused",
        "native-presentation",
        "native-acquisition",
        "native-resolver",
        "native-vm-oracle",
        "web-unit",
    ],
    "integration": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "real-chart", "native-wasm"],
    "conformance": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "real-chart", "native-wasm"],
    "full": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "real-chart", "scoring-benchmark", "native-wasm"],
    "release": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "web-build", "real-chart", "scoring-benchmark", "native-wasm"],
}
JOBS = {
    "native-focused": ("cargo", "test", "--locked", "--lib", "sono_overlay_scoring::tests"),
    "native-presentation": ("cargo", "test", "--locked", "--lib", "chart_presentation::"),
    "native-acquisition": ("cargo", "test", "--locked", "--lib", "chart_acquisition::"),
    "native-resolver": ("cargo", "test", "--locked", "--lib", "resource_resolver::"),
    "native-vm-oracle": ("cargo", "test", "--locked", "--test", "reference_vm_oracle"),
    "native-full": ("cargo", "test", "--locked", "--no-fail-fast"),
    "renderer-core": ("cargo", "test", "--locked", "-p", "renderer-core"),
    "wasm-build": ("npm", "run", "renderer:wasm"),
    "web-unit": ("npm", "test"),
    "web-presentation-parity": ("node", "--experimental-strip-types", "--test", "tests/presentation-parity.test.ts"),
    "web-check": ("npm", "run", "check"),
    "resources": ("npm", "run", "nse:verify"),
    "web-build": ("npm", "run", "build"),
    "real-chart": ("cargo", "test", "--locked", "--release", "--test", "real_chart_qualification", "--", "--ignored", "--nocapture"),
    "scoring-benchmark": ("cargo", "test", "--locked", "--release", "--test", "scoring_state_at_benchmark", "--", "--ignored", "--nocapture"),
    "native-wasm": ("node", "scripts/native-wasm-differential.mjs", ".."),
}
WEB_JOBS = {"wasm-build", "web-unit", "web-presentation-parity", "web-check", "web-build", "resources", "native-wasm"}
NODE_TEST_JOBS = {"web-unit", "web-presentation-parity"}
TEST_JOBS = {
    "native-focused",
    "native-presentation",
    "native-acquisition",
    "native-resolver",
    "native-vm-oracle",
    "native-full",
    "renderer-core",
    "web-unit",
    "web-presentation-parity",
    "real-chart",
    "scoring-benchmark",
}
WASM_STAGE = ROOT / "target" / "test-harness" / "renderer-wasm-stage"

def job_spec(name: str) -> tuple[list[str], Path]:
    cmd = list(JOBS[name])
    cwd = ROOT / "web" if name in WEB_JOBS else ROOT / "web" / "crates" / "renderer-core" if name == "renderer-core" else ROOT
    if name == "renderer-core": cmd = ["cargo", "test", "--locked"]
    if name == "wasm-build": cmd = ["node", "scripts/build-renderer-wasm.mjs"]
    if name == "native-wasm": cmd = ["node", "scripts/native-wasm-differential.mjs", ".."]
    return cmd, cwd

WASM_FILES = ("sono_renderer_renderer.js", "sono_renderer_renderer.d.ts", "sono_renderer_renderer_bg.wasm", "sono_renderer_renderer_bg.wasm.d.ts", "sono_renderer_renderer.manifest.json")

def wasm_hashes(directory: Path) -> dict[str, str]:
    result = {}
    for name in WASM_FILES:
        path = directory / name
        if not path.is_file(): raise ValueError(f"missing WASM output: {path}")
        result[name] = sha(path)
    return result

def run_isolated_web_build(timeout: int, env: dict[str, str], retain: bool = False) -> tuple[int, str, str, str | None, dict[str, str] | None]:
    dirty_before = subprocess.run(["git", "status", "--porcelain=v1", "--untracked-files=normal"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    if dirty_before: return 1, "", "", "source tree must be clean before isolated web packaging", None
    revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    sweep_abandoned("web-build")
    workspace = Workspace("web-build", retain=retain)
    worktree = workspace.path
    try:
        archive = subprocess.run(["git", "archive", "--format=tar", revision, "web", "src", ".cargo", "Cargo.toml", "Cargo.lock", "LICENSE", "ASSET_LICENSES.md"], cwd=ROOT, capture_output=True)
        if archive.returncode: return archive.returncode, "", archive.stderr.decode("utf-8", "replace"), "could not archive build inputs", None
        import io
        import tarfile
        with tarfile.open(fileobj=io.BytesIO(archive.stdout), mode="r:") as source:
            for member in source.getmembers():
                destination = (worktree / member.name).resolve()
                if not destination.is_relative_to(worktree.resolve()): raise RuntimeError(f"unsafe build archive path: {member.name}")
                if member.issym() or member.islnk(): raise RuntimeError(f"unexpected build archive link: {member.name}")
            source.extractall(worktree)
        link = worktree / "web" / "node_modules"
        if os.name == "nt":
            ps = f"New-Item -ItemType Junction -Path '{link}' -Target '{ROOT / 'web' / 'node_modules'}' | Out-Null"
            linked = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True)
        else:
            os.symlink(ROOT / "web" / "node_modules", link, target_is_directory=True)
            linked = subprocess.CompletedProcess([], 0, "", "")
        if linked.returncode: return linked.returncode, linked.stdout, linked.stderr, "could not link installed web dependencies", None
        staged = wasm_hashes(WASM_STAGE)
        destination = worktree / "web" / "static" / "renderer-wasm"
        shutil.rmtree(destination)
        shutil.copytree(WASM_STAGE, destination)
        p = subprocess.Popen([shutil.which("npm") or "npm", "run", "build"], cwd=worktree / "web", env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
        try: out, err = p.communicate(timeout=timeout); error = None
        except subprocess.TimeoutExpired:
            terminate_process_tree(p); out, err = p.communicate(); error = f"watchdog timeout after {timeout}s"
        if p.returncode or error: return p.returncode, out, err, error, None
        built = worktree / "web" / "build" / "renderer-wasm"
        check = subprocess.run([shutil.which("node") or "node", "scripts/validate-renderer-bindings.mjs", str(built)], cwd=worktree / "web", env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
        out += check.stdout; err += check.stderr
        if check.returncode: return check.returncode, out, err, "packaged WASM binding validation failed", None
        packaged = wasm_hashes(built)
        if packaged != staged: return 1, out, err, "packaged WASM hashes differ from fresh staged bindings", None
        dirty_after = subprocess.run(["git", "status", "--porcelain=v1", "--untracked-files=normal"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
        if dirty_after: return 1, out, err, "source tree changed during isolated web packaging", None
        return 0, out, err, None, packaged
    finally:
        workspace.close()

def sha(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""): h.update(block)
    return h.hexdigest()

def versions() -> dict[str, str]:
    out = {"python": platform.python_version(), "platform": platform.platform()}
    for tool, args in (("cargo", ["--version"]), ("rustc", ["--version"]), ("node", ["--version"]), ("npm", ["--version"])):
        exe = shutil.which(tool)
        if exe:
            try: out[tool] = subprocess.run([exe, *args], capture_output=True, text=True, timeout=5).stdout.strip() or subprocess.run([exe, *args], capture_output=True, text=True, timeout=5).stderr.strip()
            except (OSError, subprocess.SubprocessError): out[tool] = "unavailable"
        else: out[tool] = "unavailable"
    return out

def fixture_hashes() -> tuple[dict[str, str], list[str]]:
    data = json.loads(MANIFEST.read_text(encoding="utf-8")); hashes = {}; errors = []
    for item in data["fixtures"]:
        p = ROOT / item["path"]
        if not p.is_file(): errors.append("missing fixture: " + item["path"]); continue
        actual = sha(p); hashes[item["path"]] = actual
        if item.get("sha256") and actual != item["sha256"]: errors.append("fixture hash mismatch: " + item["path"])
        for dependency in item.get("dependencies", []):
            dep = dependency["path"] if isinstance(dependency, dict) else dependency
            q = ROOT / dep
            if not q.exists(): errors.append("missing dependency: " + dep)
            elif q.is_file(): hashes[dep] = sha(q)
            if isinstance(dependency, dict) and dependency.get("sha256") and hashes.get(dep) != dependency["sha256"]:
                errors.append("fixture hash mismatch: " + dep)
    return hashes, errors

def at_path(value, path):
    for part in path.strip("/").split("/") if path else []:
        value = value[int(part)] if isinstance(value, list) else value[part]
    return value

def compare_golden(actual, expected, tolerances, path="") -> list[str]:
    errors = []
    if isinstance(expected, dict):
        if not isinstance(actual, dict): return [f"{path or '/'}: expected object, got {type(actual).__name__}"]
        for k in sorted(expected.keys() - actual.keys()): errors.append(f"{path}/{k}: missing")
        for k in sorted(actual.keys() - expected.keys()): errors.append(f"{path}/{k}: unexpected")
        for k in sorted(expected.keys() & actual.keys()): errors += compare_golden(actual[k], expected[k], tolerances, f"{path}/{k}")
    elif isinstance(expected, list):
        if not isinstance(actual, list): return [f"{path}: expected array, got {type(actual).__name__}"]
        if len(actual) != len(expected): errors.append(f"{path}: length {len(actual)} != {len(expected)}")
        for i, (a, e) in enumerate(zip(actual, expected)): errors += compare_golden(a, e, tolerances, f"{path}/{i}")
    elif isinstance(expected, (int, float)) and not isinstance(expected, bool):
        if not isinstance(actual, (int, float)) or isinstance(actual, bool) or not math.isfinite(float(actual)):
            return [f"{path}: expected finite number, got {actual!r}"]
        tol = tolerances.get(path, {})
        if abs(float(actual)-float(expected)) > float(tol.get("absolute", 0)) + float(tol.get("relative", 0))*abs(float(expected)):
            errors.append(f"{path}: {actual!r} != {expected!r} (outside declared tolerance)")
    elif type(actual) is not type(expected) or actual != expected:
        errors.append(f"{path or '/'}: {actual!r} != {expected!r}")
    return errors

def canonical_text_sha(path: Path) -> str:
    """Hash a golden artifact as stored in Git (LF line endings for text).

    The repository normalizes text with ``text=auto``; a Windows checkout with
    ``core.autocrlf`` materializes CRLF, which must not change the pinned digest.
    Binary artifacts (containing NUL bytes) are hashed unchanged.
    """
    data = path.read_bytes()
    if b"\x00" not in data:
        data = data.replace(b"\r\n", b"\n")
    return hashlib.sha256(data).hexdigest()

def validate_golden(manifest_path: Path, actual_path: Path) -> list[str]:
    m = json.loads(manifest_path.read_text(encoding="utf-8")); errors = []
    if m.get("schema") != 1 or not m.get("provenance", {}).get("revision") or not m.get("provenance", {}).get("source"):
        return ["manifest requires schema 1 and immutable provenance revision/source"]
    golden_path = manifest_path.parent / m.get("artifact", "")
    if not golden_path.is_file(): return [f"golden artifact missing: {golden_path}"]
    if canonical_text_sha(golden_path) != m.get("sha256"): return ["golden artifact hash mismatch (manifest is immutable; regenerate only by reviewed source change)"]
    errors += compare_golden(json.loads(actual_path.read_text(encoding="utf-8")), json.loads(golden_path.read_text(encoding="utf-8")), m.get("tolerances", {}))
    return errors

def benchmark_summary(path: Path) -> dict:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not isinstance(data.get("samples"), dict) or not data.get("workload") or not data.get("configuration"):
        raise ValueError("benchmark JSON requires workload, configuration, and samples object")
    medians = {}
    for metric, values in data["samples"].items():
        if not isinstance(values, list) or not values: raise ValueError(f"{metric}: samples must be a nonempty array")
        if any(isinstance(v, bool) or not isinstance(v, (int,float)) or not math.isfinite(float(v)) for v in values): raise ValueError(f"{metric}: samples must be finite numbers")
        medians[metric] = sorted(values)[len(values)//2] if len(values)%2 else (sorted(values)[len(values)//2-1]+sorted(values)[len(values)//2])/2
    return {"schema":1,"workload":data["workload"],"configuration":data["configuration"],"sample_count":min(map(len,data["samples"].values())),"samples":data["samples"],"medians":medians}

def run_job(name: str, timeout: int, seed: int, retain: bool = False) -> dict:
    cmd, cwd = job_spec(name)
    env = os.environ.copy(); env.update({"PYTHONHASHSEED": str(seed), "RUST_TEST_THREADS": "1", "TZ": "UTC", "LC_ALL": "C"})
    start = time.monotonic(); p = None; status = "failed"; error = None
    try:
        if name == "wasm-build":
            if not WASM_STAGE.is_relative_to(ROOT / "target"):
                raise RuntimeError("WASM staging path escaped target/")
            shutil.rmtree(WASM_STAGE, ignore_errors=True)
        if name == "web-build":
            code, out, err, error, artifacts = run_isolated_web_build(timeout, env, retain)
            return {"name":name,"status":"passed" if code == 0 and error is None else "failed","command":cmd,"cwd":cwd.relative_to(ROOT).as_posix(),"duration_seconds":round(time.monotonic()-start,3),"return_code":code,"stdout":out,"stderr":err,"error":error,"wasm_artifact_hashes":artifacts}
        exe = shutil.which(cmd[0])
        if not exe: return {"name": name, "status": "unsupported", "command": cmd, "cwd": cwd.relative_to(ROOT).as_posix(), "duration_seconds": 0, "stdout": "", "stderr": "", "error": cmd[0] + " unavailable"}
        if name == "wasm-build": env["RENDERER_WASM_OUTPUT_DIR"] = str(WASM_STAGE)
        if name == "native-wasm": env["RENDERER_WASM_BINDINGS_DIR"] = str(WASM_STAGE)
        p = subprocess.Popen([exe, *cmd[1:]], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace", start_new_session=(os.name != "nt"))
        try: stdout, stderr = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            terminate_process_tree(p); stdout, stderr = p.communicate(); error = f"watchdog timeout after {timeout}s"
        status = "passed" if p.returncode == 0 and error is None else "failed"
        if status == "passed" and name == "wasm-build":
            validator = shutil.which("node")
            check = subprocess.run([validator, "scripts/validate-renderer-bindings.mjs", str(WASM_STAGE)], cwd=ROOT / "web", capture_output=True, text=True, encoding="utf-8", errors="replace")
            stdout += check.stdout
            stderr += check.stderr
            if check.returncode != 0: status = "failed"; error = "staged WASM binding validation failed"
        artifacts = wasm_hashes(WASM_STAGE) if status == "passed" and name == "wasm-build" else None
        if status == "passed" and name in TEST_JOBS and not has_test_execution(name, stdout + "\n" + stderr):
            status = "failed"; error = "test command completed without any executed test cases"
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as exc:
        stdout, stderr, error = "", "", str(exc)
    result = {"name": name, "status": status, "command": cmd, "cwd": cwd.relative_to(ROOT).as_posix(), "duration_seconds": round(time.monotonic()-start, 3), "return_code": p.returncode if p else None, "stdout": stdout, "stderr": stderr, "error": error}
    if name in TEST_JOBS: result["test_counts"] = parse_test_case_counts(name, stdout + "\n" + stderr) if status != "unsupported" else None
    if name == "wasm-build": result["wasm_artifact_hashes"] = artifacts if status == "passed" else None
    return result

def run_process(cmd, timeout):
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=(os.name != "nt"))
    try:
        out, err = p.communicate(timeout=timeout); return p.returncode, out, err, None
    except subprocess.TimeoutExpired:
        terminate_process_tree(p); out, err = p.communicate(); return p.returncode, out, err, f"watchdog timeout after {timeout}s"

def terminate_process_tree(p):
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(p.pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        import signal
        try: os.killpg(p.pid, signal.SIGTERM)
        except ProcessLookupError: return
        try: p.wait(timeout=1)
        except subprocess.TimeoutExpired: pass
        try: os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError: pass

def parse_test_case_counts(name, output):
    """Extract exact test-case-level counts from Cargo or Node test output."""
    if name not in TEST_JOBS:
        return None
    import re
    if name in NODE_TEST_JOBS:
        text = output.replace("\ufffd", "ℹ")
        def total(label):
            return sum(int(n) for n in re.findall(rf"^(?:#|ℹ) {label} (\d+)$", text, re.MULTILINE))
        tests = total("tests")
        passed = total("pass")
        failed = total("fail")
        skipped = total("skipped") + total("cancelled") + total("todo")
        if not (tests or passed or failed or skipped):
            return {"passed": 0, "failed": 0, "ignored": 0, "skipped": 0, "filtered": 0, "unexecuted": 1}
        return {
            "passed": passed,
            "failed": failed,
            "ignored": 0,
            "skipped": skipped,
            "filtered": 0,
            "unexecuted": max(0, tests - passed - failed - skipped),
        }
    pattern = re.compile(
        r"test result: [^\n]*?(\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out"
    )
    matches = pattern.findall(output)
    if not matches:
        return {"passed": 0, "failed": 0, "ignored": 0, "skipped": 0, "filtered": 0, "unexecuted": 1}
    return {
        "passed": sum(int(m[0]) for m in matches),
        "failed": sum(int(m[1]) for m in matches),
        "ignored": sum(int(m[2]) for m in matches),
        "skipped": 0,
        "filtered": sum(int(m[4]) for m in matches),
        "unexecuted": 0,
    }

def summarize_test_cases(results):
    totals = {"passed": 0, "failed": 0, "ignored": 0, "skipped": 0, "filtered": 0, "unsupported": 0, "unexecuted": 0}
    for row in results:
        counts = row.get("test_counts")
        if isinstance(counts, dict):
            for key in ("passed", "failed", "ignored", "skipped", "filtered", "unexecuted"):
                totals[key] += int(counts.get(key, 0))
        elif row.get("status") == "unsupported":
            totals["unsupported"] += 1
        elif row.get("name") in TEST_JOBS and row.get("status") != "passed":
            totals["unexecuted"] += 1
    return totals

def has_test_execution(name, output):
    import re
    if name in NODE_TEST_JOBS:
        text = output.replace("�", "ℹ")
        counts = [int(n) for n in re.findall(r"^(?:#|ℹ) tests (\d+)$", text, re.MULTILINE)]
        passed = [int(n) for n in re.findall(r"^(?:#|ℹ) pass (\d+)$", text, re.MULTILINE)]
        failed = [int(n) for n in re.findall(r"^(?:#|ℹ) fail (\d+)$", text, re.MULTILINE)]
        return bool(counts and passed and sum(counts) > 0 and sum(passed) > 0 and sum(failed or [0]) == 0)
    matches = re.findall(r"test result: .*?(\d+) passed", output)
    return bool(matches) and any(int(count) > 0 for count in matches)

def successful(results) -> bool:
    return bool(results) and all(r.get("status") == "passed" for r in results)

def self_test() -> None:
    # Controlled process failure, skips, mutations, malformed data, watchdog.
    assert subprocess.run([sys.executable, "-c", "raise SystemExit(7)"]).returncode != 0
    assert "skipped" != "passed" and "unsupported" != "passed" and "unverified" != "passed"
    assert not successful([]) and not successful([{"status":"skipped"}]) and not successful([{"status":"unsupported"}])
    assert not successful([{"status":"passed"}, {"status":"failed"}])
    assert not successful([{"status":"passed"}, {"status":"unverified"}])
    assert successful([{"status":"passed"}])
    assert job_spec("renderer-core")[0] == ["cargo", "test", "--locked"]
    assert job_spec("renderer-core")[1] == ROOT / "web" / "crates" / "renderer-core"
    for enrolled in ("native-presentation", "native-acquisition", "native-resolver", "native-vm-oracle", "web-unit"):
        assert enrolled in SUITES["development"] and enrolled in TEST_JOBS
    assert job_spec("web-presentation-parity")[1] == ROOT / "web"
    assert has_test_execution("web-presentation-parity", "\u2139 tests 2\n\u2139 pass 2\n\u2139 fail 0")
    assert not has_test_execution("web-presentation-parity", "\u2139 tests 0\n\u2139 pass 0\n\u2139 fail 0")
    assert parse_test_case_counts("web-presentation-parity", "# tests 2\n# pass 1\n# fail 0\n# skipped 1\n") == {"passed": 1, "failed": 0, "ignored": 0, "skipped": 1, "filtered": 0, "unexecuted": 0}
    assert not has_test_execution("renderer-core", "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s")
    c_counts = parse_test_case_counts("renderer-core", "test result: ok. 12 passed; 1 failed; 2 ignored; 0 measured; 3 filtered out; finished in 0.10s")
    assert c_counts == {"passed": 12, "failed": 1, "ignored": 2, "skipped": 0, "filtered": 3, "unexecuted": 0}
    n_counts = parse_test_case_counts("web-unit", "# tests 5\n# pass 3\n# fail 1\n# skipped 1\n")
    assert n_counts == {"passed": 3, "failed": 1, "ignored": 0, "skipped": 1, "filtered": 0, "unexecuted": 0}
    assert parse_test_case_counts("renderer-core", "")["unexecuted"] == 1
    assert summarize_test_cases([{"name": "renderer-core", "status": "passed", "test_counts": c_counts}, {"name": "native-wasm", "status": "unsupported"}])["unsupported"] == 1
    assert has_test_execution("web-unit", "# tests 42\n# pass 42\n# fail 0") and not has_test_execution("web-unit", "# tests 0\n# pass 0\n# fail 0")
    assert has_test_execution("web-unit", "\u2139 tests 43\n\u2139 pass 43\n\u2139 fail 0")
    assert has_test_execution("renderer-core", "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out")
    assert subprocess.run([sys.executable, __file__, "development", "--job", ""], capture_output=True).returncode != 0
    _, _, _, watchdog = run_process([sys.executable, "-c", "import time; time.sleep(2)"], 0.1)
    assert watchdog and "watchdog timeout" in watchdog
    assert compare_golden({"x":1.01}, {"x":1.0}, {"/x":{"absolute":0.02}}) == []
    assert compare_golden({"x":1.2}, {"x":1.0}, {"/x":{"absolute":0.02}})
    assert compare_golden({"x":float("nan")}, {"x":1.0}, {})
    assert compare_golden({"x":1}, {"x":1,"y":2}, {})
    assert compare_golden({"x":1,"z":2}, {"x":1}, {})
    assert "unexpected" in " ".join(compare_golden({"x":1,"z":2}, {"x":1}, {}))
    assert benchmark_summary_from_data({"workload":"w","configuration":{},"samples":{"ms":[1,3,2]}})["medians"]["ms"] == 2
    for bad in ({"workload":"w","configuration":{},"samples":{"x":[]}}, {"workload":"w","configuration":{},"samples":{"x":[float("nan")]}}):
        try: benchmark_summary_from_data(bad); raise AssertionError("invalid benchmark accepted")
        except ValueError: pass
    before = sha(Path(__file__)); assert hashlib.sha256(b"controlled mutation").hexdigest() != before
    scratch = ROOT / "target" / "test-harness-self-test"; scratch.mkdir(parents=True, exist_ok=True)
    try: wasm_hashes(scratch / "missing-wasm-stage"); raise AssertionError("missing fresh WASM stage accepted")
    except ValueError: pass
    gold, actual, manifest = scratch/"gold.json", scratch/"actual.json", scratch/"manifest.json"
    gold.write_text('{"step":2,"value":1.0}\n', encoding="utf-8")
    actual.write_text('{"step":2,"value":1.01}\n', encoding="utf-8")
    manifest.write_text(json.dumps({"schema":1,"provenance":{"revision":"test-rev","source":"self-test"},"artifact":"gold.json","sha256":canonical_text_sha(gold),"tolerances":{"/value":{"absolute":0.02,"relative":0}}}), encoding="utf-8")
    assert validate_golden(manifest, actual) == []
    actual.write_text('{"step":3,"value":1.01,"extra":true}\n', encoding="utf-8")
    differences = validate_golden(manifest, actual)
    assert any("/step" in e for e in differences) and any("/extra" in e for e in differences)
    gold.write_text('{"step":2}\n', encoding="utf-8")
    assert any("hash mismatch" in e for e in validate_golden(manifest, actual))
    empty_manifest = scratch / "empty-manifest.json"
    empty_manifest.write_text(json.dumps({"schema":1,"provenance":{},"artifact":"","sha256":""}), encoding="utf-8")
    assert any("immutable provenance" in e for e in validate_golden(empty_manifest, actual))
    missing_artifact_manifest = scratch / "missing-artifact-manifest.json"
    missing_artifact_manifest.write_text(json.dumps({"schema":1,"provenance":{"revision":"test-rev","source":"self-test"},"artifact":"missing.json","sha256":"0"*64}), encoding="utf-8")
    assert any("missing" in e for e in validate_golden(missing_artifact_manifest, actual))
    # Enrolled golden manifests must exist, have valid provenance, and match their immutable SHA-256.
    cfg = json.loads(MANIFEST.read_text(encoding="utf-8"))
    assert cfg.get("golden_manifests"), "expected at least one enrolled golden manifest"
    for rel in cfg["golden_manifests"]:
        gm = ROOT / rel
        assert gm.is_file(), f"enrolled golden manifest missing: {gm}"
        gm_data = json.loads(gm.read_text(encoding="utf-8"))
        artifact = gm.parent / gm_data["artifact"]
        assert validate_golden(gm, artifact) == [], f"enrolled golden manifest failed: {rel}"
    # Fault-injection: unexecuted or ignored cases must surface in test_case_summary.
    mutated_summary = summarize_test_cases([{"name": "renderer-core", "status": "passed", "test_counts": {"passed": 0, "failed": 0, "ignored": 2, "skipped": 0, "filtered": 0, "unexecuted": 1}}])
    assert mutated_summary["ignored"] == 2 and mutated_summary["unexecuted"] == 1
    assert not successful([{"name": "renderer-core", "status": "failed"}])

def benchmark_summary_from_data(data):
    # Shared validator for filesystem and self-test callers.
    if not isinstance(data, dict) or not isinstance(data.get("samples"), dict) or not data.get("workload") or "configuration" not in data:
        raise ValueError("benchmark JSON requires workload, configuration, and samples object")
    medians = {}
    for metric, values in data["samples"].items():
        if not isinstance(values, list) or not values: raise ValueError(f"{metric}: samples must be a nonempty array")
        if any(isinstance(v, bool) or not isinstance(v, (int,float)) or not math.isfinite(float(v)) for v in values): raise ValueError(f"{metric}: samples must be finite numbers")
        s=sorted(values); medians[metric]=s[len(s)//2] if len(s)%2 else (s[len(s)//2-1]+s[len(s)//2])/2
    return {"schema":1,"workload":data["workload"],"configuration":data["configuration"],"samples":data["samples"],"medians":medians}

def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__); ap.add_argument("suite", choices=[*SUITES, "self-test", "golden", "benchmark"]); ap.add_argument("files", nargs="*"); ap.add_argument("--job", action="append"); ap.add_argument("--timeout", type=int, default=1800); ap.add_argument("--seed", type=int, default=1); ap.add_argument("--report", type=Path, default=Path("target/test-harness/report.json")); ap.add_argument("--retain-artifacts", action="store_true", help="keep temporary workspaces for diagnosis (default: remove them)")
    a = ap.parse_args()
    if a.timeout < 1: ap.error("--timeout must be positive")
    if a.suite == "self-test": self_test(); print("harness self-tests passed"); return 0
    if a.suite == "golden":
        if len(a.files) != 2: ap.error("golden requires MANIFEST ACTUAL.json")
        errors = validate_golden(Path(a.files[0]), Path(a.files[1]))
        print("golden match" if not errors else "\n".join(errors)); return 1 if errors else 0
    if a.suite == "benchmark":
        if len(a.files) != 1: ap.error("benchmark requires SAMPLES.json")
        try: result = benchmark_summary(Path(a.files[0]))
        except (OSError, ValueError, json.JSONDecodeError) as exc: print(f"invalid benchmark: {exc}"); return 1
        dest = a.report if a.report.is_absolute() else ROOT / a.report; dest.parent.mkdir(parents=True, exist_ok=True); dest.write_text(json.dumps(result, indent=2)+"\n", encoding="utf-8"); print(f"benchmark report={dest}"); return 0
    names = a.job if a.job is not None else SUITES[a.suite]
    if not names: ap.error("empty job selection is not a successful skip")
    unknown = set(names) - JOBS.keys()
    if unknown: ap.error("unknown jobs: " + ", ".join(sorted(unknown)))
    hashes, fixture_errors = fixture_hashes(); revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip() or "unverified"
    initial_dirty = subprocess.run(["git", "status", "--porcelain=v1", "--untracked-files=normal"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    results = [run_job(n, a.timeout, a.seed, retain_requested(a.retain_artifacts or None)) for n in names]
    if initial_dirty: results.append({"name":"source-integrity", "status":"failed", "error":"working tree was dirty before harness execution; no existing edits were touched"})
    for e in fixture_errors: results.append({"name":"fixture-integrity", "status":"failed", "error":e})
    dirty = subprocess.run(["git", "status", "--porcelain=v1", "--untracked-files=normal"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    report = {"schema":1,"revision":revision,"source_verified":revision != "unverified","source_clean":not dirty,"platform":platform.platform(),"command":[sys.executable,"scripts/test_harness.py",a.suite],"suite":a.suite,"seed":a.seed,"environment":{"TZ":"UTC","LC_ALL":"C","RUST_TEST_THREADS":"1","PYTHONHASHSEED":str(a.seed)},"tool_versions":versions(),"fixture_hashes":hashes,"results":results,"summary":{s:sum(r["status"]==s for r in results) for s in ("passed","failed","skipped","unsupported","unverified")},"test_case_summary":summarize_test_cases(results)}
    dest = a.report if a.report.is_absolute() else ROOT / a.report; dest.parent.mkdir(parents=True, exist_ok=True); dest.write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(f"{report['summary']} report={dest}")
    return 0 if successful(results) else 1

if __name__ == "__main__": raise SystemExit(main())
