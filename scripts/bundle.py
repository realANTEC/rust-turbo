"""Build the Windows portable ZIP from the locked workspace and explicit inputs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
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


def windows_payload():
    """Compile once with the same locked inputs for the ZIP and pip wheel."""
    root = Path(__file__).resolve().parents[1]
    try:
        host = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    except FileNotFoundError as error:
        raise RuntimeError("Source builds require Rust and MSVC. Install the Windows wheel to skip compilation.") from error
    if f"host: {TARGET}" not in host:
        raise RuntimeError(f"Windows packaging requires the {TARGET} Rust host.")
    flags = [f"--remap-path-prefix={root}=/rust-turbo",
             f"--remap-path-prefix={Path.home()}=/build"]
    if os.environ.get("CARGO_HOME"):
        flags.append(f"--remap-path-prefix={os.environ['CARGO_HOME']}=/cargo")
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    subprocess.run(["cargo", "build", "--locked", "--release", "--workspace", "--target", TARGET],
                   cwd=root, env=env, check=True)
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET
    ], cwd=root, env=env))
    release = Path(meta["target_directory"]) / TARGET / "release"
    version = next(p["version"] for p in meta["packages"] if p["name"] == "rust-turbo")
    payload = {path: (root / path).read_bytes() for path in SOURCE}
    for path in ("turbo.exe", DLL):
        binary = (release / Path(path).name).read_bytes()
        for local in (root, Path.home()):
            for prefix in (str(local), local.as_posix()):
                if prefix.lower().encode() in binary.lower():
                    raise ValueError(f"Local build path in {path}")
        payload[path] = binary
    dependencies, payload["THIRD-PARTY-NOTICES.txt"] = notices(meta["packages"])
    manifest = {"version": version, "target": TARGET, "dependencies": dependencies,
                "files": {k: fingerprint(v) for k, v in payload.items()}}
    payload["manifest.json"] = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode()
    return version, payload


def build(destination):
    version, payload = windows_payload()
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
