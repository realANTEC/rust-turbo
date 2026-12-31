"""Verify a trusted Rust Turbo wheel, then install and uninstall it offline."""
import argparse
import base64
import csv
from email.parser import BytesParser
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

from bundle import SOURCE, native_platform
from verify_release import require, smoke


def platform_matches(tag, target):
    arch = target.split("-")[0]
    if target.endswith("-apple-darwin"):
        return tag == "macosx_11_0_" + ("arm64" if arch == "aarch64" else arch)
    if target.endswith("-linux-gnu"):
        return bool(re.fullmatch(r"manylinux_2_[0-9]+_" + arch, tag))
    return tag == "win_amd64"


def inspect_wheel(path, expected=None):
    raw = path.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if expected:
        require(digest == expected.lower(), "Trusted SHA-256 mismatch")
    target, executable, library = native_platform()
    match = re.fullmatch(r"rust_turbo-(\d+\.\d+\.\d+(?:rc\d+)?)-py3-none-([a-z0-9_]+)\.whl", path.name)
    require(match and platform_matches(match[2], target), f"Expected a native wheel for {target}")
    version = match[1]
    cargo_version = re.sub(r"rc(\d+)$", r"-rc.\1", version)
    info = f"rust_turbo-{version}.dist-info/"
    files = {"rust_turbo/__main__.py", "rust_turbo/__init__.py"}
    files.update(info + name for name in ("WHEEL", "METADATA", "entry_points.txt", "RECORD",
                                         "licenses/LICENSE-MIT", "licenses/LICENSE-APACHE"))
    native = {executable, library, "THIRD-PARTY-NOTICES.txt"}
    native.update(name for name in SOURCE if name.startswith("examples/scoring/"))
    files.update("rust_turbo/bin/" + name for name in native)
    with zipfile.ZipFile(io.BytesIO(raw)) as wheel:
        require(set(wheel.namelist()) == files and len(wheel.namelist()) == len(files),
                "Unexpected, missing or duplicated wheel entries")
        if os.name != "nt":
            mode = wheel.getinfo("rust_turbo/bin/turbo").external_attr >> 16
            require(mode & 0o111, "Missing Unix executable bit")
        record = info + "RECORD"
        rows = list(csv.reader(io.StringIO(wheel.read(record).decode())))
        require(len(rows) == len(files) and {row[0] for row in rows} == files, "Incomplete RECORD")
        for name, checksum, size in rows:
            if name == record:
                require(not checksum and not size, "Invalid RECORD entry")
                continue
            content = wheel.read(name)
            encoded = base64.urlsafe_b64encode(hashlib.sha256(content).digest()).rstrip(b"=").decode()
            require(content and checksum == "sha256=" + encoded and size == str(len(content)),
                    f"Incorrect wheel contents for {name}")
        metadata = BytesParser().parsebytes(wheel.read(info + "METADATA"))
        require(metadata["Name"] == "rust-turbo" and metadata["Version"] in (version, cargo_version)
                and metadata["License-Expression"] == "MIT OR Apache-2.0" and not metadata["Requires-Dist"],
                "Unexpected package metadata")
        tags = BytesParser().parsebytes(wheel.read(info + "WHEEL"))
        require(tags.get_all("Tag") == ["py3-none-" + match[2]] and tags["Root-Is-Purelib"] == "false",
                "Wrong wheel platform")
    return {"archive": path.name, "version": cargo_version, "pip_version": version,
            "sha256": digest, "target": target, "files": len(files)}


def verify(path, report, root):
    env = os.environ.copy()
    for key in ("PYTHONPATH", "PYTHONHOME", "VIRTUAL_ENV", "PIP_TARGET", "PIP_PREFIX", "PIP_USER"):
        env.pop(key, None)
    env["PIP_CONFIG_FILE"] = os.devnull

    def run(*args):
        result = subprocess.run(args, cwd=root, env=env, capture_output=True, text=True, timeout=120)
        require(result.returncode == 0, f"{args[0]} exited {result.returncode}: {result.stdout} {result.stderr}")
        return result.stdout.strip()

    prefix = root / "test environment"
    run(sys.executable, "-I", "-m", "venv", prefix)
    scripts = prefix / ("Scripts" if os.name == "nt" else "bin")
    suffix = ".exe" if os.name == "nt" else ""
    python = scripts / ("python" + suffix)
    pip = (python, "-I", "-m", "pip", "--isolated", "--disable-pip-version-check")
    run(*pip, "install", "--no-index", path)
    run(*pip, "check")
    version = "turbo " + report["version"]
    require(run(python, "-I", "-m", "rust_turbo", "--version") == version, "Module failed")
    require(run(scripts / ("rust-turbo" + suffix), "--version") == version, "Alias failed")
    package = Path(run(python, "-I", "-c", "import rust_turbo; print(rust_turbo.__file__)")).parent
    require(prefix in package.parents, "Imported package outside the test environment")
    report.update(smoke(scripts, report["version"], pip_installed=True))
    run(*pip, "uninstall", "-y", "rust-turbo")
    require(not any((scripts / (n + suffix)).exists() for n in ("turbo", "rust-turbo"))
            and not (package / "bin" / ("turbo" + suffix)).exists(),
            "pip left installed executables behind")
    report.update(offline_install=True, pip_check=True, uninstall=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wheel", type=Path)
    parser.add_argument("--sha256", help="Independent expected wheel digest")
    parser.add_argument("--work-dir", type=Path, help="Parent for a disposable pip environment")
    parser.add_argument("--output", type=Path, help="Save JSON evidence to a new file")
    args = parser.parse_args()
    wheel = args.wheel.resolve(strict=True)
    report = inspect_wheel(wheel, args.sha256)
    with tempfile.TemporaryDirectory(prefix="Rust Turbo pip ", dir=args.work_dir) as scratch:
        verify(wheel, report, Path(scratch).resolve())
    if args.output:
        with args.output.open("x", encoding="utf-8") as out:
            json.dump(report, out, indent=2)
            out.write("\n")
    print(f"Verified offline install, launchers, demos and removal of {wheel.name}")
    print(f"SHA-256 {report['sha256']}")


if __name__ == "__main__":
    main()
