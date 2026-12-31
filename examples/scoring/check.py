"""An optional untimed project test, shared by both implementations."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path.cwd()))
from scoring import score

for start, count in [(0, 0), (1, 2), (97, 101), (1008, 5000)]:
    expected = sum((i * 37 % 1009) * (i % 97 + 1) for i in range(start, start + count))
    if score(start, count) != expected:
        raise SystemExit(f"score({start}, {count}) was incorrect")
