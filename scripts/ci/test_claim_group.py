#!/usr/bin/env python3
"""claim-group against a fake gh whose release store is a directory."""
import os
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ASSET = "grp-key.tar"
CLAIM = ASSET + ".claim"
FAKE_GH = r"""#!/usr/bin/env bash
set -e
case "$1 $2" in
  "release view") ls "$STORE" ;;
  "release upload")
    f=$4; n=$(basename "$f")
    [ "$5" = --clobber ] || ! [ -e "$STORE/$n" ] || exit 1
    cp "$f" "$STORE/$n.part" && mv "$STORE/$n.part" "$STORE/$n" ;;
  "release download") cat "$STORE/$5" ;;
  "release delete-asset") rm "$STORE/$4" ;;
  "run view") cat "$RUNS/$3" 2>/dev/null || echo in_progress ;;
  *) exit 2 ;;
esac
"""


class ClaimGroup(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for d in ("store", "runs", "bin", "temp"):
            (self.tmp / d).mkdir()
        gh = self.tmp / "bin/gh"
        gh.write_text(FAKE_GH)
        gh.chmod(0o755)
        self.store, self.out = self.tmp / "store", self.tmp / "out"

    def run_claim(self, wait=3):
        env = dict(os.environ, PATH=f"{self.tmp / 'bin'}:{os.environ['PATH']}",
                   STORE=str(self.store), RUNS=str(self.tmp / "runs"), ASSET=ASSET,
                   GROUP="grp", REBUILD="false", GITHUB_RUN_ID="200",
                   GITHUB_OUTPUT=str(self.out), RUNNER_TEMP=str(self.tmp / "temp"),
                   CLAIM_WAIT=str(wait), CLAIM_POLL="0.2")
        t0 = time.monotonic()
        p = subprocess.run([HERE / "claim-group"], env=env, capture_output=True, text=True)
        out = self.out.read_text() if self.out.exists() else ""
        return p, out, time.monotonic() - t0

    def held_by(self, run, status=None):
        (self.store / CLAIM).write_text(f"{run}\n")
        if status:
            (self.tmp / f"runs/{run}").write_text(status + "\n")

    def test_free_group_is_claimed(self):
        p, out, _ = self.run_claim()
        self.assertEqual(p.returncode, 0, p.stdout)
        self.assertEqual(out, f"claim={CLAIM}\n")
        self.assertEqual((self.store / CLAIM).read_text(), "200\n")

    def test_stored_group_is_a_hit(self):
        (self.store / ASSET).write_text("apks")
        p, out, _ = self.run_claim()
        self.assertEqual((p.returncode, out), (0, "hit=true\n"))
        self.assertFalse((self.store / CLAIM).exists())

    def test_concurrent_claim_that_completes_is_waited_for(self):
        self.held_by(100)

        def finish():
            time.sleep(1)
            (self.store / ASSET).write_text("apks")
            (self.store / CLAIM).unlink()

        threading.Thread(target=finish).start()
        p, out, took = self.run_claim(wait=10)
        self.assertEqual((p.returncode, out), (0, "hit=true\n"), p.stdout)
        self.assertIn("run 100 is building", p.stdout)
        self.assertLess(took, 5)
        self.assertFalse((self.store / CLAIM).exists())

    def test_claim_of_a_finished_run_is_taken_over(self):
        self.held_by(100, "completed")
        p, out, _ = self.run_claim()
        self.assertEqual((p.returncode, out), (0, f"claim={CLAIM}\n"), p.stdout)
        self.assertEqual((self.store / CLAIM).read_text(), "200\n")

    def test_own_claim_from_an_earlier_attempt_is_taken_over(self):
        self.held_by(200)
        p, out, _ = self.run_claim()
        self.assertEqual((p.returncode, out), (0, f"claim={CLAIM}\n"), p.stdout)

    def test_abandoned_claim_fails_at_the_wait_limit(self):
        self.held_by(100, "in_progress")
        p, out, took = self.run_claim(wait=3)
        self.assertEqual(p.returncode, 1)
        self.assertEqual(out, "")
        self.assertIn("::error::grp: run 100 has held", p.stdout)
        self.assertGreaterEqual(took, 2)  # the deadline is in whole seconds
        self.assertLess(took, 6)
        self.assertEqual((self.store / CLAIM).read_text(), "100\n")


if __name__ == "__main__":
    unittest.main()
