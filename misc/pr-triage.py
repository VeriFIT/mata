"""Summarize GitHub pull request reviews and checks without changing the PR."""

import argparse
import html
import json
import os
import re
import subprocess
import sys

PR_QUERY = """
query($owner: String!, $repo: String!, $number: Int!, $endCursor: String) {
  repository(owner: $owner, name: $repo) {
    pullRequest(number: $number) {
      headRefOid
      %s
    }
  }
}
"""
THREADS = """
url state
reviewThreads(first: 100, after: $endCursor) {
  pageInfo { hasNextPage endCursor }
  nodes {
    isResolved isOutdated path line originalLine
    comments(first: 1) { nodes { url author { login } pullRequestReview { id } } }
  }
}
"""
REVIEWS = """
reviews(first: 50, after: $endCursor) {
  pageInfo { hasNextPage endCursor }
  nodes { id author { login __typename } state body url commit { oid } }
}
"""
CHECKS = """
commits(last: 1) {
  nodes { commit {
    oid
    statusCheckRollup {
      contexts(first: 100, after: $endCursor) {
        pageInfo { hasNextPage endCursor }
        nodes {
          __typename
          ... on CheckRun {
            name status conclusion detailsUrl permalink checkSuite { workflowRun { workflow { name } } }
          }
          ... on StatusContext { context state targetUrl }
        }
      }
    }
  } }
}
"""


class TriageError(Exception):
    """GitHub did not provide a complete report."""


def one_line(text):
    return "".join(char if char.isprintable() else ascii(char)[1:-1] for char in text)


def gh_json(*args):
    try:
        result = subprocess.run(
            ["gh", *args],
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=True,
            env=dict(os.environ, GH_PROMPT_DISABLED="1"),
        )
    except FileNotFoundError as error:
        raise TriageError("gh is required; install and authenticate the GitHub CLI") from error
    except subprocess.CalledProcessError as error:
        detail = one_line(error.stderr.strip())[:400]
        raise TriageError(f"gh exited with status {error.returncode}: {detail}") from error
    try:
        return json.loads(result.stdout)
    except ValueError as error:
        raise TriageError("gh did not return valid JSON") from error


def pr_pages(repo, number, fields, head=None):
    owner, name = repo.split("/")
    pages = gh_json(
        "api",
        "graphql",
        "--paginate",
        "--slurp",
        "--raw-field",
        f"query={PR_QUERY % fields}",
        "--raw-field",
        f"owner={owner}",
        "--raw-field",
        f"repo={name}",
        "--field",
        f"number={number}",
    )
    pull_requests = []
    for page in pages:
        if page.get("errors"):
            raise TriageError("GitHub returned GraphQL errors instead of a complete result")
        pr = (page["data"]["repository"] or {}).get("pullRequest")
        if not pr:
            raise TriageError("pull request not found or not accessible")
        if head is None:
            head = pr["headRefOid"]
        elif pr["headRefOid"] != head:
            raise TriageError("PR head changed during triage; rerun for the new head")
        pull_requests.append(pr)
    if not pull_requests:
        raise TriageError("GitHub returned no pages")
    return pull_requests


def collect_nodes(connections):
    nodes = []
    more = True
    for connection in connections:
        nodes.extend(connection["nodes"])
        more = connection["pageInfo"]["hasNextPage"]
    if more:
        raise TriageError("pagination ended before the last GitHub page")
    return nodes


def coderabbit_findings(body):
    findings = []
    for summary in re.findall(r"<summary\b[^>]*>(.*?)</summary\s*>", body, re.IGNORECASE | re.DOTALL):
        label = html.unescape(re.sub(r"<[^>]*>", "", summary))
        match = re.fullmatch(
            r"\W*(outside(?:[- ]the)?[- ]diff(?:[- ]range)?|nitpick)\s+comments?\s*\(\s*([0-9]+)\s*\)\s*",
            label,
            re.IGNORECASE,
        )
        if match and (count := match[2].lstrip("0")):
            kind = "Outside-diff" if match[1].lower().startswith("outside") else "Nitpick"
            findings.append(f"{kind} findings ({count})")
    if re.search(r"^##[ \t]+Actionable comments[ \t]*\r?$", body, re.IGNORECASE | re.MULTILINE):
        findings.append("Actionable comments")
    return findings


def review_summary(review, root_review_ids, head):
    state = review["state"]
    if state == "PENDING":
        return None
    author = review["author"] or {}
    login = author.get("login", "unknown author")
    body = re.sub(r"<!--.*?-->", "", review["body"] or "", flags=re.DOTALL).strip()
    details = []
    if state == "CHANGES_REQUESTED":
        details.append("Changes requested")
    if login.lower() == "coderabbitai" and author.get("__typename") == "Bot":
        details.extend(coderabbit_findings(body))
    elif body and state != "CHANGES_REQUESTED":
        details.append(
            "Ambiguous human review note" if author.get("__typename") == "User" else "Unclassified review note"
        )
    if not details and state not in {"APPROVED", "DISMISSED"} and review["id"] not in root_review_ids:
        return None
    oid = (review["commit"] or {}).get("oid")
    freshness = f"reviewed {oid} ({'current' if oid == head else 'stale'})" if oid else "reviewed SHA unavailable"
    suffix = f" — {'; '.join(details)}" if details else ""
    return f"{one_line(login)} [{state}; {freshness}]{suffix} — {one_line(review['url'])}"


