"""Exercise the PR triage command against deterministic GitHub responses."""

import contextlib
import io
import json
import runpy
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[2] / "misc" / "pr-triage.py"
REPO = "example/project"
URL = f"https://github.com/{REPO}/pull/7"
HEAD = "a" * 40
OLD = "b" * 40


def connection(*nodes, more=False):
    return {
        "nodes": nodes,
        "pageInfo": {"hasNextPage": more, "endCursor": "next" if more else None},
    }


def page(head=HEAD, **fields):
    return {
        "data": {
            "repository": {
                "pullRequest": {
                    "headRefOid": head,
                    "url": URL,
                    "state": "OPEN",
                    **fields,
                }
            }
        }
    }


def review(key, login, body="", *, bot=False, state="COMMENTED", oid=HEAD):
    return {
        "id": key,
        "author": {"login": login, "__typename": "Bot" if bot else "User"},
        "body": body,
        "url": f"{URL}#pullrequestreview-{key}",
        "state": state,
        "commit": {"oid": oid} if oid else None,
    }


def thread(key, path, *, outdated=False, resolved=False):
    return {
        "path": path,
        "isResolved": resolved,
        "isOutdated": outdated,
        "line": None if outdated else 24,
        "originalLine": 18,
        "comments": connection({"url": f"{URL}#discussion_r{key}", "pullRequestReview": {"id": key}}),
    }


def check_page(*checks, more=False, oid=HEAD):
    rollup = {"contexts": connection(*checks, more=more)} if checks else None
    return page(commits={"nodes": [{"commit": {"oid": oid, "statusCheckRollup": rollup}}]})


def check_run(name, conclusion=None, *, status="COMPLETED"):
    return {
        "__typename": "CheckRun",
        "status": status,
        "conclusion": conclusion,
        "name": name,
        "checkSuite": None,
        "detailsUrl": f"{URL}/checks?check_run_id={name}",
        "permalink": None,
    }


