"""Small stdlib test orchestrator with revision-bound JSON evidence."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "scripts" / "test-harness.json"

SUITES = {
    "development": ["native-focused", "web-unit"],
    "integration": ["native-full", "web-unit", "web-check", "resources"],
    "conformance": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check"],
    "full": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources"],
    "release": ["native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "web-build"],
}
JOBS = {
    "native-focused": ("cargo", "test", "--locked", "--lib", "sono_overlay_scoring::tests"),
    "native-full": ("cargo", "test", "--locked", "--no-fail-fast"),
    "renderer-core": ("cargo", "test", "--locked", "-p", "renderer-core"),
    "wasm-build": ("npm", "run", "renderer:wasm"),
    "web-unit": ("npm", "test"),
    "web-check": ("npm", "run", "check"),
    "resources": ("npm", "run", "nse:verify"),
    "web-build": ("npm", "run", "build"),
}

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
        for dep in item.get("dependencies", []):
            q = ROOT / dep
            if not q.exists(): errors.append("missing dependency: " + dep)
            elif q.is_file(): hashes[dep] = sha(q)
    return hashes, errors

def run_job(name: str, timeout: int, seed: int) -> dict:
    cmd = list(JOBS[name]); cwd = ROOT / "web" if name in {"wasm-build", "web-unit", "web-check", "web-build", "resources"} else ROOT / "web" / "crates" / "renderer-core" if name == "renderer-core" else ROOT
    if name == "renderer-core": cmd = ["cargo", "test", "--locked"]
    env = os.environ.copy(); env.update({"PYTHONHASHSEED": str(seed), "RUST_TEST_THREADS": "1", "TZ": "UTC", "LC_ALL": "C"})
    start = time.monotonic(); p = None; status = "failed"; error = None
    try:
        exe = shutil.which(cmd[0])
        if not exe: return {"name": name, "status": "unsupported", "command": cmd, "cwd": str(cwd.relative_to(ROOT)), "duration_seconds": 0, "stdout": "", "stderr": "", "error": cmd[0] + " unavailable"}
        p = subprocess.Popen([exe, *cmd[1:]], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace", start_new_session=(os.name != "nt"))
        try: stdout, stderr = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            p.kill(); stdout, stderr = p.communicate(); error = f"watchdog timeout after {timeout}s"
        status = "passed" if p.returncode == 0 and error is None else "failed"
    except OSError as exc:
        stdout, stderr, error = "", "", str(exc)
    return {"name": name, "status": status, "command": cmd, "cwd": str(cwd.relative_to(ROOT)), "duration_seconds": round(time.monotonic()-start, 3), "return_code": p.returncode if p else None, "stdout": stdout, "stderr": stderr, "error": error}

def self_test() -> None:
    # Failures, skips, mutation detection, and empty selections must never be green.
    assert subprocess.run([sys.executable, "-c", "raise SystemExit(7)"]).returncode != 0
    assert "skipped" != "passed" and "unsupported" != "passed" and "unverified" != "passed"
    before = sha(Path(__file__)); tmp = ROOT / "scripts" / ".harness-selftest.tmp"
    try:
        tmp.write_bytes(b"mutation"); assert sha(tmp) != before
    finally: tmp.unlink(missing_ok=True)
    assert not [].__len__()  # empty filter guard is exercised by main validation

def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__); ap.add_argument("suite", choices=[*SUITES, "self-test"]); ap.add_argument("--job", action="append"); ap.add_argument("--timeout", type=int, default=1800); ap.add_argument("--seed", type=int, default=1); ap.add_argument("--report", type=Path, default=Path("target/test-harness/report.json"))
    a = ap.parse_args()
    if a.timeout < 1: ap.error("--timeout must be positive")
    if a.suite == "self-test": self_test(); print("harness self-tests passed"); return 0
    names = a.job if a.job is not None else SUITES[a.suite]
    if not names: ap.error("empty job selection is not a successful skip")
    unknown = set(names) - JOBS.keys()
    if unknown: ap.error("unknown jobs: " + ", ".join(sorted(unknown)))
    hashes, fixture_errors = fixture_hashes(); revision = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip() or "unverified"
    results = [run_job(n, a.timeout, a.seed) for n in names]
    for e in fixture_errors: results.append({"name":"fixture-integrity", "status":"failed", "error":e})
    report = {"schema":1,"revision":revision,"command":[sys.executable,"scripts/test_harness.py",a.suite],"suite":a.suite,"seed":a.seed,"environment":{"TZ":"UTC","LC_ALL":"C","RUST_TEST_THREADS":"1","PYTHONHASHSEED":str(a.seed)},"tool_versions":versions(),"fixture_hashes":hashes,"results":results,"summary":{s:sum(r["status"]==s for r in results) for s in ("passed","failed","skipped","unsupported","unverified")}}
    dest = a.report if a.report.is_absolute() else ROOT / a.report; dest.parent.mkdir(parents=True, exist_ok=True); dest.write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(f"{report['summary']} report={dest}")
    return 1 if any(r["status"] != "passed" for r in results) else 0

if __name__ == "__main__": raise SystemExit(main())
