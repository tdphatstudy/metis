"""Offline checks for the quality gate and its fail-closed sandbox launcher."""
import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import render_quality as quality


class QualityGate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.baseline = self.root / "baseline.json"
        self.scores = {"example": {"words": 5}, "example@js": {"words": 8}}
        self.baseline.write_text(json.dumps(self.scores))
        self.site = self.root / "example"
        patches = patch.multiple(quality, CORPUS=self.root, BASELINE=self.baseline,
                                 SITES={"example": "https://example.com/"}, COLUMNS=120)
        patches.start()
        self.addCleanup(patches.stop)

    def fixture(self):
        self.site.mkdir()
        (self.site / "cache").mkdir()
        (self.site / "url.txt").write_text("https://example.com/")
        (self.site / "page.html").write_text(
            '<p id="p">Static text</p><script>'
            'document.getElementById("p").textContent="Sandboxed text";</script>')

    def gate(self, **kwargs):
        with contextlib.redirect_stdout(io.StringIO()):
            return quality.run(**kwargs)

    def assert_failure(self, **kwargs):
        before = self.baseline.read_bytes()
        for update in (False, True):
            self.assertNotEqual(self.gate(update=update, **kwargs), 0)
            self.assertEqual(self.baseline.read_bytes(), before)

    def test_missing_inputs_and_disclosures(self):
        self.assert_failure()
        self.fixture()
        self.assert_failure(js=True)
        self.scores["example@live"] = {"words": 5}
        self.baseline.write_text(json.dumps(self.scores))
        with patch.object(quality, "render", return_value=("no disclosures here", (1, (1, 1, 0)))):
            self.assert_failure()

    def test_failed_renders_cannot_update_references(self):
        self.fixture()
        for error in ["deadline exceeded", "initialization failed"]:
            with patch.object(quality, "render", return_value=(None, error)):
                self.assert_failure()

    def test_update_keeps_the_other_mode(self):
        self.fixture()
        with patch.object(quality, "render", return_value=("one two", (1, (1, 1, 0)))):
            self.assertNotEqual(self.gate(update=False), 0)
            self.assertEqual(self.gate(update=True), 0)
            updated = json.loads(self.baseline.read_text())
            self.assertEqual(updated["example"]["words"], 2)
            self.assertEqual(updated["example@js"], self.scores["example@js"])

    def test_replay_is_sandboxed_and_cannot_reuse_stale_output(self):
        self.fixture()
        text, _ = quality.render("example")
        self.assertIn("Sandboxed text", text)
        text, _ = quality.render("example", static_snapshot=True)
        self.assertIn("Sandboxed text", text)
        with patch.dict(os.environ, PATH=str(self.root)):
            self.assert_failure()
            self.assertFalse((self.site / "out.txt").exists())

    def test_untrusted_urls_never_trigger_capture_outside_public_https(self):
        for url in ["file:///etc/hosts", "https://127.0.0.1/", "https://localhost/"]:
            result = subprocess.run([quality.DUMP, "--capture", "fetch", url, self.site],
                                    capture_output=True, timeout=5)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"public HTTPS", result.stderr)
            self.assertFalse(self.site.exists())


if __name__ == "__main__":
    unittest.main()
