"""Exercise a trusted scalar cache against staged packages, then check the exports."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

JOBS = {
    # Run name, staged directory, driver, expected hits in profile order
    "warm-mdurl": ("mdurl", "bench.py", [True]),
    "warm-mistune": ("mistune", "renderer.py", [True]),
    "warm-labels": ("xlsxwriter", "bench.py", [True]),
    "warm-catalog": ("xlsxwriter", "catalog.py", [True]),
    "warm-links": ("links", "bench.py", [True, True]),
    "driver-hit": ("edit-driver", "bench.py", [True]),
    "helper-miss": ("edit-helper", "renderer.py", [False]),
    "partial": ("edit-width", "bench.py", [True, False]),
    "corrupt": ("mdurl", "bench.py", [False]),
}


def stage(src, root):
    for folder, package, path, edit in [
        ("edit-driver", "mdurl", "bench.py", "print('driver v2')"),
        ("edit-helper", "mistune", "mistune/util.py", "# new helper revision"),
        ("edit-width", "links", "xlsxwriter/utility.py", "# new width revision"),
    ]:
        shutil.copytree(src / package, root / folder)
        with (root / folder / path).open("a", encoding="utf8") as f:
            f.write("\n" + edit + "\n")


def invoke(args, name, package, script, hits):
    cache = args.cache
    if name == "corrupt":
        previous = json.loads((args.out / "warm-mdurl/report.json").read_bytes())
        key = previous["attempts"][0]["cache"]["key"]
        cache = args.out / "damaged"
        shutil.copytree(args.cache / key, cache / key)
        with (cache / key / "crate/src/port.rs").open("ab") as f:
            f.write(b"\n// modified")
    project = (args.out if package.startswith("edit-") else args.projects) / package
    result = subprocess.run([
        args.turbo, "optimize", "--cache-only", "--cache", cache, "--project", project,
        "--out", args.out / name, "--target", "100", "--max-candidates", str(len(hits)),
        "--test", sys.executable, "check.py", "--", sys.executable, script,
    ])
    if result.returncode not in (0, 3, 4):
        result.check_returncode()


def collect(args, name, script, hits):
    run = args.out / name
    report = json.loads((run / "report.json").read_bytes())
    steps = report["attempts"]
    assert report["agent"] == "cache-only" and not report["error"]
    assert not (run / "build").exists() and not list(run.glob("logs-*/go.log"))
    assert [a["cache"]["hit"] for a in steps] == hits, name
    assert all(a["native_verified"] == a["cache"]["hit"] for a in steps)
    if name == "corrupt":
        assert "integrity" in steps[0]["cache"]["warning"]
    if not any(hits):
        assert Path(report["selected"]).name == "baseline"
    output = None
    if report["speedup"]:
        dest = args.out / ("export-" + name)
        subprocess.run([args.turbo, "export", run, "--out", dest], check=True)
        subprocess.run([sys.executable, "-B", "check.py"], cwd=dest, check=True)
        def execute(directory):
            return subprocess.check_output([sys.executable, "-B", script], cwd=directory)
        actual = execute(dest)
        assert actual == execute(run / "baseline"), name
        output = actual.decode().strip()
    return {
        "elapsed_ms": report["elapsed_ms"], "speedup": report["speedup"],
        "export_output": output, "attempts": [
            {"function": a["candidate"]["name"], **{k: a[k] for k in (
                "cache", "native_verified", "incremental", "overall", "decision", "reason"
            )}} for a in steps
        ],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--turbo", default="turbo")
    parser.add_argument("--projects", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--collect-only", action="store_true")
    args = parser.parse_args()
    if not args.collect_only:
        args.out.mkdir()
        stage(args.projects, args.out)
    results = {}
    for name, (package, script, hits) in JOBS.items():
        if not args.collect_only:
            invoke(args, name, package, script, hits)
        results[name] = collect(args, name, script, hits)
    (args.out / "cache-results.json").write_text(json.dumps(results, indent=2) + "\n")
