#!/usr/bin/env bash
# bootstrap.sh — clone upstream postmarketos/duranium at the pinned
# merge-base commit and apply Marathon's local divergence as a series
# of git-am patches, plus a pinned mkosi checkout beside it.
#
# Why this layout (instead of a Marathon-owned duranium fork): patches
# in packaging/ keep the upstream relationship visible. Cost: when
# upstream drifts past the pinned commit, patches may need rebasing.
#
# Usage:
#   ./bootstrap.sh [DEST_DIR]
#
# DEST_DIR defaults to $MARATHON_BUILD_DIR, else ~/.cache/marathon-build,
# the tree scripts/build-image.sh builds from.

set -euo pipefail

UPSTREAM="https://gitlab.postmarketos.org/postmarketOS/duranium.git"
# Last commit on upstream main where Marathon's patch series cleanly
# applies. Bump after a successful rebase.
PINNED_COMMIT="394290c68276e07cc1de326e60d467ee603a920c"

MKOSI_UPSTREAM="https://github.com/systemd/mkosi.git"
# Last mkosi commit Marathon's pipeline was validated against (r180
# image build, 2026-06-19). mkosi master moves fast and breaks our
# config periodically; pin here. mkosi/*.patch are upstream fixes
# applied on top of the pin.
MKOSI_COMMIT="dc801b00a3c8b77c7ad0a5ea6dd684ea3c689546"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST_DIR="${1:-${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}}"
DURANIUM_DIR="$DEST_DIR/duranium"
MKOSI_DIR="$DEST_DIR/mkosi-src"

# Idempotent: an already-bootstrapped tree is left alone so callers
# (scripts/qemu/lib/setup-trees.sh) can invoke this unconditionally. A
# directory that exists but is NOT a bootstrapped tree is still an error
# — that state is ambiguous and clobbering it would lose work.
#
# The marker is a patch commit subject in git log. A file marker will not
# do: setup-trees.sh rsyncs marathon-extras/ into the tree separately, so
# its presence says nothing about whether git am ever ran.
# No pipe into grep -q here: this script runs under `set -o pipefail`, and
# grep -q exits at the first match, so git takes SIGPIPE and the pipeline
# reports failure even on a successful match. Substring-match instead.
SKIP_DURANIUM=0
if [ -d "$DURANIUM_DIR" ]; then
    DURANIUM_SUBJECTS="$(git -C "$DURANIUM_DIR" log --format=%s -n 60 2>/dev/null || true)"
    # Match the subject of the HIGHEST-numbered patch, not a fixed early one.
    # This used to hard-code patch 0007's subject, so a tree bootstrapped
    # before a later patch existed reported "already bootstrapped" forever and
    # silently never received it -- verified: existing trees here were missing
    # both 0016 (systemd-ukify) and 0017 (NetworkManager-config-initrd) while
    # this said they were up to date. CI never saw it because its runner is
    # always a fresh clone.
    NEWEST_PATCH="$(ls "$SCRIPT_DIR"/[0-9]*.patch 2>/dev/null | sort | tail -1)"
    NEWEST_SUBJECT="$(sed -n 's/^Subject: \[PATCH[^]]*\] //p' "$NEWEST_PATCH" | head -1)"
    case "$DURANIUM_SUBJECTS" in
        *"$NEWEST_SUBJECT"*)
            echo "==> $DURANIUM_DIR already bootstrapped (through: $NEWEST_SUBJECT) — skipping"
            SKIP_DURANIUM=1
            ;;
        *"synthesize /boot/loader/entries"*)
            echo "error: $DURANIUM_DIR has Marathon patches but is MISSING newer ones" >&2
            echo "       (newest expected: $NEWEST_SUBJECT)." >&2
            echo "       Move or delete the tree, then re-run to pick them up." >&2
            exit 1
            ;;
        *)
            echo "error: $DURANIUM_DIR exists but has no Marathon patches applied." >&2
            echo "       Move or delete it, then re-run." >&2
            exit 1
            ;;
    esac
