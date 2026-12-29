#!/usr/bin/env python3
"""Load the QML of BlackBerry 10 projects with Marathon Cascades.

usage: coverage.py LOADER SAMPLES [--floor PERCENT] [--details]

SAMPLES holds one checked-out project per directory. For every QML file that
imports bb.cascades it reports whether it renders (its page or control was
made, laid out and drawn), only loads, or fails, and what the failures miss.
The app's own C++ is not there, so what a page shows from it stays empty.
Nothing of the projects is run but their QML.

Exit: 0; 1 when fewer than --floor percent render or load.
"""
import argparse
import collections
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def app_dir(file, top):
    """The directory whose assets/ holds the file, or a stand-in."""
    for parent in file.parents:
        if parent.name == "assets":
            return parent.parent
        if parent == top:
            break
    return None


def load(loader, directory, files, home):
    """The loader's lines for the files; a crash is the file's own failure."""
    env = dict(os.environ, CASCADES_APP_DIR=str(directory), CASCADES_HOME=home, HOME=home,
               CASCADES_SIZE="720x1280", MARATHON_DPI="320", QT_QPA_PLATFORM="offscreen",
               QT_QUICK_BACKEND="software")
    results = []
    while files:
        try:
            run = subprocess.run([loader], input="\n".join(map(str, files)), env=env, text=True,
                                 capture_output=True, timeout=120)
            output, end = run.stdout, f"crashed ({run.returncode})"
        except subprocess.TimeoutExpired as late:
            output, end = (late.stdout or b"").decode(), "took too long"
        lines = [line.split("\t") for line in output.splitlines()]
        results += lines
        files = files[len(lines):]
        if files:
            results.append(["fails", str(files[0]), end])
            files = files[1:]
    return results


def cause(message):
    """What a failure comes down to."""
    for pattern, text in ((r'module "([^"]+)" is not installed', "module {}"),
                          (r'"([^"]+)".*is not installed', "module {}"),
                          (r"(?:^|\s)([\w.]+) is not a type", "type {}"),
                          (r"Type (\w+) unavailable", "type {}"),
                          (r'non-existent property "([^"]+)"', "property {}"),
                          (r'non-existent attached object', "attached object")):
        found = re.search(pattern, message)
        if found:
            return text.format(*found.groups())
    return re.sub(r"^\S+\.qml:\d+:\d+: ", "", message)[:70] or "no message"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("loader")
    parser.add_argument("samples")
    parser.add_argument("--floor", type=float, default=0)
    parser.add_argument("--details", action="store_true")
    args = parser.parse_args()
    samples = Path(args.samples)
    if not samples.is_dir():
        sys.exit(f"no directory {samples}")

    by_dir = collections.defaultdict(list)
    for file in sorted(samples.rglob("*.qml")):
        if b"bb.cascades" in file.read_bytes():
            by_dir[app_dir(file, samples) or file.parent].append(file)
    totals, projects, causes = collections.Counter(), collections.defaultdict(collections.Counter), collections.Counter()
    with tempfile.TemporaryDirectory() as home:
        for directory, files in by_dir.items():
            for state, file, wrong in load(args.loader, directory, files, home):
                totals[state] += 1
                projects[Path(file).relative_to(samples).parts[0]][state] += 1
                if state == "fails":
                    causes[cause(wrong)] += 1
                if args.details:
                    print(state, Path(file).relative_to(samples), wrong, sep="\t")
    whole = sum(totals.values())
    print(f"{whole} files: {totals['renders']} render, {totals['loads']} load, {totals['fails']} fail")
    for project, count in sorted(projects.items()):
        print(f"  {project}: {count['renders']} render, {count['loads']} load, {count['fails']} fail")
    for what, count in causes.most_common(60):
        print(f"  {count:4}  {what}")
    works = 100 * (totals["renders"] + totals["loads"]) / max(1, whole)
    return 0 if works >= args.floor else 1


if __name__ == "__main__":
    sys.exit(main())
