#!/usr/bin/env python3
"""The Jolla Phone's packages as CI build groups, and each group's input key.

  packages.py matrix 1|2    the groups of one wave, as a GitHub matrix
  packages.py groups        every group's name
  packages.py key GROUP     GROUP's key: a hash of the git trees it builds
                            from, its build scripts and its deps' keys

A group is one runner's work: the build-image.sh stage-3 labels it builds
(MARATHON_ONLY_PACKAGES), in its order. Wave 2 builds against wave 1's
apks. The package store keeps each group's apks under its key, so a group
whose inputs did not change is not built again.
"""
import hashlib
import json
import subprocess
import sys

PILOT_SRC = ["crates", "apps/pilot", "apps/reef", "tools/keel-launcher"]

# name: (labels, extra source paths, deps, heavy)
GROUPS = {
    "wpewebkit": (["wpewebkit"], [], [], True),
    "linux-mt6858": (["linux-mt6858"], [], [], True),
    "keel-silica": (["keel-silica"], ["keel-silica"], [], False),
    "libcamera": (["libcamera"], [], [], False),
    "libjxl": (["libjxl0.11"], [], [], False),
    "libfprint": (["libfprint"], [], [], False),
    "deckard": (["deckard"], [], [], False),
    "deckard-images": (["deckard-images"], [], [], False),
    "llm-runtime": (["marathon-llm-runtime"], [], [], False),
    "modemmanager": (["modemmanager-mtk-ccci"], [], [], False),
    "shoal-pilotd": (["shoal-pilotd"], PILOT_SRC, [], False),
    "keel-mcp": (["keel-mcp"], PILOT_SRC, [], False),
    "marathon-gnssd": (["marathon-gnssd"], PILOT_SRC, [], False),
    "small": ([
        "marathon-base-config", "marathon-plymouth-theme", "marathon-keyboard-words",
        "marathon-llm", "marathon-shipwright-apps", "device-jolla-jp2601", "marathon-carrier",
        "mt6858-platform", "jp2601-connsys-firmware", "jp2601-modem", "umtp-responder",
        "postmarketos-ui-marathon", "device-jolla-jp2601-marathon",
    ], ["tools/devices", "devices"], [], False),
    "marathon-shell": (["marathon-shell"], None, ["keel-silica", "libcamera"], False),
    "shipwright-reef": (["shipwright-reef"], PILOT_SRC, ["keel-silica"], False),
    "pacific": (["pacific"], ["crates", "apps/pacific", "apps/keel-actions.service.in",
                              "tools/keel-launcher"], ["wpewebkit", "libjxl", "keel-silica"], False),
}
COMMON = ["scripts/build-image.sh", "scripts/qemu/lib"]


def git_tree(path):
    return subprocess.run(["git", "rev-parse", f"HEAD:{path}"], capture_output=True,
                          text=True, check=True).stdout.strip()


def source_paths(name):
    labels, paths, _, _ = GROUPS[name]
    if paths is None:
        # The shell builds from the whole checkout but packaging/.
        top = subprocess.run(["git", "ls-tree", "--name-only", "HEAD"], capture_output=True,
                             text=True, check=True).stdout.split()
        paths = [p for p in top if p not in (".github", "packaging")]
    return COMMON + [f"packaging/packages/{label}" for label in labels] + paths


def key(name):
    h = hashlib.sha256(name.encode())
    for path in source_paths(name):
        h.update(f"{path} {git_tree(path)}\n".encode())
    for dep in GROUPS[name][2]:
        h.update(f"dep {dep} {key(dep)}\n".encode())
    return h.hexdigest()[:16]


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "matrix":
        wave = sys.argv[2]
        include = [{"group": n, "labels": " ".join(g[0]), "deps": " ".join(g[2]), "heavy": g[3]}
                   for n, g in GROUPS.items() if (wave == "2") == bool(g[2])]
        print(json.dumps({"include": include}))
    elif cmd == "groups":
        print(" ".join(GROUPS))
    elif cmd == "key":
        print(key(sys.argv[2]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
