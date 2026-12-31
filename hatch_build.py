"""Build a Python-independent Windows CLI and its ctypes demo for pip."""
from pathlib import Path
from runpy import run_path
import sysconfig
from tempfile import TemporaryDirectory

from hatchling.builders.hooks.plugin.interface import BuildHookInterface
from packaging.version import Version


class WindowsWheel(BuildHookInterface):
    def initialize(self, version, build_data):
        if sysconfig.get_platform() != "win-amd64":
            raise RuntimeError("Pip packaging currently supports Windows x64. Use Cargo on other platforms.")
        bundle = run_path(str(Path(self.root) / "scripts" / "bundle.py"))
        cargo_version, payload = bundle["windows_payload"]()
        if Version(cargo_version) != Version(self.metadata.version):
            raise ValueError("Cargo and Python versions must match")

        # This is an executable and a plain C ABI library, not a CPython extension.
        build_data.update(tag="py3-none-win_amd64", pure_python=False)
        self.staging = TemporaryDirectory()
        for name, content in payload.items():
            if name in ("turbo.exe", "THIRD-PARTY-NOTICES.txt") or name.startswith("examples/scoring/"):
                path = Path(self.staging.name) / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
                build_data["force_include"][str(path)] = f"rust_turbo/bin/{name}"

    def finalize(self, version, build_data, artifact_path):
        self.staging.cleanup()
