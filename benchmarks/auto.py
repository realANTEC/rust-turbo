"""Exercise turbo auto from pristine Python snapshots and trusted local port caches."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys


def run(args, name, source, driver):
    output = args.out / name
    export = args.out / ("export-" + name)
    cache = args.out / ("ports-" + name)

    def seed(path, *extra):
        subprocess.run([args.turbo, "cache", "import", path, "--python", sys.executable,
                        "--cache", cache, *extra], check=True)

    if not args.collect_only:
        if name != "markdown":
            seed(source)
        if name not in ("markdown", "link-widths"):
            seed(args.phase8 / ("descriptions" if name == "catalog" else name))
        if name not in ("markdown", "catalog"):
            seed(args.phase9 / name, *(["--scalar", source] if name == "mistune" else []))
        # Saved runs can be under an ignored target/ in the source checkout.
        # Stage their Python baselines outside Git just like the advanced drivers.
        project = args.out / ("project-" + name)
        shutil.copytree(source / "baseline", project, ignore=shutil.ignore_patterns("__pycache__", ".git"))
        limits = ["--max-candidates", "2", "--target", "100"] if name == "link-widths" else []
        result = subprocess.run([
            args.turbo, "auto", "--project", project, "--cache", cache,
            "--cache-only", "--out", output, "--export", export, "--json", *limits,
            "--test", sys.executable, "check.py", "--", sys.executable, driver,
        ], stdout=subprocess.PIPE)
        if result.returncode not in (0, 3, 4):
            result.check_returncode()
        assert json.loads(result.stdout) == json.loads((output / "report.json").read_bytes())
    report = json.loads((output / "report.json").read_bytes())
    auto = report["automation"]
    assert report["agent"] == "cache-only" and not report["error"]
    assert not list(output.glob("logs-*/go.log")) and not (output / "build").exists()
    assert not list(output.glob("logs-*/build"))
    for post in ["batch", "pipeline"]:
        assert not (output / ("logs-" + post) / "refresh.log").exists()
    subprocess.run([sys.executable, "-B", "check.py"], cwd=export, check=True)

    def execute(folder):
        return subprocess.check_output([sys.executable, "-B", driver], cwd=folder)

    actual = execute(export)
    assert actual == execute(source / "baseline"), name
    print(name, auto["selected_stage"], report["speedup"], actual.strip(), flush=True)
    return summarize(report, actual)


def summarize(report, actual):
    auto = report["automation"]
    summary = {
        "agent": report["agent"],
        "export_output": actual.decode().strip(),
        "elapsed_ms": report["elapsed_ms"],
        "selected": auto["selected_stage"],
        "speedup": report["speedup"],
        "notes": auto["notes"],
        "scalar_stop": auto["scalar_stop"],
        "scalar_ms": auto["scalar_ms"],
        "attempts": [{k: a[k] for k in ("cache", "native_verified", "decision", "reason",
                                          "incremental", "overall")} | {"name": a["candidate"]["name"]}
                     for a in report["attempts"]],
    }
    for post in ("batch", "pipeline"):
        if post in report:
            summary[post] = {key: report[post].get(key) for key in (
                "function", "decision", "reason", "cache", "size", "stages", "calls", "items",
                "elapsed_ms", "incremental", "overall")}
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--turbo", default="turbo")
    for name in ("phase8", "phase9", "mistune", "labels", "mdurl", "catalog", "links", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--collect-only", action="store_true")
    parser.add_argument("--only", nargs="+")
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True)
    results = {}
    for name, scalar, script in [
        ("mdurl", args.mdurl, "bench.py"),
        ("mistune", args.mistune, "renderer.py"),
        ("labels", args.labels, "bench.py"),
        ("link-widths", args.links, "bench.py"),
        ("markdown", args.mistune, "bench.py"),
        ("catalog", args.catalog, "catalog.py"),
    ]:
        if args.only and name not in args.only:
            continue
        results[name] = run(args, name, scalar, script)
    (args.out / "auto-results.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    main()