def thread_summary(thread, root, pr_url):
    line = thread["line"]
    if line is not None:
        location = f":{line}"
    elif thread["originalLine"] is not None:
        location = f":{thread['originalLine']} (original line)"
    else:
        location = " (no line)"
    author = (root.get("author") or {}).get("login", "unknown author")
    outdated = " [outdated]" if thread["isOutdated"] else ""
    link = root.get("url") or f"{pr_url}/files"
    return f"{one_line(thread['path'])}{location}{outdated} — {one_line(author)} — {one_line(link)}"


def check_summary(check, pr_url):
    kind = check["__typename"]
    if kind == "CheckRun":
        status = check["status"]
        value = (check["conclusion"] or "UNKNOWN") if status == "COMPLETED" else status
    elif kind == "StatusContext":
        value = check["state"]
    else:
        value = "UNKNOWN"
    if value in {"SUCCESS", "NEUTRAL", "SKIPPED"}:
        return "Completed without failure", None
    if value in {"ERROR", "FAILURE", "STARTUP_FAILURE", "TIMED_OUT"}:
        group = "Failures"
    elif value in {
        "EXPECTED",
        "QUEUED",
        "IN_PROGRESS",
        "PENDING",
        "WAITING",
        "REQUESTED",
    }:
        group = "Pending"
    elif value == "ACTION_REQUIRED":
        group = "Action required"
    elif value in {"CANCELLED", "STALE"}:
        group = "Interrupted"
    else:
        group = "Unknown outcome"
    if kind == "CheckRun":
        name = check["name"]
        run = (check["checkSuite"] or {}).get("workflowRun") or {}
        workflow = (run.get("workflow") or {}).get("name")
        if workflow:
            name = f"{workflow} / {name}"
        link = check["detailsUrl"] or check["permalink"]
    elif kind == "StatusContext":
        name, link = check["context"], check["targetUrl"]
    else:
        name, link = kind, None
    return group, f"{one_line(name)} [{value}] — {one_line(link or f'{pr_url}/checks')}"


def print_group(title, entries):
    print(f"  {title} ({len(entries)})")
    for entry in entries:
        print(f"    - {entry}")


def report(repo, number):
    thread_pages = pr_pages(repo, number, THREADS)
    pr = thread_pages[0]
    head = pr["headRefOid"]
    url = pr["url"]
    threads = collect_nodes(page["reviewThreads"] for page in thread_pages)
    reviews = collect_nodes(page["reviews"] for page in pr_pages(repo, number, REVIEWS, head))
    check_connections = []
    for page in pr_pages(repo, number, CHECKS, head):
        commits = page["commits"]["nodes"]
        if not commits or commits[0]["commit"]["oid"] != head:
            raise TriageError("GitHub did not return check data for the current PR head")
        rollup = commits[0]["commit"]["statusCheckRollup"]
        if rollup is not None:
            check_connections.append(rollup["contexts"])
    checks = collect_nodes(check_connections) if check_connections else []

    root_review_ids = set()
    unresolved, resolved = [], []
    for thread in threads:
        root = next(iter(thread["comments"]["nodes"]), {})
        if root.get("pullRequestReview"):
            root_review_ids.add(root["pullRequestReview"]["id"])
        (resolved if thread["isResolved"] else unresolved).append(thread_summary(thread, root, url))
    summaries = [summary for review in reviews if (summary := review_summary(review, root_review_ids, head))]
    check_groups = {
        name: []
        for name in (
            "Failures",
            "Pending",
            "Action required",
            "Interrupted",
            "Unknown outcome",
        )
    }
    completed = 0
    for check in checks:
        group, summary = check_summary(check, url)
        if summary is None:
            completed += 1
        else:
            check_groups[group].append(summary)

    print(f"{repo} #{number} [{pr['state']}] — {one_line(url)}")
    print(f"  Head: {head}")
    print_group("Unresolved threads", unresolved)
    print_group("Resolved threads", resolved)
    print_group("Substantive reviews", summaries)
    if not checks:
        print("  No checks on this head")
    else:
        for group, entries in check_groups.items():
            print_group(group, entries)
        print(f"  Completed without failure ({completed})")


def positive_number(value):
    number = int(value)
    if not 0 < number < 2**31:
        raise argparse.ArgumentTypeError("expected a positive pull request number")
    return number


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo",
        metavar="OWNER/REPO",
        help="GitHub repository (default: gh's current repository)",
    )
    parser.add_argument("numbers", metavar="NUMBER", type=positive_number, nargs="+")
    args = parser.parse_args(argv)
    if args.repo is None:
        try:
            args.repo = gh_json("repo", "view", "--json", "nameWithOwner")["nameWithOwner"]
        except TriageError as error:
            print(
                f"Cannot determine repository: {error}. Specify --repo OWNER/REPO.",
                file=sys.stderr,
            )
            return 1
    if not re.fullmatch(r"[A-Za-z0-9-]+/[A-Za-z0-9_.-]+", args.repo):
        parser.error("--repo must be OWNER/REPO")

    status = 0
    for index, number in enumerate(args.numbers):
        if index:
            print()
        try:
            report(args.repo, number)
        except TriageError as error:
            print(f"{args.repo} #{number}: {error}", file=sys.stderr)
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
