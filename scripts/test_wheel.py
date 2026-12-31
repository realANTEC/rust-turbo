"""Check the launcher and the wheel verifier without building Rust."""
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from verify_wheel import inspect_wheel

ROOT = Path(__file__).resolve().parents[1]
launch = runpy.run_path(str(ROOT / "python/rust_turbo/__init__.py"))["main"]


class LauncherTests(unittest.TestCase):
    @patch("subprocess.call", return_value=4)
    @patch.object(Path, "is_file", return_value=True)
    def test_passes_arguments_and_exit_status(self, exists, call):
        arguments = ["auto", "--project", "folder with spaces", "--", "python", "bench.py"]
        old_path = os.environ.get("PATH")
        with patch.object(sys, "argv", ["rust-turbo", *arguments]):
            self.assertEqual(launch(), 4)
        forwarded = call.call_args.args[0]
        self.assertEqual(Path(forwarded[0]), ROOT / "python/rust_turbo/bin/turbo.exe")
        self.assertEqual(forwarded[1:], arguments)
        path = call.call_args.kwargs["env"]["PATH"].split(os.pathsep)
        self.assertEqual(path[0], str(Path(sys.executable).parent))
        self.assertEqual(os.environ.get("PATH"), old_path)

    @patch("subprocess.call")
    @patch.object(Path, "is_file", return_value=False)
    def test_missing_executable_does_not_fall_back_to_path(self, exists, call):
        with patch("sys.stderr") as error:
            self.assertEqual(launch(), 1)
        self.assertIn("Reinstall", str(error.write.call_args_list))
        call.assert_not_called()


class WheelTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.wheel = Path(scratch.name) / "rust_turbo-1.0.0rc2-py3-none-win_amd64.whl"
        with zipfile.ZipFile(self.wheel, "w") as archive:
            archive.writestr("rust_turbo/bin/turbo.exe", b"fixture")
            archive.writestr("../extra", b"unexpected")

    def test_digest_before_install(self):
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            inspect_wheel(self.wheel, "0" * 64)

    def test_nonportable_wheel_tag(self):
        wrong = self.wheel.with_name("rust_turbo-1.0.0rc2-py3-none-any.whl")
        wrong.write_bytes(self.wheel.read_bytes())
        with self.assertRaisesRegex(ValueError, "Windows x64"):
            inspect_wheel(wrong)

    def test_reject_wrong_payload_before_install(self):
        with self.assertRaisesRegex(ValueError, "wheel entries"):
            inspect_wheel(self.wheel)
