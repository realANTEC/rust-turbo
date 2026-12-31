"""Check each Python workload's reference output on a native wheel runner."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from prepare import HERE, PACKAGES, prepare


def main():
    reference = json.loads((HERE / "milestone2-summary.json").read_bytes())["workloads"]
    jobs = {
        "mdurl": ("mdurl", "bench"),
        "labels": ("xlsxwriter", "bench"),
        "catalog": ("xlsxwriter", "catalog"),
        "mistune": ("mistune", "renderer"),
        "markdown": ("mistune", "bench"),
        "link-widths": ("links", "bench"),
        "deep": ("links", "deep"),
        "multi": ("links", "multi"),
    }
    if reference.keys() != jobs.keys() or not __debug__:
        raise RuntimeError("Run the full reference suite with Python assertions enabled")
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp).resolve()
        for name in [*PACKAGES, "links"]:
            prepare(root, name)
            subprocess.run([sys.executable, "-B", "check.py"], cwd=root / name, check=True, timeout=60)
        for job, (package, driver) in jobs.items():
            output = subprocess.check_output([sys.executable, "-B", driver + ".py"],
                                             cwd=root / package, text=True, timeout=120).strip()
            if output != reference[job]["output"]:
                raise ValueError(f"{job} produced unexpected output: {output}")
            print(job, output)


if __name__ == "__main__":
    main()
