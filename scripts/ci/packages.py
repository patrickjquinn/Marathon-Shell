#!/usr/bin/env python3
"""The release devices' packages as CI build groups, and each group's input key.

  packages.py devices DEVICE        DEVICE, or every release device for
                                    "all", as a JSON list
  packages.py matrix WAVE DEVICE... the groups of those devices in one wave,
                                    each once, as a GitHub matrix
  packages.py groups DEVICE         the names of DEVICE's groups
  packages.py key GROUP             GROUP's key: a hash of how stage 3 builds
                                    its labels, the files that build reads
                                    and its deps' keys
  packages.py changed DEVICE...     those whose image can differ from their
                                    last published one, in its files or in
                                    the Alpine versions it would install, as
                                    a JSON list; why, on stderr

A group is one runner's work: the build-image.sh stage-3 labels it builds
(MARATHON_ONLY_PACKAGES), in its order; build-image.sh --plan says with
which builder and settings. Wave "deps" holds the groups others build
against, "rest" the other groups without deps, and wave "2" the groups
with deps, which wait for "deps" alone. The package store keeps each
group's apks under its key, so a group whose inputs did not change is not
built again. A group of ONLY goes into the images of the devices it names
and builds as the first; the rest go into every image and build as the
Jolla's.
"""
import functools
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

CLEAN = ["scripts/qemu/lib/require-clean.sh"]
PILOT_SRC = ["crates", "apps/pilot", "apps/reef", "tools/keel-launcher"]


def device_inputs(where, soc):
    """What devices.py reads to render the device's device-profile.conf."""
    return ["tools/devices/devices.py", "devices/device.schema.json", f"devices/{where}/device.toml",
            f"socs/{soc}.toml"]


# name: (labels, source paths beside their aports and builders, deps, heavy)
GROUPS = {
    "wpewebkit": (["wpewebkit"], [], [], True),
    "linux-mt6858": (["linux-mt6858"], [], [], True),
    "qt6-qtbase": (["qt6-qtbase"], [], [], True),
    "qt6-qtdeclarative": (["qt6-qtdeclarative"], [], [], True),
    "keel-silica": (["keel-silica"], CLEAN + ["keel-silica"], [], False),
    "libcamera": (["libcamera"], [], [], False),
    "libjxl": (["libjxl0.11"], [], [], False),
    "libfprint": (["libfprint"], [], [], False),
    "tensorflow-lite": (["tensorflow-lite"], [], [], False),
    "deckard": (["deckard"], CLEAN, [], False),
    "deckard-images": (["deckard-images"], [], [], False),
    "llm-runtime": (["marathon-llm-runtime"], [], [], False),
    "modemmanager": (["modemmanager-mtk-ccci"], [], [], False),
    "mmsd-tng": (["mmsd-tng"], [], [], False),
    "geoclue": (["geoclue"], [], [], False),
    "xdg-dbus-proxy": (["xdg-dbus-proxy"], [], [], False),
    "shoal-pilotd": (["shoal-pilotd"], PILOT_SRC, [], False),
    "keel-mcp": (["keel-mcp"], PILOT_SRC, [], False),
    "marathon-gnssd": (["marathon-gnssd"], PILOT_SRC, [], False),
    "marathon-tohd": (["marathon-tohd"], PILOT_SRC, [], False),
    # Every phone's layers, and the packages that are only files.
    "base": ([
        "marathon-base-config", "marathon-plymouth-theme", "marathon-keyboard-words", "marathon-llm",
        "marathon-shipwright-apps", "marathon-phone", "marathon-android", "marathon-carrier",
        "umtp-responder", "marathon-mobile-config", "postmarketos-ui-marathon",
    ], [], [], False),
    "marathon-shell": (["marathon-shell"], None, ["keel-silica", "libcamera", "qt6-qtbase"], False),
    "shipwright-reef": (["shipwright-reef"], PILOT_SRC, ["keel-silica"], False),
    "pacific": (["pacific"], ["crates", "apps/pacific", "apps/keel-actions.service.in", "tools/keel-launcher"],
                ["wpewebkit", "libjxl", "keel-silica"], False),
    # jp2601-modem takes the Q25 modem's userspace.
    "jolla": ([
        "device-jolla-jp2601", "mt6858-platform", "jp2601-connsys-firmware", "jp2601-modem",
        "device-jolla-jp2601-marathon",
    ], device_inputs("jolla/jp2601", "mt6858") + ["packaging/packages/q25-modem"], [], False),
    "linux-zinwa-q25": (["linux-zinwa-q25"], [], [], True),
    "mesa": (["mesa"], [], [], True),
    "mt6789": (["mt6789-platform", "q25-connsys-firmware", "upower-q25"], [], [], False),
    "q25": ([
        "device-zinwa-q25", "q25-gnss-firmware", "q25-gpu-render", "q25-modem",
        "device-zinwa-q25-marathon",
    ], device_inputs("zinwa/q25", "mt6789"), [], False),
    # The MP01's kernel takes the Q25's SoC series, config and modules.
    "linux-minimal-mp01": (["linux-minimal-mp01"], ["packaging/packages/linux-zinwa-q25"], [], True),
    "mp01": (["device-minimal-mp01", "device-minimal-mp01-marathon"], device_inputs("minimal/mp01", "mt6789"),
             [], False),
    "linux-blackberry-athena": (["linux-blackberry-athena"], [], [], True),
    "athena": (["device-blackberry-athena", "device-blackberry-athena-marathon"],
               device_inputs("blackberry/athena", "sdm660"), [], False),
}
JOLLA, Q25, MP01 = RELEASE = ("jolla-jp2601", "zinwa-q25", "minimal-mp01")
# Built only when asked for by name: "all" leaves it out.
ATHENA, = BRINGUP = ("blackberry-athena",)
WHERE = {JOLLA: "jolla/jp2601", Q25: "zinwa/q25", MP01: "minimal/mp01", ATHENA: "blackberry/athena"}
ONLY = {"linux-mt6858": (JOLLA,), "libfprint": (JOLLA,), "tensorflow-lite": (JOLLA,), "jolla": (JOLLA,),
        "marathon-tohd": (JOLLA,),
        "linux-zinwa-q25": (Q25,), "mesa": (Q25, MP01), "mt6789": (Q25, MP01), "q25": (Q25,),
        "linux-minimal-mp01": (MP01,), "mp01": (MP01,),
        "linux-blackberry-athena": (ATHENA,), "athena": (ATHENA,)}
