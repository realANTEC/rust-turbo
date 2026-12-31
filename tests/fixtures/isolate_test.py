"""Exercise isolated Python source without a compiler, engine or model."""
import os
from pathlib import Path
import runpy
import sys
import tempfile
import types
from unittest.mock import patch

analyze = runpy.run_path("src/isolate.py")["analyze"]
start = Path.cwd()
with tempfile.TemporaryDirectory() as tmp:
    os.chdir(tmp)
    try:
        root = Path("pkg")
        root.mkdir()
        (root / "__init__.py").touch()
        (root / "util.py").write_text("""
PREFIX = "@"
def tag(s: str) -> str:
    return PREFIX + trim(s)
def trim(s: str) -> str:
    return s.strip()
""")
        source = """from .util import tag as decorate
from typing import ClassVar
class Formatter:
    width: ClassVar[int] = 4
    def __init__(self, mark: str):
        self.mark = mark
    def helper(self, s: str) -> str:
        return decorate(s) + self.mark
    def render(self, s: str = "x") -> str:
        return self.helper(s)
    @classmethod
    def repeat(cls, s: str) -> str:
        return s * cls.width
    @staticmethod
    def clean(s: str) -> str:
        return decorate(s)
    def write(self, s: str) -> str:
        self.mark = s
        return s
    def loop(self, s: str) -> str:
        return self.loop(s)
    def callback(self, s: str) -> str:
        return self.delegate(s)
def local(s: str) -> str:
    return decorate(s)
def external(s: str) -> str:
    return open(s).read()
def mutable(s: str) -> str:
    return CACHE[s]
CACHE = {}
"""
        path = root / "app.py"
        path.write_text(source)
        sys.path.insert(0, str(Path.cwd()))
        def extract(name):
            line = next(i for i, row in enumerate(source.splitlines(), 1)
                        if row.strip().startswith("def " + name + "("))
            return analyze(str(path), line, name, True)

        def load(name):
            result = extract(name)
            assert "bridge" in result, result
            info = result["bridge"]
            symbol = info["symbol"]
            mod = sys.modules[symbol] = types.ModuleType(symbol)
            exec(info["source"], mod.__dict__)
            wrapper = {"__package__": "pkg"}
            exec(info["replacement"], wrapper)
            return wrapper, info

        # Model a working directory alias, such as a Windows short temp path.
        with patch.object(Path, "cwd", return_value=Path.cwd() / "pkg" / ".."):
            _, aliased = load("render")
        app, info = load("render")
        assert aliased == info
        assert analyze(str(start / "src" / "isolate.py"), 1, "render", True)["reason"] == "Outside project"
        assert info["fields"] == ["mark"]
        assert set(info["helpers"]) == {"pkg/util.py::tag", "pkg/util.py::trim", "pkg/app.py::Formatter.helper"}
        instance = app["Formatter"]("!")
        assert instance.render() == "@x!"
        instance.mark = "?"
        assert instance.render(s="  y ") == "@y?"
        instance.helper = lambda s: "custom"
        assert instance.render("z") == "custom"
        class Child(app["Formatter"]):
            def helper(self, s):
                return "overridden"
        assert Child(".").render() == "overridden"
        assert load("clean")[0]["Formatter"].clean(" x ") == "@x"
        assert load("repeat")[0]["Formatter"].repeat("a") == "aaaa"
        assert load("local")[0]["local"](" x ") == "@x"
        for name in ("write", "loop", "callback", "external", "mutable"):
            result = extract(name)
            assert "reason" in result and "bridge" not in result, result
    finally:
        os.chdir(start)