fi
SKIP_MKOSI=0
NEWEST_MKOSI_PATCH="$(ls "$SCRIPT_DIR"/mkosi/*.patch | sort | tail -1)"
NEWEST_MKOSI_SUBJECT="$(sed -n 's/^Subject: \[PATCH[^]]*\] //p' "$NEWEST_MKOSI_PATCH" | head -1)"
if [ -d "$MKOSI_DIR" ]; then
    MKOSI_SUBJECTS="$(git -C "$MKOSI_DIR" log --format=%s "$MKOSI_COMMIT"..HEAD 2>/dev/null || true)"
    if [ ! -x "$MKOSI_DIR/bin/mkosi" ]; then
        echo "error: $MKOSI_DIR exists but has no bin/mkosi." >&2
        exit 1
    fi
    case "$MKOSI_SUBJECTS" in
        *"$NEWEST_MKOSI_SUBJECT"*)
            echo "==> $MKOSI_DIR already present — skipping"
            SKIP_MKOSI=1
            ;;
        *)
            if [ -n "$MKOSI_SUBJECTS" ] || [ "$(git -C "$MKOSI_DIR" rev-parse HEAD)" != "$MKOSI_COMMIT" ]; then
                echo "error: $MKOSI_DIR is not at $MKOSI_COMMIT and lacks mkosi/*.patch." >&2
                echo "       Move or delete it, then re-run." >&2
                exit 1
            fi
            SKIP_MKOSI=2
            ;;
    esac
fi

mkdir -p "$DEST_DIR"
if [ "$SKIP_DURANIUM" = "0" ]; then
echo "==> cloning upstream duranium into $DURANIUM_DIR"
git clone "$UPSTREAM" "$DURANIUM_DIR"

cd "$DURANIUM_DIR"
echo "==> checking out pinned commit $PINNED_COMMIT"
git checkout "$PINNED_COMMIT"

# Configure a local identity so git am can apply patches without
# inheriting the developer's name. The patches carry their own author
# headers; the committer just needs valid name + email set.
if ! git config user.email >/dev/null 2>&1; then
    git config user.email "marathon-bootstrap@localhost"
    git config user.name  "Marathon Bootstrap"
fi

echo "==> applying $(ls "$SCRIPT_DIR"/*.patch | wc -l) patches"
git am "$SCRIPT_DIR"/*.patch
fi

if [ "$SKIP_MKOSI" = "0" ]; then
echo "==> cloning mkosi into $MKOSI_DIR"
git clone "$MKOSI_UPSTREAM" "$MKOSI_DIR"
cd "$MKOSI_DIR"
echo "==> checking out pinned mkosi commit $MKOSI_COMMIT"
git checkout "$MKOSI_COMMIT"
fi
if [ "$SKIP_MKOSI" != "1" ]; then
cd "$MKOSI_DIR"
if ! git config user.email >/dev/null 2>&1; then
    git config user.email "marathon-bootstrap@localhost"
    git config user.name  "Marathon Bootstrap"
fi
echo "==> applying $(ls "$SCRIPT_DIR"/mkosi/*.patch | wc -l) mkosi patches"
git am "$SCRIPT_DIR"/mkosi/*.patch
fi

cd "$DEST_DIR"
echo "==> next steps:"
echo "   1. Populate \$HOME/.marathon-secrets/ with SKYZMTGV.nmconnection.raw"
echo "      and ensure ~/.ssh/id_ed25519.pub exists."
echo "   2. Build per docs/BUILDING.md."
echo "==> done."
echo "   duranium tree:  $DURANIUM_DIR (at $PINNED_COMMIT + Marathon patches)"
echo "   mkosi source:   $MKOSI_DIR (at $MKOSI_COMMIT + mkosi/*.patch)"
