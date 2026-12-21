"""Validate private, exact-source local release harness reports."""
import argparse
import json
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision", help="exact 40-character source commit")
    parser.add_argument("reports", nargs="+", type=Path)
    args = parser.parse_args()
    if len(args.revision) != 40 or any(c not in "0123456789abcdef" for c in args.revision):
        parser.error("revision must be a lowercase full Git SHA")
    platforms = set()
    fixture_hashes = None
    for report_path in args.reports:
        try:
            report = json.loads(report_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            parser.error(f"cannot read {report_path}: {exc}")
        if report.get("schema") != 1 or report.get("suite") != "release":
            parser.error(f"{report_path}: expected schema 1 release report")
        if report.get("revision") != args.revision or not report.get("source_verified") or not report.get("source_clean"):
            parser.error(f"{report_path}: source must be clean and match {args.revision}")
        if not report.get("platform") or not report.get("fixture_hashes"):
            parser.error(f"{report_path}: platform and fixture hashes are required")
        if not report.get("results") or any(row.get("status") != "passed" for row in report["results"]):
            parser.error(f"{report_path}: every result must be passed; skipped/unverified blocks certification")
        required = {"native-full", "renderer-core", "wasm-build", "web-unit", "web-check", "resources", "web-build", "real-chart", "scoring-benchmark", "native-wasm"}
        seen = {row.get("name") for row in report["results"]}
        if not required <= seen:
            parser.error(f"{report_path}: missing required jobs: {', '.join(sorted(required - seen))}")
        if fixture_hashes is not None and fixture_hashes != report["fixture_hashes"]:
            parser.error(f"{report_path}: fixture hashes differ across platforms")
        fixture_hashes = report["fixture_hashes"]
        platforms.add(report["platform"].split("-")[0].lower())
    if not {"windows", "linux"} <= platforms:
        parser.error("release certification requires successful Windows and Linux reports")
    print(f"validated clean release reports for {args.revision} on Windows and Linux")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
