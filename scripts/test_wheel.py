"""Check the launcher and the wheel verifier without building Rust."""
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from bundle import native_platform
from verify_wheel import inspect_wheel, platform_matches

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
        self.assertEqual(Path(forwarded[0]), ROOT / "python/rust_turbo/bin" / native_platform()[1])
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
        target = native_platform()[0]
        tag = next(t for t in ("win_amd64", "macosx_11_0_arm64", "macosx_11_0_x86_64",
                               "manylinux_2_35_x86_64", "manylinux_2_35_aarch64")
                   if platform_matches(t, target))
        self.wheel = Path(scratch.name) / f"rust_turbo-1.0.0rc2-py3-none-{tag}.whl"
        with zipfile.ZipFile(self.wheel, "w") as archive:
            archive.writestr("rust_turbo/bin/turbo.exe", b"fixture")
            archive.writestr("../extra", b"unexpected")

    def test_digest_before_install(self):
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            inspect_wheel(self.wheel, "0" * 64)

    def test_nonportable_wheel_tag(self):
        wrong = self.wheel.with_name("rust_turbo-1.0.0rc2-py3-none-any.whl")
        wrong.write_bytes(self.wheel.read_bytes())
        with self.assertRaisesRegex(ValueError, "native wheel"):
            inspect_wheel(wrong)

    def test_reject_wrong_payload_before_install(self):
        with self.assertRaisesRegex(ValueError, "wheel entries"):
            inspect_wheel(self.wheel)

    def test_native_architectures(self):
        for system, machine, tag, suffix in [
            ("win32", "AMD64", "win_amd64", ".dll"),
            ("linux", "x86_64", "manylinux_2_35_x86_64", ".so"),
            ("linux", "aarch64", "manylinux_2_35_aarch64", ".so"),
            ("darwin", "arm64", "macosx_11_0_arm64", ".dylib"),
            ("darwin", "x86_64", "macosx_11_0_x86_64", ".dylib"),
        ]:
            with self.subTest(tag=tag):
                target, exe, lib = native_platform(system, machine)
                self.assertTrue(platform_matches(tag, target))
                self.assertFalse(platform_matches("any", target))
                self.assertEqual(exe, "turbo.exe" if system == "win32" else "turbo")
                self.assertTrue(lib.endswith(suffix))
        with self.assertRaises(RuntimeError):
            native_platform("win32", "ARM64")
