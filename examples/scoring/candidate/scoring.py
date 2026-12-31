"""Prepared native implementation, deliberately no fallback to Python."""
import ctypes
import os
from pathlib import Path
import sys

root = Path(__file__).resolve().parents[3]
target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
filename = {"win32": "turbo_score.dll", "darwin": "libturbo_score.dylib"}.get(
    sys.platform, "libturbo_score.so"
)
bundled = Path(__file__).resolve().with_name(filename)
library = ctypes.CDLL(str(bundled if bundled.is_file() else root / target / "release" / filename))
score = library.score
score.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
score.restype = ctypes.c_uint64
