#!/usr/bin/env bash
# While Alpine edge is between libxml2 sonames (#517): build libxml2-compat2
# (libxml2.so.2) into DIR, where the image bake finds it, and rebuild the
# local alpine:edge that every package build runs in with it installed, so
# edge packages still linked to libxml2.so.2 resolve. Remove, with the
# aport, once nothing in edge depends on so:libxml2.so.2.
#
#   alpine-compat.sh DIR     (in scripts/ci/in-fedora.sh; CONTAINER_ENGINE=docker
#                            for the CI job that runs its build in docker)
set -euo pipefail
dir=${1:?usage: $0 DIR}
engine=${CONTAINER_ENGINE:-podman}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$engine" pull -q docker.io/library/alpine:edge >/dev/null
"$engine" run --rm -e TMPDIR=/root -v "$PWD/packaging/packages/libxml2-compat2:/aport:ro,z" -v "$work:/out:z" \
    docker.io/library/alpine:edge sh -euc '
        apk add --no-cache --quiet abuild build-base
        mkdir -p /root/.abuild
        abuild-keygen -a -n -q
        cp /root/.abuild/*.rsa.pub /etc/apk/keys/
        printf "PACKAGER_PRIVKEY=%s\nREPODEST=/root/packages\n" "$(ls /root/.abuild/*.rsa)" > /etc/abuild.conf
        mkdir -p /work/libxml2-compat2
        cp -r /aport/. /work/libxml2-compat2/
        cd /work/libxml2-compat2
        abuild -F -r
        cp /root/packages/*/*/libxml2-compat2-*.apk /out/'
apk=$(ls "$work"/libxml2-compat2-*.apk)
cp "$apk" "$dir/"
cp "$apk" "$work/compat.apk"
printf '%s\n' 'FROM docker.io/library/alpine:edge' 'COPY compat.apk /tmp/compat.apk' \
    'RUN apk add --no-cache --allow-untrusted /tmp/compat.apk && rm /tmp/compat.apk' > "$work/Containerfile"
"$engine" build -q --network host -f "$work/Containerfile" -t docker.io/library/alpine:edge "$work"
echo "alpine-compat: $(basename "$apk") in $dir and in the local alpine:edge"
