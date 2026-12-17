#!/usr/bin/env python3
"""Prune the ci-packages store before it reaches GitHub's 1000 assets.

  prune-store.py [--images N] [--days D] [--delete]

Keeps every group tar that origin/main, or the commit of one of the last N
published images of each device, would fetch, and every tar stored in the
last D days (branches being built); in ci-images, those images' records and
the last D days'. Claims older than a day go too. Without --delete it only
lists what it would delete. Run it from a full clone.
"""
import argparse
import datetime
import json
import os
import re
import subprocess
import sys
import tempfile

STORE = "ci-packages"
RECORDS = "ci-images"
DEVICES = ("jolla-jp2601", "zinwa-q25", "minimal-mp01")
IMAGE_TAG = re.compile(r"^(%s)-(\d{8})$" % "|".join(DEVICES))


def run(*args, cwd=None):
    return subprocess.run(args, capture_output=True, text=True, check=True, cwd=cwd).stdout


def gh_json(*args):
    return json.loads(run("gh", *args))


def image_commits(n):
    """sha -> tags, for the newest n published images of each device."""
    newest = {}
    for r in gh_json("release", "list", "-L", "300", "--json", "tagName,isDraft"):
        m = IMAGE_TAG.match(r["tagName"])
        if m and not r["isDraft"]:
            newest.setdefault(m[1], []).append((m[2], r["tagName"]))
    commits = {}
    for tags in newest.values():
        for _, tag in sorted(tags, reverse=True)[:n]:
            sha = run("git", "rev-list", "-n1", tag).strip()
            commits.setdefault(sha, []).append(tag)
    return commits


def keys_at(sha, tree):
    """The store names every group of that commit's packages.py would use."""
    run("git", "checkout", "-q", "--detach", sha, cwd=tree)
    script = os.path.join(tree, "scripts/ci/packages.py")
    if not os.path.exists(script):
        return set()
    groups = run(sys.executable, "-c",
                 "import sys; sys.path.insert(0, 'scripts/ci'); import packages; print(*packages.GROUPS)",
                 cwd=tree).split()
    return {f"{g}-{run(sys.executable, script, 'key', g, cwd=tree).strip()}.tar" for g in groups}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--images", type=int, default=5)
    ap.add_argument("--days", type=int, default=7)
    ap.add_argument("--delete", action="store_true")
    a = ap.parse_args()

    commits = {run("git", "rev-parse", "origin/main").strip(): ["main"]}
    for sha, tags in image_commits(a.images).items():
        commits.setdefault(sha, []).extend(tags)

    keep = set()
    with tempfile.TemporaryDirectory() as tmp:
        tree = os.path.join(tmp, "tree")
        run("git", "worktree", "add", "-q", "--detach", tree, "origin/main")
        try:
            for sha, tags in commits.items():
                names = keys_at(sha, tree)
                print(f"{sha[:9]} ({', '.join(tags)}): {len(names)} groups")
                keep |= names
        finally:
            run("git", "worktree", "remove", "--force", tree)

    prune(STORE, keep, a)
    # The image records packages.py changed compares Alpine with.
    if subprocess.run(["gh", "release", "view", RECORDS], capture_output=True).returncode == 0:
        prune(RECORDS, {f"{t}-{sha[:12]}.txt" for sha, tags in commits.items() for t in tags}, a)


def prune(release, keep, a):
    now = datetime.datetime.now(datetime.timezone.utc)
    assets = gh_json("release", "view", release, "--json", "assets")["assets"]
    drop = []
    for x in assets:
        age = now - datetime.datetime.fromisoformat(x["createdAt"].replace("Z", "+00:00"))
        if x["name"].endswith(".claim"):
            if age > datetime.timedelta(days=1):
                drop.append(x)
        elif x["name"] not in keep and age > datetime.timedelta(days=a.days):
            drop.append(x)

    size = sum(x["size"] for x in drop) >> 20
    print(f"{release}: {len(assets)} assets; {len(keep & {x['name'] for x in assets})} kept for main and images; "
          f"{'deleting' if a.delete else 'would delete'} {len(drop)} ({size} MiB)")
    for x in sorted(drop, key=lambda x: x["name"]):
        print(f"  {x['createdAt'][:10]} {x['size'] >> 20:>5} MiB {x['name']}")
        if a.delete:
            subprocess.run(["gh", "release", "delete-asset", release, x["name"], "-y"], check=True)

if __name__ == "__main__":
    main()
