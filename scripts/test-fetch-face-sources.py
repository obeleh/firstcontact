"""Offline regression checks for the pinned face downloads."""

import io
import json
import runpy
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


class FaceSources(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        root = Path(work.name)
        script = Path(__file__).with_name("fetch-face-sources.py")
        (root / "scripts").mkdir()
        copy = shutil.copy(script, root / "scripts")
        self.fetch = runpy.run_path(copy)["fetch"]
        self.out = root / "assets-src/makehuman"
        self.ict = root / "assets-src/ict-facekit"
        for dest in (self.out, self.ict):
            dest.mkdir(parents=True)
            shutil.copy(script.parent.parent / dest.relative_to(root) / "SOURCES.json", dest)

    @patch("urllib.request.urlopen")
    def test_incomplete_second_manifest_stops_before_first_request(self, download):
        manifest = self.ict / "SOURCES.json"
        data = json.loads(manifest.read_text())
        del data["files"]["jawOpen.obj"]["sha256"]
        manifest.write_text(json.dumps(data))
        with self.assertRaisesRegex(SystemExit, "invalid pin"):
            self.fetch()
        download.assert_not_called()

    @patch("urllib.request.urlopen", return_value=io.BytesIO(b"unexpected response"))
    def test_bad_download_preserves_existing_file_and_pins(self, download):
        manifest = self.out / "SOURCES.json"
        pins = manifest.read_bytes()
        dest = self.out / "faceunits01/eyeBlinkLeft.target"
        dest.parent.mkdir()
        dest.write_bytes(b"previous")
        with self.assertRaisesRegex(SystemExit, "SHA-256 mismatch"):
            self.fetch()
        download.assert_called_once()
        self.assertEqual(dest.read_bytes(), b"previous")
        self.assertEqual(manifest.read_bytes(), pins)


if __name__ == "__main__":
    unittest.main()