class PrTriageTest(unittest.TestCase):
    def run_triage(self, *, threads=None, reviews=None, checks=None):
        main = runpy.run_path(str(SCRIPT))["main"]
        responses = {
            "reviewThreads(": threads if threads is not None else [page(reviewThreads=connection())],
            "reviews(": reviews if reviews is not None else [page(reviews=connection())],
            "contexts(": checks if checks is not None else [check_page()],
        }

        def github(args, **_kwargs):
            query = next(arg for arg in args if arg.startswith("query="))
            response = next(value for match, value in responses.items() if match in query)
            return subprocess.CompletedProcess(args, 0, stdout=json.dumps(response), stderr="")

        stdout, stderr = io.StringIO(), io.StringIO()
        with (
            patch("subprocess.run", side_effect=github),
            contextlib.redirect_stdout(stdout),
            contextlib.redirect_stderr(stderr),
        ):
            status = main(["--repo", REPO, "7"])
        return status, stdout.getvalue(), stderr.getvalue()

    def test_links_outdated_unresolved_threads_and_substantive_reviews_past_first_page(
        self,
    ):
        review_body = """
<!-- <summary>Nitpick comments (900)</summary> -->
<details><summary>⚠️ Outside diff range comments (2)</summary>Private finding details</details>
<details><summary>🧹 <strong>Nitpick comments (1)</strong></summary>Private finding details</details>
<details><summary>Prompt for AI Agents</summary>Raw instruction sentinel</details>
"""
        status, stdout, stderr = self.run_triage(
            threads=[
                page(reviewThreads=connection(thread("10", "src/resolved.cc", resolved=True), more=True)),
                page(reviewThreads=connection(thread("11", "src/open.cc", outdated=True))),
            ],
            reviews=[
                page(reviews=connection(review("10", "old-reviewer", oid=OLD), more=True)),
                page(
                    reviews=connection(
                        review("11", "inline-reviewer"),
                        review("12", "coderabbitai", review_body, bot=True, oid=OLD),
                        review("13", "coderabbitai", "## Rate limit exceeded", bot=True),
                        review("14", "reply-only"),
                        review("15", "human", "Maybe reconsider this?", oid=None),
                        review("16", "requester", state="CHANGES_REQUESTED"),
                        review(
                            "17",
                            "coderabbitai",
                            "## Actionable comments\nPrivate finding details",
                            bot=True,
                        ),
                    )
                ),
            ],
        )
        self.assertEqual((status, stderr), (0, ""))
        self.assertIn(f"Head: {HEAD}", stdout)
        self.assertIn(
            "Unresolved threads (1)\n    - src/open.cc:18 (original line) [outdated]",
            stdout,
        )
        self.assertIn(f"{URL}#discussion_r11", stdout)
        self.assertIn("Resolved threads (1)\n    - src/resolved.cc:24", stdout)
        self.assertIn(f"old-reviewer [COMMENTED; reviewed {OLD} (stale)]", stdout)
        self.assertIn(f"inline-reviewer [COMMENTED; reviewed {HEAD} (current)]", stdout)
        self.assertIn(
            f"Outside-diff findings (2); Nitpick findings (1) — {URL}#pullrequestreview-12",
            stdout,
        )
        self.assertIn(
            f"reviewed SHA unavailable] — Ambiguous human review note — {URL}#pullrequestreview-15",
            stdout,
        )
        self.assertIn(f"Changes requested — {URL}#pullrequestreview-16", stdout)
        self.assertIn(f"Actionable comments — {URL}#pullrequestreview-17", stdout)
        for hidden in (
            "pullrequestreview-13",
            "reply-only",
            "Private finding details",
            "Raw instruction sentinel",
            "900",
        ):
            self.assertNotIn(hidden, stdout)

    def test_check_failures_are_distinct_from_pending_action_required_and_cancelled(
        self,
    ):
        status, stdout, stderr = self.run_triage(
            checks=[
                check_page(
                    check_run("failed", "FAILURE"),
                    check_run("timeout", "TIMED_OUT"),
                    check_run("waiting", status="PENDING"),
                    check_run("gate", "ACTION_REQUIRED"),
                    check_run("skipped", "SKIPPED"),
                    more=True,
                ),
                check_page(
                    check_run("cancelled", "CANCELLED"),
                    {
                        "__typename": "StatusContext",
                        "context": "legacy",
                        "state": "ERROR",
                        "targetUrl": None,
                    },
                ),
            ],
        )
        self.assertEqual((status, stderr), (0, ""))
        self.assertIn(
            f"Failures (3)\n    - failed [FAILURE] — {URL}/checks?check_run_id=failed\n"
            f"    - timeout [TIMED_OUT] — {URL}/checks?check_run_id=timeout",
            stdout,
        )
        self.assertIn(f"    - legacy [ERROR] — {URL}/checks", stdout)
        self.assertIn("Pending (1)\n    - waiting [PENDING]", stdout)
        self.assertIn("Action required (1)\n    - gate [ACTION_REQUIRED]", stdout)
        self.assertIn("Interrupted (1)\n    - cancelled [CANCELLED]", stdout)
        self.assertIn("Completed without failure (1)", stdout)

    def test_refuses_partial_or_mixed_head_reports(self):
        cases = (
            (
                {"threads": [page(reviewThreads=connection(more=True))]},
                "before the last GitHub page",
            ),
            (
                {"reviews": [page(head=OLD, reviews=connection())]},
                "PR head changed during triage",
            ),
            ({"checks": [check_page(oid=OLD)]}, "check data for the current PR head"),
        )
        for options, message in cases:
            with self.subTest(message=message):
                status, stdout, stderr = self.run_triage(**options)
                self.assertEqual((status, stdout), (1, ""))
                self.assertIn(message, stderr)


if __name__ == "__main__":
    unittest.main()
