"""Build a native CLI and its ctypes demo for pip."""
import os
from pathlib import Path
from runpy import run_path
import sysconfig
from tempfile import TemporaryDirectory

from hatchling.builders.hooks.plugin.interface import BuildHookInterface
from packaging.version import Version


class NativeWheel(BuildHookInterface):
    def initialize(self, version, build_data):
        bundle = run_path(str(Path(self.root) / "scripts" / "bundle.py"))
        target, executable, library = bundle["native_platform"]()
        arch = target.split("-")[0]
        if target.endswith("-apple-darwin"):
            tag = "macosx_11_0_" + ("arm64" if arch == "aarch64" else arch)
        elif target.endswith("-linux-gnu"):
            libc = os.confstr("CS_GNU_LIBC_VERSION") or ""
            if not libc.startswith("glibc 2."):
                raise RuntimeError("The Linux wheel requires glibc 2.x")
            tag = "manylinux_" + libc.split()[1].replace(".", "_") + "_" + arch
        elif sysconfig.get_platform() == "win-amd64":
            tag = "win_amd64"
        else:
            raise RuntimeError("Use a native 64-bit Python interpreter")
        cargo_version, payload = bundle["native_payload"](target, executable, library)
        if Version(cargo_version) != Version(self.metadata.version):
            raise ValueError("Cargo and Python versions must match")

        # This is an executable and a plain C ABI library, not a CPython extension.
        build_data.update(tag=f"py3-none-{tag}", pure_python=False)
        self.staging = TemporaryDirectory()
        for name, content in payload.items():
            if name in (executable, "THIRD-PARTY-NOTICES.txt") or name.startswith("examples/scoring/"):
                path = Path(self.staging.name) / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
                if name == executable:
                    path.chmod(0o755)
                build_data["force_include"][str(path)] = f"rust_turbo/bin/{name}"

    def finalize(self, version, build_data, artifact_path):
        self.staging.cleanup()
