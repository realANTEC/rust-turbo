"""Extract a closed scalar function from a profiled definition without importing the project."""
import ast
import copy
import functools
import hashlib
import json
from pathlib import Path
import sys

SCALARS = {"str", "int", "float", "bool"}
BUILTINS = SCALARS | {"len", "ord", "chr", "range", "abs", "min", "max", "sum"}
METHODS = {
    "replace", "strip", "lstrip", "rstrip", "split", "join", "startswith", "endswith",
    "upper", "lower", "count", "find", "isdigit", "isalpha", "isalnum", "isspace",
}
FORBIDDEN = (ast.AsyncFunctionDef, ast.ClassDef, ast.Lambda, ast.Global, ast.Nonlocal,
             ast.Import, ast.ImportFrom, ast.Yield, ast.YieldFrom, ast.Await,
             ast.With, ast.AsyncWith, ast.Delete, ast.Try, ast.Raise, ast.comprehension)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def project_root():
    # Match resolved source paths even when Windows uses a short name for TEMP.
    return Path.cwd().resolve()


@functools.lru_cache(None)
def module(path):
    require(path.is_relative_to(project_root()) and path.suffix == ".py", "Outside project")
    source = path.read_bytes().decode("utf-8-sig")
    return source, ast.parse(source).body


def scalar(annotation):
    name = annotation.id if isinstance(annotation, ast.Name) else getattr(annotation, "value", None)
    require(name in SCALARS, "Requires scalar annotations (str, int, float or bool)")
    return name


def signature(fn, receiver):
    args = fn.args
    require(not (args.vararg or args.kwarg or args.kwonlyargs or args.posonlyargs),
            "Variadic, positional-only or keyword-only arguments")
    if receiver:
        require(args.args and args.args[0].arg == receiver, "Unrecognized receiver")
        args.args.pop(0)
    for arg in args.args:
        arg.annotation = ast.Name(scalar(arg.annotation), ast.Load())
    fn.returns = ast.Name(scalar(fn.returns), ast.Load())
    require(all(isinstance(n, ast.Constant) for n in args.defaults), "Dynamic defaults")


def lookup(path, name, seen=()):
    """Resolve explicit imports and aliases, following only project source files."""
    require((path, name) not in seen and len(seen) < 8, "Import cycle or deep dependency")
    matches = []
    for node in module(path)[1]:
        if isinstance(node, ast.FunctionDef) and node.name == name:
            matches.append(node)
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            targets = node.targets if isinstance(node, ast.Assign) else [node.target]
            if any(isinstance(t, ast.Name) and t.id == name for t in targets):
                matches.append(node.value)
        elif isinstance(node, ast.ImportFrom):
            for alias in node.names:
                if (alias.asname or alias.name) == name:
                    base = path.parents[node.level - 1] if node.level else project_root()
                    target = base.joinpath(*(node.module or "").split("."))
                    target = target / "__init__.py" if target.is_dir() else target.with_suffix(".py")
                    require(target.is_file(), "External dependency " + name)
                    matches.append((target.resolve(), alias.name))
    require(len(matches) == 1, "Missing or ambiguous dependency " + name)
    if isinstance(matches[0], tuple):
        return lookup(*matches[0], seen + ((path, name),))
    return path, matches[0]


def field_type(owner, name):
    require(not any(isinstance(n, ast.FunctionDef) and n.name in {name, "__getattr__", "__getattribute__"}
                    for n in owner.body), "Property or dynamic field access")
    for node in owner.body:
        if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.target.id == name:
            if isinstance(node.annotation, ast.Subscript) and ast.unparse(node.annotation.value) == "ClassVar":
                return scalar(node.annotation.slice)
            return scalar(node.annotation)
        if isinstance(node, ast.FunctionDef) and node.name == "__init__":
            params = {arg.arg: arg.annotation for arg in node.args.args}
            for stmt in node.body:
                if isinstance(stmt, ast.Assign) and len(stmt.targets) == 1:
                    target = stmt.targets[0]
                    if (isinstance(target, ast.Attribute) and isinstance(target.value, ast.Name)
                            and target.value.id == "self" and target.attr == name
                            and isinstance(stmt.value, ast.Name)):
                        return scalar(params.get(stmt.value.id))
    raise ValueError("Untyped or dynamic receiver field " + name)


