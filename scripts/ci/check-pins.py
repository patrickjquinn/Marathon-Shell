#!/usr/bin/env python3
"""How far each aport's commit-pinned source is behind its repository's
default branch, as a Markdown table (to $GITHUB_STEP_SUMMARY when set).

  check-pins.py [OWNER]

A pin on a repository of OWNER (default: the owner of $GITHUB_REPOSITORY)
that is behind is a fix that never reaches an image, so it is also a
GitHub warning. Third-party pins (kernels, libcamera) are held on purpose
and are only listed. GitHub repositories are checked through gh, GitLab
ones through their API; others are listed unchecked.
"""
import json
import os
import re
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path

APORTS = Path(__file__).resolve().parents[2] / "packaging/packages"
PIN = re.compile(r"^(_[A-Za-z0-9_]+)=\"?([0-9a-f]{40})\"?\s*$", re.M)
GITHUB = re.compile(r"https://github\.com/([^/\s]+)/([^/\s]+)/archive/")
GITLAB = re.compile(r"https://([^/\s]+)/(\S+?)/-/archive/")


def github_behind(owner, repo, commit):
    def api(path, jq):
        return subprocess.run(["gh", "api", f"repos/{owner}/{repo}{path}", "--jq", jq],
                              capture_output=True, text=True, check=True).stdout.strip()
    branch = api("", ".default_branch")
    return branch, int(api(f"/compare/{commit}...{branch}?per_page=1", ".ahead_by"))


def gitlab_behind(host, path, commit):
    base = f"https://{host}/api/v4/projects/{urllib.parse.quote(path, safe='')}"
    with urllib.request.urlopen(base, timeout=30) as r:
        branch = json.load(r)["default_branch"]
    with urllib.request.urlopen(f"{base}/repository/compare?from={commit}&to={branch}", timeout=60) as r:
        return branch, len(json.load(r)["commits"])


def main():
    owner = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("GITHUB_REPOSITORY", "/").split("/")[0]
    rows, stale = [], []
    for apkbuild in sorted(APORTS.glob("*/APKBUILD")):
        text = apkbuild.read_text()
        for var, commit in PIN.findall(text):
            url = next((l for l in text.splitlines() if re.search(rf"\${{?{var}\b", l) and "://" in l), "")
            aport = apkbuild.parent.name
            if m := GITHUB.search(url):
                repo, check = f"{m[1]}/{m[2]}", lambda: github_behind(m[1], m[2], commit)
            elif m := GITLAB.search(url):
                repo, check = f"{m[1]}/{m[2]}", lambda: gitlab_behind(m[1], m[2], commit)
            else:
                continue
            ours = repo.split("/")[0] == owner
            try:
                branch, behind = check()
                state = f"{behind} behind {branch}" if behind else f"at {branch}"
            except (subprocess.CalledProcessError, OSError, ValueError, KeyError) as e:
                behind, state = 0, f"unchecked ({type(e).__name__})"
            if ours and behind:
                stale.append(f"{aport} {var} is {state} of {repo}")
                state = f"**{state}**"
            rows.append(f"| {aport} | {var} | {repo} | {commit[:12]} | {state} |")
    table = "\n".join(["### Pinned sources", "", "| aport | pin | repository | commit | |", "|---|---|---|---|---|", *rows])
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as out:
            print(table, file=out)
    else:
        print(table)
    for s in stale:
        print(f"::warning title=Stale pin::{s}: move the pin, or the images miss its fixes")


if __name__ == "__main__":
    main()
