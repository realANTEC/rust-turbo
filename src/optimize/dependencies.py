"""Fingerprint local imports without importing the project or running its code."""
import ast
import hashlib
import json
from pathlib import Path
import sys
import sysconfig


def fingerprint(entry, helpers):
    files = {p for p in Path(".").rglob("*.py") if p.is_file()}
    pending = {Path(entry), *(Path(h.split("::")[0]) for h in helpers)}
    seen = set()
    while pending:
        path = pending.pop()
        if path in seen:
            continue
        if path not in files:
            raise ValueError(f"missing dependency {path}")
        seen.add(path)
        for parent in path.parents:
            pending.update({parent / "__init__.py"} & files)
        for node in ast.walk(ast.parse(path.read_bytes(), filename=str(path))):
            if isinstance(node, ast.Call) and (
                getattr(node.func, "id", "") in {"__import__", "import_module"}
                or getattr(node.func, "attr", "") == "import_module"
            ):
                # A dynamic import can depend on any Python module in the snapshot.
                seen = files
                pending.clear()
                break
            if isinstance(node, ast.Import):
                names = [a.name.split(".") for a in node.names]
            elif isinstance(node, ast.ImportFrom):
                base = list(path.parent.parts) if node.level else []
                if node.level > 1:
                    base = base[: 1 - node.level]
                if node.module:
                    base.extend(node.module.split("."))
                names = [base + [a.name] for a in node.names]
            else:
                continue
            for name in names:
                for n in range(1, len(name) + 1):
                    part = Path(*name[:n])
                    pending.update({part.with_suffix(".py"), part / "__init__.py"} & files)
    return {
        "abi": sysconfig.get_config_var("SOABI"),
        "runtime": sys.version,
        "sources": {
            p.as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(seen)
        },
    }


if __name__ == "__main__":
    print(json.dumps(fingerprint(sys.argv[1], json.loads(sys.argv[2])), sort_keys=True))