class Lower(ast.NodeTransformer):
    """Only simple local computation, scalar field reads and closed helper calls."""
    def __init__(self, path, owner, receiver, helpers, stack):
        self.path, self.owner, self.receiver = path, owner, receiver
        self.helpers, self.stack = helpers, stack
        self.fields = {}
        self.locals = set()

    def lower(self, fn):
        require(len(self.stack) <= 8, "Helper chain too deep")
        for node in ast.walk(fn):
            require(not isinstance(node, FORBIDDEN) and
                    not (isinstance(node, ast.FunctionDef) and node is not fn),
                    "Nested definition, side effect or unsupported control flow")
            if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
                self.locals.add(node.id)
            if isinstance(node, ast.Subscript):
                require(isinstance(node.ctx, ast.Load), "Mutation through a subscript")
        self.locals.update(a.arg for a in fn.args.args)
        require(not any(n.startswith("turbo_") for n in self.locals), "Reserved name")
        fn.body = [self.visit(stmt) for stmt in fn.body]
        return fn

    def visit_Attribute(self, node):
        require(isinstance(node.ctx, ast.Load), "Writes an attribute")
        require(self.receiver and isinstance(node.value, ast.Name)
                and node.value.id == self.receiver, "Dynamic object or module dependency")
        name = node.attr
        require(not name.startswith("__"), "Special or private field")
        self.fields[name] = field_type(self.owner, name)
        return ast.Name("turbo_field" + name, ast.Load())

    def visit_Name(self, node):
        require(node.id != self.receiver, "Uses the receiver as an object")
        if node.id in self.locals:
            return node
        path, value = lookup(self.path, node.id)
        require(isinstance(value, ast.Constant) and type(value.value).__name__ in SCALARS,
                "Mutable or dynamic dependency " + node.id)
        require(node.id.isupper(), "Expected a named constant " + node.id)
        return value

    def visit_Call(self, node):
        target = node.func
        if (self.receiver and isinstance(target, ast.Attribute) and isinstance(target.value, ast.Name)
                and target.value.id == self.receiver):
            matches = [fn for fn in self.owner.body if isinstance(fn, ast.FunctionDef)
                       and fn.name == target.attr]
            require(len(matches) == 1, "Inherited or dynamic method " + target.attr)
            fn = matches[0]
            key = (self.path, self.owner.name + "." + target.attr)
            require(key not in self.stack, "Recursive method")
            if key not in self.helpers:
                require(len(self.helpers) < 12, "Too many dependencies")
                fn = copy.deepcopy(fn)
                require(not fn.decorator_list and self.receiver == "self", "Dynamic method descriptor")
                signature(fn, self.receiver)
                child = Lower(self.path, self.owner, self.receiver, self.helpers, self.stack + (key,))
                child.lower(fn)
                for field, kind in child.fields.items():
                    fn.args.kwonlyargs.append(ast.arg("turbo_field" + field, ast.Name(kind, ast.Load())))
                    fn.args.kw_defaults.append(None)
                fn.name = "turbo_helper_" + str(len(self.helpers))
                self.helpers[key] = fn
            fn = self.helpers[key]
            node.func = ast.Name(fn.name, ast.Load())
            for arg in fn.args.kwonlyargs:
                field = arg.arg[len("turbo_field"):]
                node.keywords.append(ast.keyword(arg.arg, ast.Attribute(target.value, field, ast.Load())))
        elif isinstance(target, ast.Attribute):
            require(target.attr in METHODS, "Dynamic dispatch or unsupported call " + target.attr)
            target.value = self.visit(target.value)
        elif isinstance(target, ast.Name) and target.id not in self.locals:
            if target.id not in BUILTINS:
                path, helper = lookup(self.path, target.id)
                require(isinstance(helper, ast.FunctionDef) and not helper.decorator_list,
                        "Dynamic helper " + target.id)
                key = (path, helper.name)
                require(key not in self.stack, "Recursive dependency")
                if key not in self.helpers:
                    require(len(self.helpers) < 12, "Too many dependencies")
                    fn = copy.deepcopy(helper)
                    signature(fn, None)
                    child = Lower(path, None, None, self.helpers, self.stack + (key,))
                    child.lower(fn)
                    fn.name = "turbo_helper_" + str(len(self.helpers))
                    self.helpers[key] = fn
                target.id = self.helpers[key].name
        else:
            raise ValueError("Dynamic callback")
        node.args = [self.visit(arg) for arg in node.args]
        node.keywords = [self.visit(kw) for kw in node.keywords]
        return node


