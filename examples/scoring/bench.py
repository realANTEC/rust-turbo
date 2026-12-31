"""The same driver runs in each implementation directory."""
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.cwd()))
from scoring import score

if sys.argv[1:] == ["--small"]:
    # Simulate a job dominated by a fixed external wait.
    time.sleep(0.5)
    count = 190_000
elif not sys.argv[1:]:
    count = 6_000_000
else:
    raise SystemExit("usage: python ../bench.py [--small]")

print(score(13, count))
