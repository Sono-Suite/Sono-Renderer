#!/usr/bin/env python3
"""Regression tests for scripts/classify_change.py and the CI trigger wiring.

Run by the harness-validation job: python3 scripts/test_classify_change.py
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import classify_change as cc  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
CI = ROOT / ".github" / "workflows" / "ci.yml"
RELEASE = ROOT / ".github" / "workflows" / "release.yml"
SHA_A = "a" * 40
SHA_B = "b" * 40


def docs(*paths: str) -> list[tuple[str, str]]:
    return [("M", path) for path in paths]


class PathClassificationTests(unittest.TestCase):
    """The policy table. Each row is (path, status, expected category)."""

    CASES = [
        # Documentation that no build, test or package reads.
        ("docs/CAMPAIGN_TRACKER.md", "M", cc.DOCS),
        ("docs/CONTINUATION.md", "A", cc.DOCS),
        ("docs/PERFORMANCE_LEDGER.md", "M", cc.DOCS),
        ("docs/archive/dev-progress-before-maintenance.md", "M", cc.DOCS),
        ("docs/compatibility-matrix.json", "M", cc.DOCS),
        ("docs/HOLD_SFX_EVENTS_AFTER.csv", "M", cc.DOCS),
        ("README.md", "M", cc.DOCS),
        ("AGENTS.md", "M", cc.DOCS),
        (".agents/agents/rendering-parity.md", "M", cc.DOCS),
        ("web/docs/renderer-notes.md", "M", cc.DOCS),
        # Documentation read by scripts or packaging: validation only.
        ("docs/TEST_COVERAGE.md", "M", cc.LIGHT),
        ("docs/CONFORMANCE.md", "M", cc.LIGHT),
        ("release-notes/v1.2.0.md", "A", cc.LIGHT),
        ("docs/USAGE.md", "D", cc.LIGHT),  # deleted docs may break packaging readers
        # Build, package and test inputs that look like documentation.
        ("docs/LINUX_DEPENDENCIES.txt", "M", cc.NATIVE),
        ("docs/vm-conformance-matrix.json", "M", cc.NATIVE),  # read by the VM matrix checker
        ("docs/vm-conformance-matrix.json", "A", cc.NATIVE),
        ("web/docs/licenses/GPL-2.0.txt", "M", cc.BROWSER),
        ("LICENSE", "M", cc.NATIVE),
        ("ASSET_LICENSES.md", "M", cc.NATIVE),
        ("LICENSE-EXCEPTIONS.md", "M", cc.NATIVE),
        ("PROSEKA_FAITHFUL_ASSET_TERMS.md", "M", cc.NATIVE),
        ("docs/diagram.svg", "M", cc.NATIVE),
        ("artifacts/conformance/watch-abs.json", "M", cc.NATIVE),
        ("assets/presentation-pack.json", "M", cc.NATIVE),
        # Implementation, runtime, browser and workflow changes.
        ("src/runtime.rs", "M", cc.NATIVE),
        ("tests/reference_vm_oracle.rs", "M", cc.NATIVE),
        ("tests/reference_vm/oracle_core.rs", "M", cc.NATIVE),
        ("scripts/build-linux.sh", "M", cc.NATIVE),
        ("Cargo.lock", "M", cc.NATIVE),
        ("web/static/renderer-wasm/renderer.wasm", "M", cc.BROWSER),
        ("web/src/lib/renderer/api-contract.ts", "M", cc.BROWSER),
        ("web/crates/renderer-core/src/lib.rs", "M", cc.NATIVE_BROWSER),
        ("web/crates/renderer-wasm/src/lib.rs", "M", cc.NATIVE_BROWSER),
        # Web-tree inputs compiled or read by the native build: must not be browser-only.
        ("web/dist/admin.js", "M", cc.NATIVE_BROWSER),
        ("web/static/presentation/manifest.json", "M", cc.NATIVE_BROWSER),
        ("web/static/presentation/next-sekai-ui-pack-70b82a9900b2.zip", "M", cc.NATIVE_BROWSER),
        ("web/static/nse/next-sekai-skin.scp", "M", cc.NATIVE_BROWSER),
        ("web/Cargo.toml", "M", cc.NATIVE_BROWSER),
        ("web/Cargo.lock", "M", cc.NATIVE_BROWSER),
        # Browser-only web inputs stay browser-only.
        ("web/static/renderer-wasm/renderer.wasm", "M", cc.BROWSER),
        ("web/package-lock.json", "M", cc.BROWSER),
        (".github/workflows/ci.yml", "M", cc.WORKFLOW),
        (".github/actions/setup/action.yml", "M", cc.WORKFLOW),
        ("scripts/classify_change.py", "M", cc.WORKFLOW),
        ("scripts/test_classify_change.py", "M", cc.WORKFLOW),
        ("scripts/check_doc_links.py", "M", cc.WORKFLOW),
    ]

    def test_policy_table(self) -> None:
        for path, status, expected in self.CASES:
            with self.subTest(path=path, status=status):
                self.assertEqual(cc.classify_path(path, status), expected)


class PlanTests(unittest.TestCase):
    def plan(self, event: str, paths: list[tuple[str, str]] | None, **kwargs):
        defaults = {"ref": "refs/heads/feature/x", "base_ref": "", "changes": paths}
        defaults.update(kwargs)
        return cc.plan(event, **defaults)

    def test_docs_only_push_with_validated_base_is_lightweight(self) -> None:
        result = self.plan("push", docs("docs/CAMPAIGN_TRACKER.md", "docs/OPERATIONS.md"), base_validated=True)
        self.assertTrue(result.docs_only)
        self.assertFalse(result.native or result.browser or result.integration or result.fast or result.full)

    def test_docs_only_push_on_unvalidated_base_fails_open(self) -> None:
        # A failed or cancelled implementation run before this commit must not look validated.
        result = self.plan("push", docs("docs/CAMPAIGN_TRACKER.md"), base_validated=False)
        self.assertTrue(result.full)
        self.assertIn("fail-open", result.reason)

    def test_mixed_docs_and_source_gets_normal_coverage(self) -> None:
        result = self.plan("push", docs("docs/CAMPAIGN_TRACKER.md", "src/runtime.rs"), base_validated=True)
        self.assertFalse(result.docs_only)
        self.assertTrue(result.native)
        self.assertTrue(result.fast)
        self.assertFalse(result.full)

    def test_integration_branch_docs_only_skips_integration(self) -> None:
        result = self.plan("push", docs("docs/CAMPAIGN_TRACKER.md"), ref="refs/heads/dev", base_validated=True)
        self.assertTrue(result.docs_only)
        self.assertFalse(result.integration)

    def test_integration_branch_source_change_runs_integration(self) -> None:
        result = self.plan("push", docs("src/runtime.rs"), ref="refs/heads/dev")
        self.assertTrue(result.integration)
        self.assertTrue(result.native)

    def test_integration_branch_light_docs_do_not_run_integration(self) -> None:
        result = self.plan("push", docs("docs/CONFORMANCE.md"), ref="refs/heads/main")
        self.assertFalse(result.integration)
        self.assertTrue(result.fast)
        self.assertFalse(result.native)

    def test_feature_branch_source_change_skips_integration(self) -> None:
        result = self.plan("push", docs("src/runtime.rs"))
        self.assertFalse(result.integration)
        self.assertTrue(result.native)

    def test_pull_request_docs_only_into_dev_is_lightweight(self) -> None:
        result = self.plan("pull_request", docs("docs/CAMPAIGN_TRACKER.md"), ref="refs/pull/9/merge", base_ref="dev")
        self.assertTrue(result.docs_only)
        self.assertFalse(result.integration)

    def test_pull_request_source_into_main_runs_integration(self) -> None:
        result = self.plan("pull_request", docs("src/runtime.rs"), ref="refs/pull/9/merge", base_ref="main")
        self.assertTrue(result.integration)

    def test_workflow_change_is_full_coverage(self) -> None:
        result = self.plan("push", docs(".github/workflows/ci.yml"))
        self.assertTrue(result.workflow and result.native and result.browser and result.integration)

    def test_manual_dispatch_is_full(self) -> None:
        result = self.plan("workflow_dispatch", None)
        self.assertTrue(result.full and result.integration and result.native and result.browser)

    def test_manual_full_flag_overrides_docs_only(self) -> None:
        result = self.plan("push", docs("docs/CAMPAIGN_TRACKER.md"), base_validated=True, full_requested=True)
        self.assertTrue(result.full)
        self.assertFalse(result.docs_only)

    def test_release_workflow_call_is_full(self) -> None:
        result = self.plan("workflow_call", docs("docs/CAMPAIGN_TRACKER.md"), base_validated=True)
        self.assertTrue(result.full and result.integration)

    def test_unknown_range_fails_open(self) -> None:
        for reason in ("range base is missing, zero or malformed", "range base or head is unreachable"):
            with self.subTest(reason=reason):
                result = self.plan("push", None, fail_reason=reason)
                self.assertTrue(result.full)

    def test_empty_change_set_fails_open(self) -> None:
        result = self.plan("push", [], base_validated=True)
        self.assertTrue(result.full)

    def test_outputs_are_lowercase_booleans_and_keep_existing_keys(self) -> None:
        outputs = self.plan("push", docs("src/runtime.rs")).outputs()
        for key in ("docs-only", "native", "browser", "workflow", "integration", "fast", "full", "reason"):
            self.assertIn(key, outputs)
        for key in ("docs-only", "native", "browser", "workflow", "integration", "fast", "full"):
            self.assertIn(outputs[key], ("true", "false"))


class NativeInputPlanTests(unittest.TestCase):
    """Web-tree files that the native build reads must still trigger native jobs."""

    def test_web_asset_read_by_native_build_runs_native_jobs(self) -> None:
        for path in (
            "web/static/presentation/manifest.json",
            "web/static/nse/next-sekai-skin.scp",
            "web/dist/admin.css",
            "web/Cargo.lock",
        ):
            with self.subTest(path=path):
                result = cc.plan(
                    "push",
                    ref="refs/heads/feature/x",
                    base_ref="",
                    changes=docs(path),
                    base_validated=True,
                )
                self.assertTrue(result.native)
                self.assertTrue(result.browser)

    def test_browser_only_web_change_stays_browser_only(self) -> None:
        result = cc.plan(
            "push",
            ref="refs/heads/feature/x",
            base_ref="",
            changes=docs("web/src/lib/app.ts"),
            base_validated=True,
        )
        self.assertFalse(result.native)
        self.assertTrue(result.browser)


class GitRangeTests(unittest.TestCase):
    """Exercise the real git diff path, including a rename out of docs/."""

    def git(self, repo: Path, *args: str) -> str:
        env = dict(os.environ, GIT_AUTHOR_NAME="ci-test", GIT_AUTHOR_EMAIL="ci-test@example.invalid",
                   GIT_COMMITTER_NAME="ci-test", GIT_COMMITTER_EMAIL="ci-test@example.invalid")
        result = subprocess.run(["git", "-C", str(repo), "-c", "commit.gpgsign=false", *args],
                                capture_output=True, text=True, check=True, env=env)
        return result.stdout.strip()

    def test_rename_out_of_docs_is_not_docs_only(self) -> None:
        with tempfile.TemporaryDirectory(prefix="classify-change-") as directory:
            repo = Path(directory)
            self.git(repo, "init", "-q")
            (repo / "docs").mkdir()
            (repo / "src").mkdir()
            (repo / "docs" / "CAMPAIGN_TRACKER.md").write_text("tracker\n", encoding="utf-8")
            (repo / "src" / "code.rs").write_text("fn main() {}\n", encoding="utf-8")
            self.git(repo, "add", "-A")
            self.git(repo, "commit", "-q", "-m", "base")
            base = self.git(repo, "rev-parse", "HEAD")
            self.git(repo, "mv", "src/code.rs", "docs/code.md")
            self.git(repo, "commit", "-q", "-m", "move source into docs")
            head = self.git(repo, "rev-parse", "HEAD")

            changes = cc.git_changes(repo, base, head, three_dot=False)
            paths = {path for _, path in changes}
            self.assertIn("src/code.rs", paths)
            result = cc.plan("push", ref="refs/heads/feature/x", base_ref="", changes=changes, base_validated=True)
            self.assertFalse(result.docs_only)

    def test_docs_only_range_from_git(self) -> None:
        with tempfile.TemporaryDirectory(prefix="classify-change-") as directory:
            repo = Path(directory)
            self.git(repo, "init", "-q")
            (repo / "docs").mkdir()
            (repo / "docs" / "A.md").write_text("one\n", encoding="utf-8")
            self.git(repo, "add", "-A")
            self.git(repo, "commit", "-q", "-m", "one")
            base = self.git(repo, "rev-parse", "HEAD")
            (repo / "docs" / "A.md").write_text("two\n", encoding="utf-8")
            self.git(repo, "commit", "-q", "-am", "two")
            head = self.git(repo, "rev-parse", "HEAD")
            args = _args(repo, base, head, event="push", validated="true")
            self.assertEqual(cc.resolve_plan(args).docs_only, True)
            unvalidated = _args(repo, base, head, event="push", validated="false")
            self.assertTrue(cc.resolve_plan(unvalidated).full)

    def test_zero_and_unknown_bases_fail_open(self) -> None:
        with tempfile.TemporaryDirectory(prefix="classify-change-") as directory:
            repo = Path(directory)
            self.git(repo, "init", "-q")
            (repo / "docs").mkdir()
            (repo / "docs" / "A.md").write_text("x\n", encoding="utf-8")
            self.git(repo, "add", "-A")
            self.git(repo, "commit", "-q", "-m", "one")
            head = self.git(repo, "rev-parse", "HEAD")
            self.assertTrue(cc.resolve_plan(_args(repo, "0" * 40, head, event="push", validated="true")).full)
            self.assertTrue(cc.resolve_plan(_args(repo, SHA_A, head, event="push", validated="true")).full)
            self.assertTrue(cc.resolve_plan(_args(repo, "", head, event="push", validated="true")).full)
            self.assertTrue(cc.resolve_plan(_args(repo, "not-a-sha", head, event="push", validated="true")).full)


def _args(repo: Path, base: str, head: str, *, event: str, validated: str):
    import argparse

    return argparse.Namespace(
        event_name=event,
        ref="refs/heads/feature/x",
        base_ref="",
        range_base=base,
        range_head=head,
        base_validated=validated,
        full=False,
        repo=str(repo),
        github_output=None,
        json=False,
    )


class WorkflowWiringTests(unittest.TestCase):
    """Guard the workflow properties the policy depends on."""

    def setUp(self) -> None:
        self.ci = CI.read_text(encoding="utf-8")
        self.release = RELEASE.read_text(encoding="utf-8")

    def test_branch_name_no_longer_forces_full_ci(self) -> None:
        self.assertNotIn("INPUTS_INTEGRATION", self.ci)

    def test_only_pull_requests_cancel_superseded_runs(self) -> None:
        self.assertIn("cancel-in-progress: ${{ github.event_name == 'pull_request' }}", self.ci)
        self.assertIn("format('{0}-{1}', github.ref, github.sha)", self.ci)

    def test_classifier_is_invoked_by_ci(self) -> None:
        self.assertIn("scripts/classify_change.py", self.ci)
        self.assertIn("scripts/check_doc_links.py", self.ci)

    def test_required_summary_always_reports(self) -> None:
        self.assertIn("validation-summary:\n    if: always()", self.ci)

    def test_release_always_requests_full_ci(self) -> None:
        self.assertIn("uses: ./.github/workflows/ci.yml", self.release)
        self.assertIn("comprehensive: true", self.release)
        self.assertIn("workflow_call", self.ci)

    def test_release_caller_grants_actions_read_for_base_check(self) -> None:
        start = self.release.index("release-qualification:")
        end = self.release.index("pinned-resources:")
        block = self.release[start:end]
        self.assertIn("actions: read", block)

    def test_every_ci_job_is_required_by_the_summary(self) -> None:
        # A job missing from validation-summary's needs would be reported but never gate a run.
        jobs_block = self.ci.split("\njobs:\n", 1)[1]
        job_names = re.findall(r"^  ([a-z0-9-]+):\n", jobs_block, flags=re.MULTILINE)
        summary = jobs_block[jobs_block.index("  validation-summary:"):]
        needs_line = re.search(r"needs: \[([^\]]*)\]", summary).group(1)
        needed = {name.strip() for name in needs_line.split(",")}
        # macos-build is deliberately not gating: ci.yml documents that release.yml runs the
        # same check itself, so an unavailable hosted runner is not a product failure.
        exempt = {"validation-summary", "classify-change", "macos-build"}
        for job in job_names:
            if job in exempt:
                continue
            self.assertIn(job, needed, f"{job} does not gate validation-summary")
        # Each needed job also gets an explicit result check.
        for job in needed:
            self.assertIn(f"needs.{job}.result", summary)

    def test_harness_validation_runs_classifier_tests(self) -> None:
        self.assertIn("scripts/test_classify_change.py", self.ci)
        self.assertIn("scripts/test_check_doc_links.py", self.ci)


if __name__ == "__main__":
    unittest.main(verbosity=2)