# The shell builds from the checkout but these: Markdown goes only to
# marathon-shell-doc, which no image installs, tests/ only with
# BUILD_TESTING, and the rest is image and device tooling and media.
SHELL_SKIP = (".github/", "packaging/", "docs/", "tests/", "research/", "screenshots/", "github-media/",
              "devices/", "socs/", "scripts/", "tools/devices/")


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


@functools.cache
def plan(device):
    """label: "builder env" of the first stage-3 step that builds it."""
    script = Path(__file__).resolve().parents[1] / "build-image.sh"
    out = subprocess.run(["bash", script, device, "--plan"], capture_output=True, text=True, check=True).stdout
    steps = {}
    for line in out.splitlines():
        if line.startswith("plan "):
            _, label, step = line.split(" ", 2)
            steps.setdefault(label, step)
    return steps


def shell_files():
    for line in git("ls-tree", "-r", "HEAD").splitlines():
        meta, path = line.split("\t", 1)
        if not path.startswith(SHELL_SKIP) and not path.endswith(".md"):
            yield path, meta.split()[2]


def key(name):
    labels, paths, deps, _ = GROUPS[name]
    steps = plan(devices_of(name)[0])
    h = hashlib.sha256(name.encode())
    builders = []
    for label in labels:
        if label not in steps:
            sys.exit(f"packages.py: stage 3 does not build {label} for {devices_of(name)[0]}")
        h.update(f"{label} {steps[label]}\n".encode())
        builders.append(steps[label].split()[0])
    for path in [f"packaging/packages/{label}" for label in labels] + sorted(set(builders)) + (paths or []):
        h.update(f"{path} {git('rev-parse', f'HEAD:{path}').strip()}\n".encode())
    if paths is None:
        for path, blob in shell_files():
            h.update(f"{path} {blob}\n".encode())
    for dep in deps:
        h.update(f"dep {dep} {key(dep)}\n".encode())
    return h.hexdigest()[:16]


# Read by no image build.
NO_IMAGE = ("docs/", "tests/", "research/", "screenshots/", "github-media/")


