# Releasing Marathon OS

A release puts one build of a device's image in three places, together:

1. **Marathon-Shell's GitHub Releases:** `<device>-<version>`, the image
   for a fresh install, with its checksums and notes.
2. **marathon-updates:**
   - the OTA feed `<channel>/<image id>` ([OTA.md](OTA.md#hosting-github-releases));
   - the install release `<device>/<version>`, which `scripts/flash/q25-install`
     downloads.
3. **Reef's app catalogue:** the `apps/<arch>` release and
   `site/reef/<arch>/catalogue-full.json` on marathon-updates
   ([reef/marathon-catalogue.md](reef/marathon-catalogue.md)), built from the
   same shell package as the image.

A phone installed fresh and a phone updated over the air then run the same
build with the same app updates. Never publish one part without the others.

## Rules

- **Build only on the maintainer's go.** Merging is fine at any time; image
  builds and `image.yml` runs wait for the go.
- **One heavy build at a time** on the build host. Take the host's
  heavy-build lock with `flock` around every image, kernel or cargo build.
- **Device-test the exact artifact.** Install the feed's own payload over the
  air on the device, from a local copy of the feed (step 5), before anything
  is published. Checksums are not a test.
- **Test channel first.** Every update goes to `test/<image id>` and soaks
  there. Stable gets it only after the maintainer confirms. The install
  releases stay pre-releases until then.
- **No developer access in a release.** Build with `MARATHON_DEV_SSH_KEY=`
  (empty). `marathon-ota` refuses an image that trusts a builder's key, and
  `scripts/check-release-image.sh` is the gate.
- **The local feed directory is the release's mirror.** `marathon-ota`
  deletes from GitHub every asset that the local feed lacks. Make the mirror
  equal to GitHub before every publish (step 6).

## Where each device's release goes

| Device | Marathon-Shell release | OTA feeds | Install release |
|---|---|---|---|
| Zinwa Q25 | `zinwa-q25-<v>` | `test/zinwa-q25_marathon_edge`, `stable/zinwa-q25_marathon_edge` | `zinwa-q25/<v>` |
| Jolla Phone (JP2601) | `jolla-jp2601-<v>` | `test/jolla-jp2601_marathon_edge`, `stable/jolla-jp2601_marathon_edge` | `jolla-jp2601/<v>` |

Images are built for `stable` (`MARATHON_OTA_CHANNEL`, the default). Settings
> Software updates > Developer updates moves a phone to the test feed
([OTA.md](OTA.md#shell-and-settings)). The Jolla's root sits on a userdata
carrier, like the Q25's, so its image carries
`packaging/ota/carrier/sysupdate.d` and reads
`<channel>/jolla-jp2601_marathon_edge`.

A Marathon-Shell release carries the install image itself
(`*.userdata.img.zst`, under 2 GiB) plus the small files. The Q25 releases
26112402 to 26120201 were added later and link to the image on
marathon-updates instead.

A Jolla install is the userdata image and `boot-uboot-jp2601.img`,
Marathon's U-Boot as a boot image for `boot_b`. Releases up to 26121502
carry only the userdata image.

## 1. Freeze

- Merge everything the release carries, including the deckard and
  deckard-images bump. Note main's commit: both images build from it.
- Pick the version floor. Each image's `IMAGE_VERSION` must be newer than
  anything a phone runs, local test builds included: check
  `/usr/lib/os-release` on every test phone.
- Write the notes per device: a lead paragraph, then `- ` items, the format
  `marathon-ota --notes` turns into Settings' "What's new". Plain words, what
  changed for the person holding the phone.

## 2. Disk

| What | Size |
|---|---|
| Q25 build: mkosi workspace (`$XDG_CACHE_HOME/mkosi`) and `mkosi.output` | about 9 GiB, peak |
| Q25 output (`Q25_IMAGE_OUT`): root, userdata image, both compressed | about 11 GiB (the roots are sparse 8 GiB files holding about 3.5 GiB) |
| Jolla CI artifacts, plus the root unpacked for `marathon-ota` | about 4 GiB, plus 3.5 GiB |
| Each feed version kept locally | about 1.9 GiB |

- Build on an internal disk: `build-image.sh` refuses a build tree, mkosi
  workspace or apk work directory on a USB or removable disk, and the Q25
  build checks they have room before it starts. Only `Q25_IMAGE_OUT`, where
  the finished images land, may be elsewhere.
- Remove the previous version's trees from `mkosi.output` with
  `podman unshare rm -rf` (they are owned by a subuid).
- Once an upload is checked on GitHub (step 7), delete the local image files
  for that version.

## 3. Build the Q25 (local)

CI builds it as it builds the Jolla (step 4, `-f device=zinwa-q25`), with
`u-boot-q25.bin` and `gimme-uboot.py` in a fourth artifact. To build it
here instead, from a worktree at the frozen commit:

```sh
export MARATHON_BUILD_DIR=<build dir> XDG_CACHE_HOME=<cache on an internal disk> \
    MARATHON_APK_WORK_DIR=<apk work dir> Q25_IMAGE_OUT=<output dir> \
    Q25_CONNSYS_FIRMWARE_DIR=<stock CONNSYS firmware> \
    MARATHON_DEV_SSH_KEY= MARATHON_OTA_CHANNEL=stable Q25_NO_SPACE_CHECK=1
export DECKARD_BUILD_DIR=$MARATHON_BUILD_DIR PILOT_BUILD_DIR=$MARATHON_BUILD_DIR \
    PACIFIC_BUILD_DIR=$MARATHON_BUILD_DIR
flock "$HEAVY_BUILD_LOCK" bash scripts/build-zinwa-q25-image.sh --bump
```

- **Packages CI already built.** Put CI's builds of this commit in place
  instead of building them again:
  `scripts/ci/fetch-packages "$MARATHON_BUILD_DIR/duranium/mkosi.packages" --wait`.
  It compares each apk's identity, not its name, because one pkgver-pkgrel
  can be built from different sources: a cached apk of the same name was
  once a days-old shell.
- **Watch the disk.** With `Q25_NO_SPACE_CHECK`, run a guard that kills the
  build's process group and stops its `alpine:edge` containers when the disk
  runs low. Don't use `pkill -f`: it matches the guard itself.
- **Output** in `$Q25_IMAGE_OUT`:
  - `q25-duranium-<date>-<rev>.ext4` and its `.ext4.zst`;
  - `.userdata.img` and its `.userdata.img.zst`;
  - `u-boot-q25.bin` and `gimme-uboot.py`;
  - `.SHA256SUMS`;
  - `zinwa-q25_marathon_edge/zinwa-q25_marathon_edge_<IMAGE_VERSION>.ext4`, a
    hard link to the root under the name the feed wants.
- **The userdata image** needs e2fsprogs newer than 1.47.3, so it is made in
  podman (`PODMAN`).

Gate it. `RELEASE_APKS` is a directory of CI's builds for this commit (the
store's tars, untarred); the gate then checks that each package the image
holds is that very build, not only its version:

```sh
sudo RELEASE_APKS=<CI's apks> scripts/check-release-image.sh "$Q25_IMAGE_OUT"/<name>.ext4 "$Q25_IMAGE_OUT"/<name>.SHA256SUMS \
    linux-zinwa-q25 device-zinwa-q25-marathon q25-modem q25-connsys-firmware libcamera \
    marathon-shell pacific shipwright-reef keel-silica deckard shoal-pilotd wpewebkit \
    marathon-base-config postmarketos-ui-marathon
```

## 4. Build the Jolla or the Q25 (CI)

```sh
gh workflow run image.yml -R patrickjquinn/Marathon-Shell --ref main \
    -f device=jolla-jp2601 -f after=<newest IMAGE_VERSION a phone runs>
```

Without `device` (or with `all`) the run builds every release device's
image whose inputs changed since its last published image (pass
`-f skip_unchanged=false` for all of them); `after` then applies to each.

- **Packages.** They come from the `ci-packages` store, and a group that
  didn't change is not built again.
- **The image job** runs the same release gate. Its `gate.txt` (in the
  `.SHA256SUMS` artifact) names the image, `IMAGE_VERSION` and commit.
- **Download** the three artifacts with `gh run download <run> -n <name>`
  (four for the Jolla: `boot-uboot-jp2601.img` too).
- **A developer image** for a test phone: `-f dev_ssh_key="$(cat ~/.ssh/id_ed25519.pub)"`
  (the public key only) gives root and the user key-only SSH. Its artifacts
  end in `-DEVELOPER` and its gate checks for that key instead of none.
  Never release or publish one.
- **The Minimal Phone MP01** (`-f device=minimal-mp01`) has no release lane
  yet: build it with `dev_ssh_key`. It adds the sparse `.userdata.img` and
  U-Boot's `boot-uboot-mp01.img` for `scripts/flash/flash-minimal-mp01.sh`
  (`devices/minimal/mp01/FLASHING.md`).
- **For `marathon-ota`,** unpack the root sparse under the feed's name:

```sh
mkdir -p <dir>/jolla-jp2601_marathon_edge
zstd -d --sparse <name>.ext4.zst -o <dir>/jolla-jp2601_marathon_edge/jolla-jp2601_marathon_edge_<v>.ext4
```

## 5. Device test, over the air, from a local feed

Publish into a fresh local feed directory, signed with the release key. Don't
pass `--github` yet:

```sh
scripts/ota/marathon-ota publish --image-dir <dir>/<image id> --version <v> \
    --feed <feeds>/test --gnupghome ~/.marathon-secrets/ota/gnupg --notes notes.txt
cd <feeds>/test && python3 -m http.server 8080 --bind <host address>
```

This directory is also what goes to GitHub in step 6, so the phone tests the
very bytes users download.

On the phone, as root, point the image's transfers at it. `/run` is gone at
the next boot:

```sh
mkdir -p /run/sysupdate.d
for t in /usr/lib/sysupdate.d/*.transfer; do
    sed 's#https://github.com/patrickjquinn/marathon-updates/releases/download/[a-z]*#http://<host address>:8080#' \
        "$t" > "/run/sysupdate.d/${t##*/}"
done
```

A release image waits at the PIN for ever, with no network: the Jolla
boots behind it, but starts its Wi-Fi only once the PIN is in. With nobody at the phone, test in this order:

- **A developer image of the same commit first** (step 4): it starts without
  `/home` three minutes after the PIN is asked for, and its key logs in over
  Wi-Fi.
- **Then the release image,** once the developer image has restarted
  unattended. The phone needs root's key from an earlier developer image,
  which updates carry over. After the install, run `q25-root-install arm`
  (`marathon-carrier-root-install arm`) and copy the new
  `marathon-<name>-b-*+3.conf` entry to `marathon-<name>-c-once+1.conf`, with
  `marathon.unattended=1` added to its options, a `version` newer than the
  others', and its own name: `sync-boot` rewrites a `-b-` entry and restarts
  to the PIN. Delete it after the test.
- **Never the last phone you can reach.** Say what brings it back before
  restarting it, and have seen that work.

1. Settings > Software updates > Check, then install and restart.
2. The phone asks for the PIN at the boot splash.
3. Check that `IMAGE_VERSION` in `/usr/lib/os-release` is the new version and
   that the boot was blessed.
4. Run the smoke checklist. Every item must pass on every device:
   - **Sound:** plays, and the mute and volume toggles work;
   - **Fingerprint:** unlock;
   - **Android:** an app opens, scrolls and signs in; video plays in one;
   - **Camera:** opens;
   - **Push:** notifications arrive;
   - **Keyboard:** typing works;
   - **Power:** `scripts/power/power-check <phone> --minutes 10`, unplugged
     with the screen off ([OTA.md](OTA.md#before-publishing-the-power-check));
     on the Q25, standby `chg_mA` at or under about 25 mA;
   - **Basics on a SIM phone:** calls in and out, SMS, mobile data and Wi-Fi.

A failure stops the release. Fix it on main and build again.

## 6. Publish to the test channel

Do all of this in one sitting, in this order:

1. **OTA feed.** Push the tested feed directory:

   ```sh
   scripts/ota/marathon-ota github-sync --feed <feeds>/test --image-id <image id> \
       --github patrickjquinn/marathon-updates --channel test
   ```

   The test feed keeps only what the local directory holds, so the version it
   replaces goes. A new feed (the Jolla's first) is created as a pre-release.
   Then check it the way a phone would:
   `scripts/ota/check-feed q25 <older version> --url https://github.com/patrickjquinn/marathon-updates/releases/download/test`.
   `check-feed` knows the Q25 and the Pi, not carrier devices.
2. **Install release** on marathon-updates, `<device>/<v>`, as a
   **pre-release**: the `.userdata.img.zst`, the `.SHA256SUMS` (and for the
   Q25 `u-boot-q25.bin` and `gimme-uboot.py`, for the Jolla
   `boot-uboot-jp2601.img`), and notes that say what's new. Then sign it:

   ```sh
   scripts/ota/marathon-ota sign-install --github patrickjquinn/marathon-updates \
       --tag <device>/<v> --gnupghome ~/.marathon-secrets/ota/gnupg
   ```

   It checks every file of the release against the `.SHA256SUMS` and
   GitHub's digest, adds `<name>.SHA256SUMS.gpg` signed with the OTA key,
   and checks the served signature against `packaging/ota/marathon-ota.asc`.
   `q25-install` and Marathon Flash refuse a release without it.
   `q25-install` skips pre-releases unless asked for one by `--release`.
3. **Marathon-Shell release** `<device>-<v>`, also a **pre-release**, at the
   frozen commit: the same files, the `.SHA256SUMS.gpg` included, and notes,
   and how to install.
4. **Apps.** Package and catalogue:

   ```sh
   scripts/reef/publish-apps --shell-apk marathon-shell-<pkgver>-r<pkgrel>.apk --min-image <v> \
       --key ~/.marathon-secrets/apps/marathon-apps.key \
       --catalogue <marathon-updates>/site/reef/aarch64/catalogue-full.json \
       --marathon-dev <marathon-dev built from crates/marathon-apps> \
       --github patrickjquinn/marathon-updates <app ids>
   cd <marathon-updates>
   tools/reef-catalogue sign site/reef/aarch64/catalogue-full.json --gnupghome ~/.marathon-secrets/reef/gnupg
   tools/reef-catalogue verify site/reef/aarch64/catalogue-full.json
   git add site && git commit -m "reef: Marathon's apps for image <v>" && git push
   ```

   - `--shell-apk` is the shell apk that went into the image.
   - `/usr/local/bin/marathon-dev` may be older than `--key`; build it with
     `cargo build --release -p marathon-apps --bin marathon-dev`.
   - With both images in one release, `--min-image` is the older of the two
     versions.
   - Apps updated this way are listed in
     [reef/marathon-catalogue.md](reef/marathon-catalogue.md#reef-updated-marathon-apps).

**Before** step 1 for a feed that already exists, sync its mirror from GitHub:

```sh
gh release download <channel>/<image id> -R patrickjquinn/marathon-updates -D <feeds>/<channel>/<image id> --clobber
```

Remove local files that the release doesn't have. For the test channel, a
fresh directory (step 5) is the mirror after the sync, because the
replaced version is meant to go.

## 7. Check every upload

For each asset, before calling the release done or deleting anything local:

```sh
gh api repos/<owner>/<repo>/releases/tags/<tag> \
    -q '.assets[] | "\(.digest) \(.size) \(.name)"'
sha256sum <local file>; stat -c %s <local file>
```

The digest (`sha256:…`) and size must equal the local file's. Also check:

- **marathon-updates CI** (`validate`, and `pages` after the catalogue): it
  is green;
- **A phone on Developer updates** sees the version;
- **SHA256SUMS** lists real files. `zstd` skips symlinks, which once produced
  the hash of an empty file.

## 8. Promote to stable (on the maintainer's go)

1. Sync the stable mirror from GitHub (step 6) so it keeps the current stable
   version.
2. Publish the tested root:

   ```sh
   scripts/ota/marathon-ota publish --image-dir <dir>/<image id> --version <v> \
       --feed <feeds>/stable --gnupghome ~/.marathon-secrets/ota/gnupg --notes notes.txt \
       --github patrickjquinn/marathon-updates --channel stable
   ```

   Then compare the new `<image id>_<v>.ext4.zst` with the test feed's.
   The same zstd gives the same bytes; if they differ, the decompressed roots
   must still match.
3. Turn both install releases into full releases. On Marathon-Shell, mark it
   Latest.

## Bridge release: a carrier phone onto layers

A phone on a whole root moves to a system image and its device layer
([design/SYSTEM_DEVICE_SPLIT.md](design/SYSTEM_DEVICE_SPLIT.md#migration))
through one last whole root on its legacy feed, the bridge. A layered build's
whole root (`image.yml -f layers=true`) is a bridge: it carries the split
transfers in place of the root transfer, and a carrier.conf with
`CARRIER_LAYER`, so its arm pairs layers. On the phone:

1. Settings installs the bridge like any update, the old root arms it, and
   the phone restarts into it. The root it ran before stays the fallback.
2. On the bridge, `marathon-carrier-bridge.timer` fetches the device layer
   (about 60 MB) a few minutes after boot and every 6 hours. Settings does
   not handle device layers yet.
3. Settings offers the pair's system image as the next update and installs
   it in the usual way: on an unmetered network and a charged battery, with
   its notes, then a restart.
4. At that restart the arm pairs the system with the device layer. The pair
   boots counted, with the bridge root as the fallback. If the device layer
   is not there yet, nothing is armed: Settings says the version could not
   be installed (`reason=device`), and the arm tries again at the next
   restart.
5. If the pair fails its tries, the phone is back on the bridge. Settings
   says the version didn't start, and the next system or device update
   arms a new pair. The bridge never arms the same pair twice.
6. The arm after that, from a pair that booted, drops the bridge root, its
   entry and its boot files. The root before the bridge goes at step 4,
   since no entry boots it any more.

Only `marathon-carrier` phones can take a bridge: today, the MP01.
- The Q25 runs `q25-root-install` until #589 moves it, and `marathon-ota`
  refuses a root with the split transfers but no `marathon-carrier-bridge`.
- The Jolla stays on whole roots; `image.yml` never splits it.

To cut one:

1. **Two builds.** Settings on the bridge offers the system image as an
   update, so the pair must be newer than the bridge. Otherwise Settings
   offers the version the phone already runs, and a failed pair is not
   reported as a rollback.
   - Build A, the bridge:
     `gh workflow run image.yml -f device=all -f layers=true -f after=<newest version a phone runs>`.
     Its `<name>.ext4.zst` artifact is the bridge, version `<vB>`.
   - Build B, the pair: the same with `-f after=<vB>`. Its `.layers`
     artifacts hold the system image and the device layers, version `<vP>`.
     Stage 1 ships the Q25 job's system image to every device.
2. **Unpack the bridge** under its feed name:
   `zstd -d --sparse <name>.ext4.zst -o <dir>/minimal-mp01_marathon_edge/minimal-mp01_marathon_edge_<vB>.ext4`.
3. **Publish, in this order,** into one local feed directory: the device
   layers, then the system image, then the bridge.

   ```sh
   for d in <B>/<name>.layers/*-device_marathon_edge <B>/q25-*.layers/marathon-system_marathon_edge; do
       scripts/ota/marathon-ota publish --image-dir "$d" --version <vP> --feed <feeds>/test \
           --gnupghome ~/.marathon-secrets/ota/gnupg --notes notes.txt
   done
   scripts/ota/marathon-ota publish --image-dir <dir>/minimal-mp01_marathon_edge --version <vB> \
       --feed <feeds>/test --gnupghome ~/.marathon-secrets/ota/gnupg --notes bridge-notes.txt
   ```

   `marathon-ota` refuses the bridge unless the system feed beside it holds
   a system newer than the bridge, and its device feed a layer that runs
   that system.
4. **Device test** as in step 5, with the design's device test step 9. Point
   the components' transfers at the local feed as well as the host's:
   repeat the `sed` loop for `/usr/lib/sysupdate.device.d` into
   `/run/sysupdate.device.d` once the phone runs the bridge.
5. **Publish** with `github-sync` (step 6), feed by feed in the same order:
   device layers, the system, then the bridge.

After a bridge, a device's legacy feed keeps the bridge as its newest
version, so any phone still on an older root moves through it too. Publish
no more whole roots there.
