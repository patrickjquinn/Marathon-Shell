#!/usr/bin/env python3
"""tools/cascades-package against the descriptor in data/."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOOL = HERE.parent / "tools/cascades-package"


class Package(unittest.TestCase):
    def run_tool(self, project, out):
        return subprocess.run([sys.executable, TOOL, project, __file__, out], capture_output=True, text=True)

    def test_layout(self):
        with tempfile.TemporaryDirectory() as temporary:
            out = Path(temporary) / "root"
            done = self.run_tool(HERE / "data", out)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertTrue((out / "usr/bin/org.example.test").stat().st_mode & 0o111)
            self.assertTrue((out / "usr/share/org.example.test/assets/items.xml").is_file())
            desktop = (out / "usr/share/applications/org.example.test.desktop").read_text()
            for line in ("Name=Test app", "Exec=env CASCADES_THEME=bright org.example.test",
                         "Permissions=Documents;Downloads;Internet;Music;Pictures;Videos",
                         "OrganizationName=org.example", "ApplicationName=test", "X-Marathon-KeelHost=true"):
                self.assertIn(line + "\n", desktop)
            self.assertIn("bbm_connect", done.stderr)
            self.assertNotEqual(self.run_tool(HERE / "data", out).returncode, 0)

    def test_an_id_that_is_not_one(self):
        with tempfile.TemporaryDirectory() as temporary:
            project = Path(temporary) / "app"
            (project / "assets").mkdir(parents=True)
            (project / "bar-descriptor.xml").write_text(
                '<qnx xmlns="http://www.qnx.com/schemas/application/1.0"><id>../../etc/x</id></qnx>')
            self.assertNotEqual(self.run_tool(project, Path(temporary) / "root").returncode, 0)


if __name__ == "__main__":
    unittest.main()