def affects(path, device):
    """Whether a change to path can change device's image. Unknown paths can."""
    def under(roots):
        return any(path == r or path.startswith(r.rstrip("/") + "/") for r in roots)
    if path.startswith(NO_IMAGE) or path.endswith(".md"):
        return False
    own, other = set(), set()
    for n, (labels, paths, _, _) in GROUPS.items():
        inputs = [f"packaging/packages/{label}" for label in labels] + (paths or [])
        (own if device in devices_of(n) else other).update(inputs)
    if under(own) or under([f"devices/{WHERE[device]}"]):
        return True
    return not (under(other) or under(["devices/"]))


def changed(device):
    """Why device's image can differ from its newest published one, or None."""
    tags = [t for t in git("tag", "-l", f"{device}-*").split() if re.fullmatch(rf"{device}-\d{{8}}", t)]
    if not tags:
        return "no published image"
    tag = max(tags)
    base = git("rev-list", "-n1", tag).strip()
    if subprocess.run(["git", "merge-base", "--is-ancestor", base, "HEAD"]).returncode:
        return f"{tag} is not in this commit's history"
    hits = [f for f in git("diff", "--name-only", base, "HEAD").splitlines() if affects(f, device)]
    if hits:
        return f"{len(hits)} changed files since {tag}, such as {hits[0]}"
    return drift(tag, base)


# mkosi's postmarketOS repositories (packaging/pipeline-patches/mkosi/0002).
REPOS = [f"https://dl-cdn.alpinelinux.org/alpine/edge/{r}" for r in ("main", "community", "testing")] + \
    [f"https://mirror.nura.eco/postmarketos/{r}" for r in ("extra-repos/systemd/main", "main")]


def drift(tag, base):
    """Why Alpine and postmarketOS would now install other versions than the
    image of tag did (its record in the ci-images release), or None."""
    record = f"{tag}-{base[:12]}.txt"
    got = subprocess.run(["gh", "release", "download", "ci-images", "-p", record, "-O", "-"],
                         capture_output=True, text=True)
    if got.returncode or not got.stdout.strip():
        return f"no package record of {tag}"
    old, local = {}, set()
    for line in got.stdout.splitlines():
        name, version, *mark = line.split()
        old[name] = version
        if mark == ["local"]:
            local.add(name)
    engine = "docker" if shutil.which("docker") else "podman"
    repos = [a for r in REPOS for a in ("-X", r)]
    script = ('apk add --quiet --initdb --root /r --arch aarch64 && exec apk add --simulate --allow-untrusted '
              '--no-cache --root /r --arch aarch64 "$@"')
    sim = subprocess.run([engine, "run", "--rm", "docker.io/library/alpine:edge", "sh", "-c", script, "sh",
                          *repos, *sorted(set(old) - local)], capture_output=True, text=True)
    new = dict(re.findall(r"^\(\s*\d+/\d+\) Installing (\S+) \((\S+)\)$", sim.stdout, re.M))
    if sim.returncode or not new:
        return f"apk could not resolve {tag}'s packages: {(sim.stderr or sim.stdout).strip()[-200:]}"
    # Packages the image did not install (install_if, later removed) don't count.
    moved = sorted(f"{n} {v} -> {new.get(n, 'gone')}" for n, v in old.items() if n not in local and new.get(n) != v)
    return f"{len(moved)} Alpine packages moved since {tag}, such as {moved[0]}" if moved else None


def devices_of(name):
    return ONLY.get(name, RELEASE + BRINGUP)


def wave(name):
    if GROUPS[name][2]:
        return "2"
    return "deps" if any(name in g[2] for g in GROUPS.values()) else "rest"


def main():
    cmd, args = sys.argv[1] if len(sys.argv) > 1 else "", sys.argv[2:]
    if cmd == "devices" and len(args) == 1:
        print(json.dumps(list(RELEASE) if args[0] == "all" else args))
    elif cmd == "matrix" and len(args) >= 2:
        want = set(args[1:])
        include = [{"group": n, "labels": " ".join(g[0]), "deps": " ".join(g[2]), "heavy": g[3],
                    "device": devices_of(n)[0]}
                   for n, g in GROUPS.items() if wave(n) == args[0] and want & set(devices_of(n))]
        print(json.dumps({"include": include}))
    elif cmd == "groups" and len(args) == 1:
        print(" ".join(n for n in GROUPS if args[0] in devices_of(n)))
    elif cmd == "key" and len(args) == 1:
        print(key(args[0]))
    elif cmd == "changed" and args:
        build = []
        for device in args:
            why = changed(device)
            print(f"{device}: {why or 'unchanged since its last published image; not built'}", file=sys.stderr)
            build += [device] if why else []
        print(json.dumps(build))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
