#!/usr/bin/env python3
"""Classify a CI trigger into Sono-Renderer validation tiers.

The policy is documented in docs/OPERATIONS.md ("CI trigger policy"). This
script is called by .github/workflows/ci.yml; its regression tests live in
scripts/test_classify_change.py.

Fail-open rule: whenever the changed range cannot be established with
certainty (missing, zero, malformed, unreachable or force-pushed base; empty
change set; git failure; unvalidated push base for a documentation-only range),
the result is the full CI plan.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

SHA_PATTERN = re.compile(r"^[0-9a-f]{40}$")
ZERO_SHA = "0" * 40
INTEGRATION_BRANCHES = ("dev", "main")
FULL_EVENTS = ("workflow_dispatch", "workflow_call")

# Category names. A changed path maps to exactly one category.
DOCS = "docs"                    # documentation that no build, test or package reads
LIGHT = "light"                  # read by a script or release flow; validation only, no compile
NATIVE = "native"                # native Rust/build/packaging/test input (default for unknown paths)
BROWSER = "browser"              # web application, browser build or browser test input
NATIVE_BROWSER = "native+browser"  # shared renderer-core sources compiled natively and to WASM
WORKFLOW = "workflow"            # CI definition or classifier itself: always full coverage

# Documentation-tree files read by scripts or packaging, so they are not docs-only.
LIGHT_EXACT = {
    "docs/CONFORMANCE.md",    # scripts/check-stable-release-readiness.mjs; packaged-guide smoke test
    "docs/TEST_COVERAGE.md",  # scripts/inventory_test_coverage.py
}
NATIVE_EXACT = {
    "docs/LINUX_DEPENDENCIES.txt",  # copied by scripts/build-linux.sh and scripts/package-windows.ps1
    # Read by scripts/check_vm_matrix.py and the VM test-report generator, and it records
    # the reference-VM evidence the native tests are checked against: needs the native tier.
    "docs/vm-conformance-matrix.json",
}
WEB_NATIVE_EXACT = {
    "web/Cargo.toml",  # renderer-core workspace; native linux job runs its tests
    "web/Cargo.lock",
}
WEB_NATIVE_PREFIXES = (
    "web/dist/",             # embedded by src/admin.rs
    "web/static/nse/",       # read by src/formats.rs tests and the native NSE checks
    "web/static/presentation/",  # embedded by src/presentation_assets.rs
)
WORKFLOW_EXACT = {
    "scripts/classify_change.py",
    "scripts/test_classify_change.py",
    "scripts/check_doc_links.py",
    "scripts/test_check_doc_links.py",
}
DOC_ROOT_FILES = {"README.md", "CONTRIBUTING.md", "AGENTS.md"}
DOC_SUFFIXES = (".md", ".json", ".csv")


def _document(status: str) -> str:
    """Documentation additions and modifications are docs-only; deletions may break readers."""
    if status == "D":
        return LIGHT
    if status in ("A", "M"):
        return DOCS
    return NATIVE


def classify_path(path: str, status: str = "M") -> str:
    """Return the validation category for one changed path (status from git --name-status)."""
    if path.startswith(".github/") or path in WORKFLOW_EXACT:
        return WORKFLOW
    if path.startswith("web/crates/renderer-core/") or path.startswith("web/crates/renderer-wasm/"):
        return NATIVE_BROWSER
    if path in WEB_NATIVE_EXACT or path.startswith(WEB_NATIVE_PREFIXES):
        # Web-tree inputs that the native build or native tests also read: embedded with
        # include_bytes!/include_str! (src/admin.rs, src/presentation_assets.rs), read at test
        # time (src/formats.rs), or workspace manifests of the native renderer-core crate.
        return NATIVE_BROWSER
    if path.startswith("web/docs/licenses/"):
        # web/scripts/prepare-ffmpeg.mjs copies GPL-2.0.txt into the browser build.
        return BROWSER
    if path.startswith("web/docs/") and path.endswith(".md"):
        return _document(status)
    if path.startswith("web/"):
        return BROWSER
    if path in DOC_ROOT_FILES or (path.startswith(".agents/") and path.endswith(".md")):
        return _document(status)
    if path in NATIVE_EXACT:
        return NATIVE
    if path in LIGHT_EXACT:
        return LIGHT
    if path.startswith("docs/") and path.endswith(DOC_SUFFIXES):
        return _document(status)
    if path.startswith("release-notes/") and path.endswith(".md"):
        # Read by release.yml at tag and publication time only; release always verifies fully.
        return LIGHT
    return NATIVE


@dataclass(frozen=True)
class Plan:
    full: bool
    docs_only: bool
    native: bool
    browser: bool
    workflow: bool
    integration: bool
    fast: bool
    reason: str
    categories: tuple[tuple[str, str], ...]

    def outputs(self) -> dict[str, str]:
        return {
            "docs-only": _bool(self.docs_only),
            "native": _bool(self.native),
            "browser": _bool(self.browser),
            "workflow": _bool(self.workflow),
            "integration": _bool(self.integration),
            "fast": _bool(self.fast),
            "full": _bool(self.full),
            "reason": self.reason.replace("\n", " "),
        }


def _bool(value: bool) -> str:
    return "true" if value else "false"


def _full(reason: str, categories: tuple[tuple[str, str], ...] = ()) -> Plan:
    return Plan(
        full=True,
        docs_only=False,
        native=True,
        browser=True,
        workflow=True,
        integration=True,
        fast=True,
        reason=reason,
        categories=categories,
    )


def plan(
    event_name: str,
    *,
    ref: str,
    base_ref: str,
    changes: list[tuple[str, str]] | None,
    full_requested: bool = False,
    base_validated: bool = False,
    fail_reason: str | None = None,
) -> Plan:
    """Compute the tier plan from a list of (status, path) changes.

    `changes` is None when the range could not be established; `fail_reason`
    explains why. `base_validated` says the push base commit has a successful
    ci.yml run, which is required before a documentation-only push may run the
    lightweight tier.
    """
    if full_requested or event_name in FULL_EVENTS:
        return _full(f"full CI: {event_name or 'requested'}")
    if fail_reason:
        return _full(f"full CI (fail-open): {fail_reason}")
    if not changes:
        return _full("full CI (fail-open): changed-path set is empty or unknown")

    categories = tuple((path, classify_path(path, status)) for status, path in changes)
    categories = tuple(sorted(categories))
    category_set = {category for _, category in categories}

    docs_only = category_set <= {DOCS}
    if docs_only and event_name == "push" and not base_validated:
        return _full(
            "full CI (fail-open): push base has no successful ci.yml run, so a "
            "documentation-only range cannot be trusted",
            categories,
        )

    workflow = WORKFLOW in category_set
    build_relevant = bool(category_set & {NATIVE, NATIVE_BROWSER, BROWSER}) or workflow
    if event_name == "push":
        integration_branch = ref in tuple(f"refs/heads/{branch}" for branch in INTEGRATION_BRANCHES)
    elif event_name == "pull_request":
        integration_branch = base_ref in INTEGRATION_BRANCHES
    else:
        integration_branch = False

    native = workflow or bool(category_set & {NATIVE, NATIVE_BROWSER})
    browser = workflow or bool(category_set & {BROWSER, NATIVE_BROWSER})
    integration = workflow or (integration_branch and build_relevant)
    fast = bool(category_set & {LIGHT, NATIVE, BROWSER, NATIVE_BROWSER, WORKFLOW})

    if docs_only:
        reason = "documentation-only range: lightweight validation"
    elif category_set <= {LIGHT, DOCS}:
        reason = "documentation with script or release readers: validation only"
    else:
        reason = "implementation, build, test, packaging or workflow change"
    return Plan(
        full=False,
        docs_only=docs_only,
        native=native,
        browser=browser,
        workflow=workflow,
        integration=integration,
        fast=fast,
        reason=reason,
        categories=categories,
    )


def _valid_sha(value: str) -> bool:
    return bool(SHA_PATTERN.match(value)) and value != ZERO_SHA


def _commit_exists(repo: Path, sha: str) -> bool:
    result = subprocess.run(
        ["git", "-C", str(repo), "cat-file", "-e", f"{sha}^{{commit}}"],
        capture_output=True,
    )
    return result.returncode == 0


def git_changes(repo: Path, base: str, head: str, *, three_dot: bool) -> list[tuple[str, str]]:
    """Return (status, path) pairs for the range. Renames are split so both paths are seen."""
    spec = f"{base}...{head}" if three_dot else f"{base} {head}"
    args = ["git", "-C", str(repo), "diff", "-z", "--no-renames", "--name-status", *spec.split()]
    result = subprocess.run(args, capture_output=True, check=True)
    tokens = result.stdout.decode("utf-8", errors="strict").split("\0")
    changes: list[tuple[str, str]] = []
    index = 0
    while index + 1 < len(tokens):
        status = tokens[index][:1]
        path = tokens[index + 1]
        if path:
            changes.append((status, path))
        index += 2
    return changes


def resolve_plan(args: argparse.Namespace) -> Plan:
    event = args.event_name
    if event in FULL_EVENTS or args.full:
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None, full_requested=True)
    if event not in ("push", "pull_request"):
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None,
                    fail_reason=f"unsupported event '{event}'")
    base, head = args.range_base or "", args.range_head or ""
    if not _valid_sha(base):
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None,
                    fail_reason="range base is missing, zero or malformed (new branch or unknown base)")
    if not _valid_sha(head):
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None,
                    fail_reason="range head is missing or malformed")
    repo = Path(args.repo)
    if not _commit_exists(repo, base) or not _commit_exists(repo, head):
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None,
                    fail_reason="range base or head is unreachable (force-push or shallow checkout)")
    try:
        changes = git_changes(repo, base, head, three_dot=event == "pull_request")
    except (subprocess.CalledProcessError, UnicodeDecodeError) as error:
        return plan(event, ref=args.ref, base_ref=args.base_ref, changes=None,
                    fail_reason=f"git diff failed ({type(error).__name__})")
    return plan(
        event,
        ref=args.ref,
        base_ref=args.base_ref,
        changes=changes,
        base_validated=args.base_validated == "true",
    )


def write_outputs(result: Plan, output_path: str | None) -> None:
    lines = [f"{key}={value}" for key, value in result.outputs().items()]
    if output_path:
        with open(output_path, "a", encoding="utf-8", newline="\n") as handle:
            handle.write("\n".join(lines) + "\n")
    else:
        print("\n".join(lines))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--event-name", required=True)
    parser.add_argument("--ref", default="")
    parser.add_argument("--base-ref", default="")
    parser.add_argument("--range-base", default="", help="push: github.event.before; pull_request: base sha")
    parser.add_argument("--range-head", default="", help="push: github.sha; pull_request: head sha")
    parser.add_argument("--base-validated", default="false", choices=("true", "false"))
    parser.add_argument("--full", action="store_true", help="force full CI (manual or release callers)")
    parser.add_argument("--repo", default=".", help="repository checkout used for git diff")
    parser.add_argument("--github-output", default=None, help="append key=value lines to this file")
    parser.add_argument("--json", action="store_true", help="print the classification table as JSON")
    args = parser.parse_args(argv)

    result = resolve_plan(args)
    write_outputs(result, args.github_output)
    summary = {"reason": result.reason, "outputs": result.outputs(), "paths": dict(result.categories)}
    if args.json:
        print(json.dumps(summary, indent=2, sort_keys=True))
    else:
        print(f"classification: {result.reason}", file=sys.stderr)
        for path, category in result.categories:
            print(f"  {category:16} {path}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
