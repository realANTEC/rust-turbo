"""Launch the Rust Turbo executable installed by this Python environment."""
import os
from pathlib import Path
import subprocess
import sys


def main():
    binary = Path(__file__).resolve().parent / "bin" / ("turbo.exe" if os.name == "nt" else "turbo")
    if not binary.is_file():
        print("Rust Turbo executable missing. Reinstall the rust-turbo wheel.", file=sys.stderr)
        return 1
    # Resolve bare 'python' inside the installing environment even without activation.
    env = os.environ.copy()
    env["PATH"] = os.pathsep.join([str(Path(sys.executable).parent), env.get("PATH", "")])
    try:
        return subprocess.call([str(binary), *sys.argv[1:]], env=env)
    except OSError as error:
        print(f"Cannot start Rust Turbo: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        return 130
