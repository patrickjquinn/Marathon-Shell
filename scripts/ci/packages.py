#!/usr/bin/env python3
"""The release devices' packages as CI build groups, and each group's input key.

  packages.py matrix 1|2 DEVICE  DEVICE's groups of one wave, as a GitHub matrix
  packages.py groups DEVICE      the names of DEVICE's groups
  packages.py key GROUP     GROUP's key: a hash of the git trees it builds
                            from, its build scripts and its deps' keys

A group is one runner's work: the build-image.sh stage-3 labels it builds
(MARATHON_ONLY_PACKAGES), in its order. Wave 2 builds against wave 1's
apks. The package store keeps each group's apks under its key, so a group
whose inputs did not change is not built again. A group of ONLY goes into
the images of the devices it names alone and builds as the first; the rest
go into every image and build as the Jolla's.
"""
import hashlib
import json
import subprocess
import sys

LIB = "scripts/qemu/lib/"
AP = [LIB + "build-aport-apk.sh"]
PILOT_SRC = [LIB + "build-pilot-apk.sh", "crates", "apps/pilot", "apps/reef", "tools/keel-launcher"]

# name: (labels, source paths beside their aports, deps, heavy)
GROUPS = {
    "wpewebkit": (["wpewebkit"], AP, [], True),
    "linux-mt6858": (["linux-mt6858"], AP, [], True),
    "qt6-qtbase": (["qt6-qtbase"], AP, [], True),
    "qt6-qtdeclarative": (["qt6-qtdeclarative"], AP, [], True),
    "keel-silica": (["keel-silica"], [LIB + "build-keel-silica-apk.sh", LIB + "require-clean.sh",
                                      "keel-silica"], [], False),
    "libcamera": (["libcamera"], AP, [], False),
    "libjxl": (["libjxl0.11"], AP, [], False),
    "libfprint": (["libfprint"], AP, [], False),
    "tensorflow-lite": (["tensorflow-lite"], AP, [], False),
    "deckard": (["deckard"], [LIB + "build-deckard-apk.sh", LIB + "require-clean.sh"], [], False),
    "deckard-images": (["deckard-images"], AP, [], False),
    "llm-runtime": (["marathon-llm-runtime"], AP, [], False),
    "modemmanager": (["modemmanager-mtk-ccci"], AP, [], False),
    "mmsd-tng": (["mmsd-tng"], AP, [], False),
    "shoal-pilotd": (["shoal-pilotd"], PILOT_SRC, [], False),
    "keel-mcp": (["keel-mcp"], PILOT_SRC, [], False),
    "marathon-gnssd": (["marathon-gnssd"], PILOT_SRC, [], False),
    "small": ([
        "marathon-base-config", "marathon-plymouth-theme", "marathon-keyboard-words",
        "marathon-llm", "marathon-shipwright-apps", "device-jolla-jp2601", "marathon-carrier", "marathon-phone",
        "marathon-android",
        "mt6858-platform", "jp2601-connsys-firmware", "jp2601-modem", "umtp-responder",
        "postmarketos-ui-marathon", "device-jolla-jp2601-marathon",
    ], AP + [LIB + f"build-{b}-apk.sh" for b in (
        "marathon-base-config", "marathon-plymouth-theme", "postmarketos-ui-marathon",
        "device-marathon")] + ["tools/devices", "devices",
                               "packaging/packages/q25-modem/q25-modem-init",
                               "packaging/packages/q25-modem/q25-modem-sim-watch"], [], False),
    "marathon-shell": (["marathon-shell"], None, ["keel-silica", "libcamera", "qt6-qtbase"], False),
    "shipwright-reef": (["shipwright-reef"], PILOT_SRC, ["keel-silica"], False),
    "pacific": (["pacific"], [LIB + "build-pacific-apk.sh", "crates", "apps/pacific",
                              "apps/keel-actions.service.in", "tools/keel-launcher"],
                ["wpewebkit", "libjxl", "keel-silica"], False),
    "linux-zinwa-q25": (["linux-zinwa-q25"], AP, [], True),
    "mesa": (["mesa"], AP, [], True),
    "q25": ([
        "device-zinwa-q25", "q25-connsys-firmware", "q25-gnss-firmware", "q25-gpu-render",
        "q25-modem", "upower-q25", "mt6789-platform", "device-zinwa-q25-marathon",
    ], AP + [LIB + "build-device-marathon-apk.sh", "tools/devices", "devices"], [], False),
    # The MP01's kernel takes the Q25's SoC series, config and modules.
    "linux-minimal-mp01": (["linux-minimal-mp01"], AP + ["packaging/packages/linux-zinwa-q25"], [], True),
    "mp01": ([
        "device-minimal-mp01", "mt6789-platform", "q25-connsys-firmware", "device-minimal-mp01-marathon",
    ], AP + [LIB + "build-device-marathon-apk.sh", "tools/devices", "devices"], [], False),
}
JOLLA, Q25, MP01 = "jolla-jp2601", "zinwa-q25", "minimal-mp01"
ONLY = {"linux-mt6858": (JOLLA,), "libfprint": (JOLLA,), "tensorflow-lite": (JOLLA,), "small": (JOLLA,),
        "linux-zinwa-q25": (Q25,), "mesa": (Q25, MP01), "q25": (Q25,),
        "linux-minimal-mp01": (MP01,), "mp01": (MP01,)}
# What every group builds through, beside its own builder.
COMMON = ["scripts/build-image.sh", LIB + "setup-trees.sh", LIB + "check-host.sh"]


def git_tree(path):
    return subprocess.run(["git", "rev-parse", f"HEAD:{path}"], capture_output=True,
                          text=True, check=True).stdout.strip()


def source_paths(name):
    labels, paths, _, _ = GROUPS[name]
    if paths is None:
        # The shell builds from the whole checkout but packaging/ (its
        # builder among it).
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


def for_device(name, device):
    return device in ONLY.get(name, (device,))


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "matrix":
        wave, device = sys.argv[2:4]
        include = [{"group": n, "labels": " ".join(g[0]), "deps": " ".join(g[2]), "heavy": g[3],
                    "device": ONLY.get(n, (JOLLA,))[0]}
                   for n, g in GROUPS.items()
                   if (wave == "2") == bool(g[2]) and for_device(n, device)]
        print(json.dumps({"include": include}))
    elif cmd == "groups":
        print(" ".join(n for n in GROUPS if for_device(n, sys.argv[2])))
    elif cmd == "key":
        print(key(sys.argv[2]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