def extract(path, owner, original, emit):
    fn = copy.deepcopy(original)
    receiver = None
    if owner:
        dec = [ast.unparse(d) for d in fn.decorator_list]
        require(dec in ([], ["staticmethod"], ["classmethod"]), "Unsupported descriptor")
        receiver = None if dec == ["staticmethod"] else ("cls" if dec else "self")
        fn.decorator_list = []
    require(not fn.decorator_list, "Decorated function")
    signature(fn, receiver)
    require(fn.args.args, "No recordable arguments")
    helpers = {}
    key = (path, owner.name + "." + original.name if owner else original.name)
    transform = Lower(path, owner, receiver, helpers, (key,))
    transform.lower(fn)
    identity = f"{path.relative_to(project_root()).as_posix()}:{original.lineno}:{original.name}"
    symbol = "turbo_" + original.name.strip("_") + "_" + hashlib.sha256(identity.encode()).hexdigest()[:10]
    require(symbol.isascii() and not Path(symbol + ".py").exists(), "Module name unavailable")
    fn.name = symbol
    args = [a.arg for a in fn.args.args]
    checks = [f"type({a.arg}) is {a.annotation.id}" for a in fn.args.args]
    if receiver:
        checks.insert(0, f"type(self) is {owner.name}" if receiver == "self" else f"cls is {owner.name}")
    for _, dependency in helpers:
        if "." in dependency:
            method = dependency.split(".")[-1]
            checks.append(f"{method!r} not in getattr(self, '__dict__', {{}})")
    for field, kind in transform.fields.items():
        fn.args.args.append(ast.arg("turbo_field" + field, ast.Name(kind, ast.Load())))
        args.append(receiver + "." + field)
        checks.append(f"type({args[-1]}) is {kind}")
    # Python binds defaults at the public signature before entering this wrapper.
    fn.args.defaults = []
    body = original.body[1:] if ast.get_docstring(original) is not None else original.body
    require(body and body[0].lineno > original.lineno, "Single-line or empty definition")
    result = {"symbol": symbol, "fields": list(transform.fields),
              "helpers": [f"{p.relative_to(project_root()).as_posix()}::{n}" for p, n in helpers]}
    if emit:
        lines = module(path)[0].splitlines(keepends=True)
        offset = body[0].lineno - 1
        indent = lines[offset][:body[0].col_offset]
        require(indent.isspace(), "Unsupported indentation")
        inner = indent + ("\t" if "\t" in indent else "    ")
        prefix = (f"{indent}if {' and '.join(checks)}:\n"
                  f"{inner}from {symbol} import {symbol}\n"
                  f"{inner}return {symbol}({', '.join(args)})\n")
        # Leave the original body as the fallback for subclasses and other types.
        lines.insert(offset, prefix)
        code = "\n\n".join(ast.unparse(ast.fix_missing_locations(n)) for n in [fn, *helpers.values()])
        compile(code, symbol, "exec")
        compile("".join(lines), str(path), "exec")
        result.update(source=code + "\n", replacement="".join(lines))
    return result


def analyze(file, line, name, emit):
    path = Path(file).resolve()
    label = name
    try:
        for top in module(path)[1]:
            owner = top if isinstance(top, ast.ClassDef) else None
            for fn in (top.body if owner else [top]):
                if not isinstance(fn, ast.FunctionDef) or fn.name != name:
                    continue
                if line not in (fn.lineno, *(d.lineno for d in fn.decorator_list)):
                    continue
                label = f"{owner.name}.{name}" if owner else name
                return {"name": label, "bridge": extract(path, owner, fn, emit)}
        return {"name": label, "reason": "No matching top-level definition"}
    except (ValueError, SyntaxError, OSError, IndexError, RecursionError) as exc:
        return {"name": label, "reason": str(exc)}


if __name__ == "__main__":
    rows = json.loads(sys.argv[2])
    if sys.version_info < (3, 9):
        print(json.dumps([{"name": row[2], "reason": "Isolation requires Python 3.9+"} for row in rows]))
    else:
        print(json.dumps([analyze(*row, sys.argv[1] == "emit") for row in rows]))
