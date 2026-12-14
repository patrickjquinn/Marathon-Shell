#!/usr/bin/env bash
# The release gate for a root image built to go to other people's phones.
#
#   check-release-image.sh ROOT.ext4 SHA256SUMS [APORT...]
#
# Fails unless:
#   - root's password field in /etc/shadow is "*" (rootfs or base confext);
#   - no authorized_keys are baked in and sshd is not preset on
#     (MARATHON_DEV_SSH_KEY was empty); with DEV_SSH_KEY=<public key>, a
#     developer image, never released: root and the user may log in with
#     that key alone, and sshd is preset on;
#   - no NetworkManager connection is baked in;
#   - /sbin/init is systemd;
#   - every file SHA256SUMS lists is a regular file beside it, not a
#     symlink, and matches its hash;
#   - each APORT named is installed at the pkgver-pkgrel of its APKBUILD in
#     packaging/packages, so no stale cached apk went in;
#   - with RELEASE_APKS=DIR (the apks this commit's CI built), every package
#     the image holds that DIR has a build of is that very build: the same
#     version and the same apk identity (scripts/ci/apk-identity). A version
#     alone can't tell two builds of one pkgrel apart.
set -uo pipefail
ROOT=${1:?usage: check-release-image.sh ROOT.ext4 SHA256SUMS [APORT...]}
SUMS=${2:?usage: check-release-image.sh ROOT.ext4 SHA256SUMS [APORT...]}
shift 2
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APORTS="$(dirname "$HERE")/packaging/packages"
CONFEXT=/usr/lib/confexts/duranium-base-config
fail=0
bad() { echo "FAIL $*"; fail=1; }
cat_img() { debugfs -R "cat $1" "$ROOT" 2> /dev/null; }
exists() { debugfs -R "stat $1" "$ROOT" 2>&1 | grep -q '^Inode:'; }

found=0
for p in /etc/shadow $CONFEXT/etc/shadow; do
    exists "$p" || continue
    found=1
    field=$(cat_img "$p" | awk -F: '$1 == "root" { print $2; n++ } END { if (n != 1) exit 1 }') ||
        { bad "shadow: $p has no single root entry"; continue; }
    if [ "$field" = '*' ]; then echo "ok   shadow: $p root field '*'"; else bad "shadow: $p root field '$field'"; fi
done
[ $found = 1 ] || bad "shadow: no /etc/shadow in the rootfs or the base confext"

if [ -n "${DEV_SSH_KEY:-}" ]; then
    for f in /usr/share/factory/root/.ssh/authorized_keys /usr/share/factory/home/user/.ssh/authorized_keys; do
        if [ "$(cat_img "$f")" = "$DEV_SSH_KEY" ]; then echo "ok   ssh: $f is the developer key"; else bad "ssh: $f is not the developer key alone"; fi
    done
    if cat_img /usr/lib/systemd/system-preset/10-marathon.preset | grep -q '^enable sshd.service'; then
        echo "ok   ssh: sshd is preset on"
    else
        bad "ssh: sshd is not preset on"
    fi
fi
keys=0
[ -z "${DEV_SSH_KEY:-}" ] || keys=dev
for d in /root/.ssh /home/user/.ssh /etc/ssh/authorized_keys.d /usr/share/factory/root/.ssh \
         $CONFEXT/etc/ssh/authorized_keys.d; do
    if exists "$d" && debugfs -R "ls $d" "$ROOT" 2> /dev/null | grep -q authorized_keys; then
        [ $keys = dev ] || { bad "ssh: authorized keys under $d"; keys=1; }
    fi
done
if [ $keys != dev ] && cat_img /usr/lib/systemd/system-preset/10-marathon.preset | grep -q '^enable sshd.service'; then
    bad "ssh: sshd is preset on"; keys=1
fi
[ $keys != 0 ] || echo "ok   ssh: no authorized keys, sshd not preset on"

nm=0
for d in /etc/NetworkManager/system-connections $CONFEXT/etc/NetworkManager/system-connections; do
    if exists "$d" && debugfs -R "ls $d" "$ROOT" 2> /dev/null | grep -q '\.nmconnection'; then
        bad "wifi: baked connection under $d"; nm=1
    fi
done
[ $nm = 1 ] || echo "ok   wifi: no baked connections"

init=$(debugfs -R "stat /usr/sbin/init" "$ROOT" 2> /dev/null | sed -n 's/^Fast link dest: "\(.*\)"$/\1/p')
case $init in
    *systemd) echo "ok   init: /usr/sbin/init -> $init" ;;
    *) bad "init: /usr/sbin/init -> '${init:-not a symlink}', not systemd" ;;
esac

dir=$(dirname "$SUMS")
[ -s "$SUMS" ] || bad "sums: $SUMS is empty"
while read -r _ name; do
    if [ -L "$dir/$name" ] || [ ! -f "$dir/$name" ]; then bad "sums: $name is not a regular file"; fi
done < "$SUMS"
if (cd "$dir" && sha256sum --quiet -c "$(basename "$SUMS")"); then
    echo "ok   sums: $(wc -l < "$SUMS") files match $(basename "$SUMS")"
else
    bad "sums: a file does not match $(basename "$SUMS")"
fi

db=$(cat_img /usr/lib/apk/db/installed)
[ -n "$db" ] || db=$(cat_img /lib/apk/db/installed)
[ -n "$db" ] || bad "packages: no apk database in the image"
for aport in "$@"; do
    # shellcheck source=/dev/null disable=SC2154 # pkgver and pkgrel come from the APKBUILD
    want=$(cd "$APORTS/$aport" && set +u && . ./APKBUILD > /dev/null 2>&1 && echo "$pkgver-r$pkgrel")
    have=$(printf '%s\n' "$db" | awk -v p="$aport" '/^P:/ { n = substr($0, 3) } /^V:/ && n == p { print substr($0, 3) }')
    if [ "$have" = "$want" ]; then echo "ok   package: $aport $have"; else bad "package: $aport is '${have:-not installed}', its aport is $want"; fi
done

if [ -n "${RELEASE_APKS:-}" ]; then
    built=0 stale=0
    while read -r name version ident; do
        have=$(printf '%s\n' "$db" | awk -v p="$name" '
            /^C:/ { c = substr($0, 3) } /^P:/ { n = substr($0, 3) }
            /^V:/ && n == p { print substr($0, 3), c }')
        [ -n "$have" ] || continue
        built=$((built + 1))
        if [ "$have" != "$version $ident" ]; then
            bad "build: $name is ${have%% *} ${have#* }, this commit's build is $version $ident"
            stale=$((stale + 1))
        fi
    done < <(find "$RELEASE_APKS" -maxdepth 1 -name '*.apk' -print0 | xargs -0 -r python3 "$HERE/ci/apk-identity")
    if [ $built -eq 0 ]; then
        bad "build: no package in the image has a build in $RELEASE_APKS"
    elif [ $stale -eq 0 ]; then
        echo "ok   build: $built packages are this commit's builds in $RELEASE_APKS"
    fi
fi

[ -z "${DEV_SSH_KEY:-}" ] || echo "DEVELOPER IMAGE: never release it"
[ $fail = 0 ] && echo "RESULT: PASS" || echo "RESULT: FAIL"
exit $fail
