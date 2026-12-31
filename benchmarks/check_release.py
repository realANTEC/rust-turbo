"""Cross-check packaged CLI, completed runs, exports and recovery against prior checksums."""
import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def require(condition, message):
    if not condition:
        raise ValueError(message)


def collect(root, smoke, reference="phase14"):
    previous = {**read(HERE / f"{reference}-suite.json"), **read(HERE / f"{reference}-advanced.json")}
    recovery = read(root / "recovery.json")
    restored = {job["job"]: job for job in recovery}
    standard = read(root / "auto-results.json")
    advanced = read(root / "advanced/advanced-results.json")
    results = {**standard, **advanced}
    require(not standard.keys() & advanced.keys() and len(restored) == len(recovery)
            and restored.keys() == results.keys() == previous.keys(), "Unexpected workload set")
    summary = {k: smoke[k] for k in ("archive", "sha256", "target", "version", "python")}
    summary["reference"] = reference
    jobs = summary["workloads"] = {}
    for name, job in results.items():
        run = (root / "advanced" if name in advanced else root) / name
        report = read(run / "report.json")
        check = restored[name]
        require(report["turbo_version"] == smoke["version"]
                and report["python_version"] == smoke["python"]
                and report["engine_version"] == "rust-anything 6.5.0"
                and report["platform"] == "windows-x86_64", f"{name}: environment mismatch")
        require(report["agent"] == job["agent"] == "cache-only" and not report["error"]
                and report["automation"]["selected_stage"] == job["selected"]
                and check["selected"] == Path(report["selected"]).name
                and check["speedup"] == job["speedup"] == report["speedup"],
                f"{name}: inconsistent selection")
        require(check["ok"] and check["state"] == "complete" and check["relocated"]
                and check["recovered"] and check["backup_recovered"],
                f"{name}: missing recovery checks")
        require(check["output"] == job["export_output"] == previous[name]["export_output"],
                f"{name}: changed output")
        if job["selected"] != "python":
            require(check["damaged_native_refused"] and job["attempts"]
                    and any(a["native_verified"] and a["decision"] == "accept" for a in job["attempts"]),
                    f"{name}: missing native verification")
        jobs[name] = {"selection": job["selected"], "speedup": job["speedup"],
                      "prior_speedup": previous[name]["speedup"], "output": check["output"],
                      "snapshots": check["checked"], "fallback": check["recovered"]}
    return summary


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Directory with original, advanced and recovery results")
    parser.add_argument("smoke", type=Path, help="JSON from verify_release.py or verify_wheel.py")
    parser.add_argument("--reference", choices=("phase14", "phase15"), default="phase14")
    args = parser.parse_args()
    print(json.dumps(collect(args.root, read(args.smoke), args.reference), indent=2))
