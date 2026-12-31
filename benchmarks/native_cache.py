"""Run cached batch and pipeline checks from trusted local benchmark directories."""
import argparse
import json
from pathlib import Path
import subprocess
import sys


def report(folder):
    return json.loads((folder / "report.json").read_bytes())


def measure(args, mode, name, source, driver, seed):
    cache = args.out / "ports"
    run = args.out / f"{mode}-{name}"
    if seed:
        extra = ["--scalar", args.mistune] if mode == "pipeline" and name == "mistune" else []
        subprocess.run([args.turbo, "cache", "import", seed, "--cache", cache,
                        "--python", sys.executable, *extra], check=True)
    result = subprocess.run([
        args.turbo, mode, source, "--cache", cache, "--cache-only", "--out", run,
        "--test", sys.executable, "check.py", "--", sys.executable, driver,
    ])
    if result.returncode not in (0, 3, 4):
        result.check_returncode()
    evidence = report(run)[mode]
    assert not any((run / f).exists() for f in ("build", "refresh.log", "diff.log", "gate.log"))
    if seed:
        assert evidence["cache"]["native"]["hit"] and evidence["cache"]["tuning"]["hit"], run
        assert evidence["calls"] > 0 and evidence["incremental"]["rounds"], run
        assert evidence["items"] == report(seed)[mode]["items"]
    else:
        assert not evidence.get("cache") and evidence["decision"] == "inconclusive"
    dest = args.out / f"export-{mode}-{name}"
    subprocess.run([args.turbo, "export", run, "--out", dest], check=True)
    subprocess.run([sys.executable, "-B", "check.py"], cwd=dest, check=True)
    def execute(path):
        return subprocess.check_output([sys.executable, "-B", driver], cwd=path)
    checksum = execute(dest)
    assert checksum == execute(run / "baseline"), name
    return {
        "export_output": checksum.decode().strip(),
        **{k: evidence.get(k) for k in (
            "elapsed_ms", "cache", "function", "stages", "items", "calls", "size",
            "decision", "reason", "incremental", "overall"
        )},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--turbo", default="turbo")
    for name in ["phase8", "phase9", "mistune", "labels", "mdurl", "catalog", "links", "out"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir()
    results = {}
    for name, scalar, script in [
        ("mdurl", args.mdurl, "bench.py"),
        ("labels", args.labels, "bench.py"),
        ("mistune", args.mistune, "renderer.py"),
        ("link-widths", args.links, "bench.py"),
        ("descriptions", args.catalog, "catalog.py"),
    ]:
        if name != "link-widths":
            results["batch-" + name] = measure(args, "batch", name, scalar, script, args.phase8 / name)
        previous = args.links if name == "link-widths" else args.phase8 / name
        seed = None if name == "descriptions" else args.phase9 / name
        results["pipeline-" + name] = measure(args, "pipeline", name, previous, script, seed)
        (args.out / "native-cache-results.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    main()
