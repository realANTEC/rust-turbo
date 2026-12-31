"""Regression tests for the release verifier. No executables are launched."""
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from bundle import PAYLOAD, TARGET, fingerprint
from verify_release import inspect_archive


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.archive = Path(scratch.name) / "rust-turbo-1.2.3-rc.1-windows-x64.zip"
        self.data = {path: b"fixture" for path in PAYLOAD}
        self.manifest = {"version": "1.2.3-rc.1", "target": TARGET, "dependencies": ["test"],
                         "files": {p: fingerprint(b) for p, b in self.data.items()}}

    def write(self):
        with zipfile.ZipFile(self.archive, "w") as bundle:
            for path, value in self.data.items():
                bundle.writestr(f"{self.archive.stem}/{path}", value)
            bundle.writestr(f"{self.archive.stem}/manifest.json", json.dumps(self.manifest))
        digest = fingerprint(self.archive.read_bytes())["sha256"]
        self.archive.with_suffix(".zip.sha256").write_text(f"{digest}  {self.archive.name}\n")
        return digest

    def test_complete(self):
        digest = self.write()
        data, report = inspect_archive(self.archive, digest.upper())
        self.assertEqual(set(data), PAYLOAD | {"manifest.json"})
        self.assertEqual(report["sha256"], digest)

    def test_independent_digest(self):
        self.write()
        with self.assertRaisesRegex(ValueError, "Trusted SHA-256"):
            inspect_archive(self.archive, "0" * 64)

    def test_damage_after_packaging(self):
        self.write()
        with self.archive.open("ab") as f:
            f.write(b"changed")
        with self.assertRaisesRegex(ValueError, "Checksum"):
            inspect_archive(self.archive)

    def test_stale_manifest(self):
        self.data["turbo.exe"] = b"changed"
        self.write()
        with self.assertRaisesRegex(ValueError, "Payload"):
            inspect_archive(self.archive)

    def test_unlisted_file_even_if_manifest_changed(self):
        self.data["../extra"] = b"unexpected"
        self.manifest["files"]["../extra"] = fingerprint(self.data["../extra"])
        self.write()
        with self.assertRaisesRegex(ValueError, "ZIP entries"):
            inspect_archive(self.archive)

    def test_both_project_licenses_required(self):
        for name in ("LICENSE-MIT", "LICENSE-APACHE"):
            with self.subTest(name=name):
                content = self.data.pop(name)
                self.write()
                with self.assertRaisesRegex(ValueError, "ZIP entries"):
                    inspect_archive(self.archive)
                self.data[name] = content

    def test_missing_example(self):
        del self.data["examples/scoring/check.py"]
        self.write()
        with self.assertRaisesRegex(ValueError, "ZIP entries"):
            inspect_archive(self.archive)

    def test_wrong_version(self):
        self.manifest["version"] = "1.2.2"
        self.write()
        with self.assertRaisesRegex(ValueError, "Version"):
            inspect_archive(self.archive)
