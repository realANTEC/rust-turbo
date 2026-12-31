"""Check and smoke-test a trusted Rust Turbo Windows ZIP before publication."""
import argparse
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

from bundle import PAYLOAD, TARGET, fingerprint


def require(condition, message):
    if not condition:
        raise ValueError(message)


def inspect_archive(archive, expected=None):
    """Validate exactly the bytes that will be extracted, before running any code."""
    raw = archive.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if expected is not None:
        require(digest == expected.lower(), "Trusted SHA-256 mismatch")
    sidecar = archive.with_suffix(".zip.sha256").read_text(encoding="ascii").strip()
    require(sidecar == f"{digest}  {archive.name}", "Checksum or archive name mismatch")
    with zipfile.ZipFile(io.BytesIO(raw)) as bundle:
        names = bundle.namelist()
        root = archive.stem
        paths = PAYLOAD | {"manifest.json"}
        require(len(names) == len(paths) and set(names) == {f"{root}/{p}" for p in paths},
                "Unexpected, duplicated or missing ZIP entries")
        data = {path: bundle.read(f"{root}/{path}") for path in paths}
    manifest = json.loads(data["manifest.json"])
    version = manifest["version"]
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?", version)
            and archive.name == f"rust-turbo-{version}-windows-x64.zip", "Version mismatch")
    require(manifest["target"] == TARGET, "Unexpected platform")
    require(manifest["files"] == {k: fingerprint(data[k]) for k in PAYLOAD}, "Payload mismatch")
    require(manifest["dependencies"] and data["THIRD-PARTY-NOTICES.txt"], "Missing notices")
    return data, {"archive": archive.name, "sha256": digest, "version": version,
                  "target": TARGET, "files": len(data), "dependencies": len(manifest["dependencies"])}


def smoke(folder, version, *, pip_installed=False):
    # Exercise the same setup as a user without Git, Rust, the engine or Codex on PATH.
    env = os.environ.copy()
    system = str(Path(os.environ["SystemRoot"]) / "System32") if os.name == "nt" else ""
    env["PATH"] = system if pip_installed else os.pathsep.join([str(Path(sys.executable).parent), system])
    cli = folder / ("turbo.exe" if os.name == "nt" else "turbo")

    def run(*args, codes=(0,)):
        result = subprocess.run([cli, *args], cwd=folder.parent,
                                env=env, capture_output=True, timeout=120, text=True, encoding="utf-8")
        require(result.returncode in codes, f"Failed {args} (exit {result.returncode}): {result.stderr or result.stdout}")
        return result

    require(run("--version").stdout.strip() == f"turbo {version}", "Wrong executable version")
    options = ("--json",) if pip_installed else ("--json", "--python", sys.executable)
    doctor = json.loads(run("doctor", "--mode", "demo", *options).stdout)
    require(doctor["ready"] and doctor["mode"] == "demo" and len(doctor["checks"]) == 1
            and doctor["version"] == version, "Unexpected doctor results")
    bad = json.loads(run("demo", "--incorrect", *options, codes=(3,)).stdout)
    require(bad["decision"] == "reject" and not bad["rounds"]
            and "candidate test failed" in bad["reason"], "Negative control failed")
    result = run("demo", *options, codes=(0, 3, 4))
    demo = json.loads(result.stdout)
    require(demo["decision"] == {0: "accept", 3: "reject", 4: "inconclusive"}[result.returncode]
            and demo["rounds"] and all(len(r["pairs"]) == 5 for r in demo["rounds"]),
            f"Demo did not complete a comparison: {demo}")
    return {"python": doctor["checks"][0]["version"], "incorrect": bad, "demo": demo}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--sha256", help="Independent expected archive digest")
    parser.add_argument("--output", type=Path, help="Save the JSON smoke report to a new file")
    args = parser.parse_args()
    data, report = inspect_archive(args.archive, args.sha256)
    with tempfile.TemporaryDirectory(prefix="Rust Turbo preview ") as scratch:
        folder = Path(scratch) / args.archive.stem
        for path, content in data.items():
            target = folder / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
        report.update(smoke(folder, report["version"]))
    if args.output:
        with args.output.open("x", encoding="utf-8") as out:
            json.dump(report, out, indent=2)
            out.write("\n")
    print(f"Verified {report['archive']} ({report['files']} files, {report['dependencies']} dependencies)")
    print(f"Demo: {report['demo']['decision']}. Incorrect example rejected before timing.")


if __name__ == "__main__":
    main()
