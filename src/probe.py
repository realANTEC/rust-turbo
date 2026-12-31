"""Run once outside the benchmark and confirm the selected native export was called."""
import importlib.machinery
from pathlib import Path
import runpy
import sys

source, function, crate, script = sys.argv[1:5]
source = Path(source).resolve()
package_root = (Path(crate) / "python").resolve()
sys.argv = sys.argv[4:]
sys.path[0] = str(Path(script).resolve().parent)
calls = {}


def trace(frame, event, arg):
    if event == "c_call" and getattr(arg, "__name__", None) == function:
        calls[id(arg)] = arg


sys.setprofile(trace)
try:
    runpy.run_path(script, run_name="__main__")
except SystemExit as exc:
    if exc.code not in (None, 0):
        raise
finally:
    sys.setprofile(None)

modules = list(sys.modules.values())
bindings = [
    getattr(m, function, None) for m in modules
    if getattr(m, "__file__", None) and Path(m.__file__).resolve() == source
]
for module in modules:
    if not isinstance(getattr(module, "__loader__", None), importlib.machinery.ExtensionFileLoader):
        continue
    path = Path(module.__file__).resolve()
    if package_root not in path.parents:
        continue
    native = getattr(module, function, None)
    package = sys.modules.get(module.__package__)
    exported = getattr(package, function, None)
    if native is not None and id(native) in calls and any(
        binding is exported and callable(binding) for binding in bindings
    ):
        print("TURBO_NATIVE_CALL_CONFIRMED", file=sys.stderr)
        break
else:
    raise SystemExit("did not observe the selected native call from the trial")
