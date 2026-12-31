"""Check multi-site batching and deeper composition using a trusted two-port run."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

from auto import summarize


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--turbo", default="turbo")
    parser.add_argument("--links", type=Path, required=True, help="verified scalar links run")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cache", type=Path, help="reuse a trusted cache across runs")
    parser.add_argument("--cache-only", action="store_true")
    parser.add_argument("--only", nargs="+", choices=("multi", "deep"))
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True)
    cache = args.cache or args.out / "ports"
    python = sys.executable
    if not args.cache_only:
        subprocess.run([args.turbo, "cache", "import", args.links, "--cache", cache,
                        "--python", python], check=True)
    elif not cache.is_dir():
        parser.error("--cache-only needs an existing --cache directory")
    results = {}
    for name in args.only or ("multi", "deep"):
        project = args.out / ("project-" + name)
        shutil.copytree(args.links / "baseline", project)
        driver = name + ".py"
        shutil.copyfile(Path(__file__).parent / "links" / driver, project / driver)
        output, export = args.out / name, args.out / ("export-" + name)
        mode = ["--cache-only"] if args.cache_only else ["--agent", "local"]
        run = subprocess.run([
            args.turbo, "auto", "--project", project, "--cache", cache, *mode,
            "--target", "100", "--max-candidates", "2", "--max-passes", "3",
            "--out", output, "--export", export, "--json",
            "--test", python, "check.py", "--", python, driver,
        ], stdout=subprocess.PIPE)
        if run.returncode not in (0, 3, 4):
            run.check_returncode()
        report = json.loads(run.stdout)
        assert report == json.loads((output / "report.json").read_bytes())
        assert not report["error"] and not list(output.glob("logs-*/go.log"))
        subprocess.run([python, "-B", "check.py"], cwd=export, check=True)
        actual = subprocess.check_output([python, "-B", driver], cwd=export)
        assert actual == subprocess.check_output([python, "-B", driver], cwd=project)
        auto = report["automation"]
        result = results[name] = summarize(report, actual)
        result["passes"] = auto["passes"]
        result["local"] = [{k: b.get(k) for k in (
            "pass", "pipeline", "function", "lines", "stages", "decision", "reason", "size", "calls",
            "items", "transferred", "replayed", "gate_passed", "cache", "incremental", "overall")}
            for b in (report.get("batch"), report.get("pipeline"), *auto["additional"]) if b]
        for key in ("batch", "pipeline"):
            result.pop(key, None)
        print(name, auto["selected_stage"], report["speedup"], actual.strip(), flush=True)
        (args.out / "advanced-results.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    main()
