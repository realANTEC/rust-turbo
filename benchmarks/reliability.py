"""Exercise saved-run integrity and recovery on disposable copies of real auto runs."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def command(cli, *args, success=True):
    result = subprocess.run([cli, *args], capture_output=True, timeout=90)
    if success:
        result.check_returncode()
    elif result.returncode != 1:
        raise AssertionError(f"expected failure, got {result.returncode} for {args}")
    return result


def validate(cli, run, scratch):
    report = json.loads((run / "report.json").read_bytes())
    checked = json.loads(command(cli, "check", run, "--json").stdout)
    assert checked["state"] == "complete"
    name = checked["selected"]
    assert name == Path(report["selected"]).name
    work = scratch / run.name
    work.mkdir()
    # Copy committed trees only. Logs, temporary directories and generated build
    # targets must never be prerequisites for recovery.
    moved = work / "moved"
    moved.mkdir()
    for r in report["checkpoints"]:
        path = Path(r["name"])
        assert len(path.parts) == 1 and path.name not in ("", ".", "..")
        shutil.copytree(run / path, moved / path, ignore=shutil.ignore_patterns(".git", "__pycache__", "target"))
    for file in ["report.json", "report.previous.json"]:
        shutil.copyfile(run / file, moved / file)
    assert json.loads(command(cli, "check", moved, "--json").stdout) == checked
    result = dict(checked, job=run.name, speedup=report["speedup"], relocated=True)
    if name == "baseline":
        dest = work / "original"
        recovered = json.loads(command(cli, "recover", moved, "--out", dest, "--json").stdout)
        assert recovered["recovered"] == name
    else:
        # A single changed byte in the newest extension must block normal reuse.
        lib = next(p for p in (moved / name / "rust").glob("*/python/**/*")
                   if p.suffix in (".pyd", ".so", ".dylib"))
        original = lib.read_bytes()
        lib.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
        dest = work / "fallback"
        for args in [
            ("check", moved),
            ("export", moved, "--out", dest),
            ("cache", "import", moved, "--cache", work / "cache"),
            ("verify", moved, "--test", *report["test"], "--", *report["command"]),
        ]:
            refusal = command(cli, *args, success=False)
            assert b"integrity" in refusal.stderr, refusal.stderr
        assert not dest.exists() and not (work / "cache").exists()
        recovered = json.loads(command(cli, "recover", moved, "--out", dest, "--json").stdout)
        assert recovered["recovered"] != name and lib.read_bytes() != original
        result.update(damaged_native_refused=True)
        lib.write_bytes(original)
    # Validate the earlier committed copy when the latest report is truncated.
    (moved / "report.json").write_bytes(b'{"schema":')
    command(cli, "check", moved, success=False)
    previous = work / "previous"
    backup = json.loads(command(cli, "recover", moved, "--out", previous, "--json").stdout)
    assert (moved / "report.json").read_bytes() == b'{"schema":'
    assert json.loads(command(cli, "check", run, "--json").stdout) == checked
    expected = subprocess.check_output([sys.executable, "-B", *report["command"][1:]],
                                       cwd=run / "baseline", timeout=120)
    for folder in (dest, previous):
        subprocess.run([sys.executable, "-B", "check.py"], cwd=folder, check=True, timeout=60)
        actual = subprocess.check_output([sys.executable, "-B", *report["command"][1:]],
                                         cwd=folder, timeout=120)
        assert actual == expected
    result.update(recovered=recovered["recovered"], backup_recovered=backup["recovered"],
                  output=expected.decode().strip())
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--turbo", default="turbo")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("runs", nargs="+", type=Path)
    args = parser.parse_args()
    results = []
    with tempfile.TemporaryDirectory(dir=args.out.parent) as scratch:
        for run in args.runs:
            result = validate(args.turbo, run, Path(scratch))
            print(result, flush=True)
            results.append(result)
    with args.out.open("x", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
        f.write("\n")


if __name__ == "__main__":
    main()
