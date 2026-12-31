"""Build native wheel payloads and the Windows ZIP from the locked workspace."""
import argparse
import hashlib
import json
import os
import platform
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

TARGET = "x86_64-pc-windows-msvc"
DLL = "examples/scoring/candidate/turbo_score.dll"
DOCS = ("INSTALL.md", "RELEASE-NOTES.md", "LICENSE-MIT", "LICENSE-APACHE")
EXAMPLES = {
    "pipeline": ("bench", "check", "digits", "letters", "spacing"),
    "scoring": ("bench", "check", "baseline/scoring", "candidate/scoring", "incorrect/scoring"),
    "vowels": ("bench", "check", "counting"),
}
SOURCE = (*DOCS, *(f"examples/{folder}/{module}.py"
                   for folder, modules in EXAMPLES.items() for module in modules))
PAYLOAD = {*SOURCE, "turbo.exe", DLL, "THIRD-PARTY-NOTICES.txt"}


def fingerprint(data):
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def notices(packages):
    inventory = []
    texts = []
    for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if not package["source"]:
            continue
        inventory.append({key: package[key] for key in ("name", "version", "license")})
        folder = Path(package["manifest_path"]).parent
        files = sorted(p for p in folder.iterdir() if p.is_file()
                       and p.name.lower().startswith(("license", "copying", "notice")))
        if not files:
            raise ValueError(f"Missing third-party terms for {package['name']}")
        texts.append("{name} {version} ({license})".format(**package))
        for path in files:
            texts.extend([path.name, path.read_text(encoding="utf-8")])
    return inventory, "\n\n".join(texts).encode()


def native_platform(system=None, machine=None):
    """Map the running interpreter to a native compiler target and its output names."""
    system = system or sys.platform
    machine = (machine or platform.machine()).lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    if system == "win32" and arch == "x86_64":
        return TARGET, "turbo.exe", DLL
    if arch in ("x86_64", "aarch64"):
        if system == "darwin":
            return f"{arch}-apple-darwin", "turbo", "examples/scoring/candidate/libturbo_score.dylib"
        if system == "linux":
            return f"{arch}-unknown-linux-gnu", "turbo", "examples/scoring/candidate/libturbo_score.so"
    raise RuntimeError(f"Unsupported wheel platform: {system} {machine}")


def native_payload(target, executable, library):
    """Compile once with the same locked inputs for the ZIP and pip wheel."""
    root = Path(__file__).resolve().parents[1]
    try:
        host = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    except FileNotFoundError as error:
        raise RuntimeError("Install Rust and a native linker to build from source.") from error
    if f"host: {target}" not in host:
        raise RuntimeError(f"Packaging requires the {target} Rust host.")
    flags = [f"--remap-path-prefix={root}=/rust-turbo",
             f"--remap-path-prefix={Path.home()}=/build"]
    if os.environ.get("CARGO_HOME"):
        flags.append(f"--remap-path-prefix={os.environ['CARGO_HOME']}=/cargo")
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    if target.endswith("-apple-darwin"):
        env["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
    subprocess.run(["cargo", "build", "--locked", "--release", "--workspace", "--target", target],
                   cwd=root, env=env, check=True)
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target
    ], cwd=root, env=env))
    release = Path(meta["target_directory"]) / target / "release"
    version = next(p["version"] for p in meta["packages"] if p["name"] == "rust-turbo")
    payload = {path: (root / path).read_bytes() for path in SOURCE}
    for path in (executable, library):
        binary = (release / Path(path).name).read_bytes()
        for local in (root, Path.home()):
            for prefix in (str(local), local.as_posix()):
                if prefix.lower().encode() in binary.lower():
                    raise ValueError(f"Local build path in {path}")
        payload[path] = binary
    dependencies, payload["THIRD-PARTY-NOTICES.txt"] = notices(meta["packages"])
    manifest = {"version": version, "target": target, "dependencies": dependencies,
                "files": {k: fingerprint(v) for k, v in payload.items()}}
    payload["manifest.json"] = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode()
    return version, payload


def build(destination):
    version, payload = native_payload(TARGET, "turbo.exe", DLL)
    name = f"rust-turbo-{version}-windows-x64"
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination) as staging:
        archive = Path(staging) / (name + ".zip")
        with zipfile.ZipFile(archive, "w") as bundle:
            for path, data in sorted(payload.items()):
                info = zipfile.ZipInfo(f"{name}/{path}")
                info.compress_type = zipfile.ZIP_DEFLATED
                bundle.writestr(info, data)
        checksum = archive.with_suffix(".zip.sha256")
        digest = fingerprint(archive.read_bytes())["sha256"]
        checksum.write_bytes(f"{digest}  {archive.name}\n".encode())
        for path in (archive, checksum):
            os.replace(path, destination / path.name)
    print(destination / archive.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    build(parser.parse_args().destination)
