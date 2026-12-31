"""Identify a direct map in a trusted Python driver without importing the project."""
import ast
import json
from pathlib import Path
import sys


def simple(expr):
    # Restrict the producer to value expressions. No calls into project code,
    # attributes, comprehensions, callbacks or loop-carried updates.
    return all(isinstance(n, (ast.Constant, ast.Name, ast.Load, ast.JoinedStr, ast.FormattedValue,
                              ast.BinOp, ast.operator, ast.UnaryOp, ast.unaryop))
               for n in ast.walk(expr))


def names(expr):
    return {n.id for n in ast.walk(expr) if isinstance(n, ast.Name)}


def ranged(expr):
    return (isinstance(expr, ast.Call) and isinstance(expr.func, ast.Name)
            and expr.func.id == "range" and not expr.keywords
            and 1 <= len(expr.args) <= 3 and all(simple(a) for a in expr.args))


def wrapper(tree, name, symbol):
    # Recognize a scalar adapter returning f(item) + CONSTANT, optionally
    # with a constant result for empty inputs. Preserve the adapter's result.
    functions = [f for f in tree.body if isinstance(f, ast.FunctionDef) and f.name == name]
    if len(functions) != 1:
        return None
    f = functions[0]
    if (f.decorator_list or len(f.args.args) != 1 or f.args.posonlyargs
            or f.args.kwonlyargs or f.args.vararg or f.args.kwarg):
        return None
    x = f.args.args[0].arg
    body = f.body[1:] if ast.get_docstring(f) is not None else f.body
    if not body or not isinstance(body[-1], ast.Return):
        return None
    value = body[-1].value
    if not (isinstance(value, ast.BinOp) and isinstance(value.op, ast.Add)
            and isinstance(value.right, ast.Constant) and type(value.right.value) is int
            and ast.unparse(value.left) == f"{symbol}({x})"):
        return None
    if len(body) == 1:
        return {"add": value.right.value}
    if len(body) == 2 and isinstance(body[0], ast.If):
        guard = body[0]
        if (not guard.orelse and len(guard.body) == 1 and isinstance(guard.body[0], ast.Return)
                and isinstance(guard.body[0].value, ast.Constant)
                and ast.unparse(guard.test) in (f"not {x}", f"len({x}) == 0", f"not {x} or len({x}) == 0")):
            return {"add": value.right.value, "empty": guard.body[0].value.value}
    return None


def callsite(call, config, tree):
    if not isinstance(call, ast.Call) or len(call.args) != 1 or call.keywords:
        return None
    fn = call.func
    if isinstance(fn, ast.Name):
        name = fn.id
    elif isinstance(fn, ast.Attribute) and isinstance(fn.value, ast.Name):
        name = fn.attr
    else:
        return None
    if config["name"].split(".")[-1] == name:
        return {}
    if not config["bridge"]:
        return wrapper(tree, name, config["symbol"])
    return None


def consumer(stmt):
    if isinstance(stmt, ast.Expr):
        expr = stmt.value
        if (isinstance(expr, ast.Call) and isinstance(expr.func, ast.Attribute)
                and isinstance(expr.func.value, ast.Name) and expr.func.attr == "append"
                and len(expr.args) == 1 and not expr.keywords):
            return expr.args[0], expr.func.value.id
    if (isinstance(stmt, ast.AugAssign) and isinstance(stmt.op, ast.Add)
            and isinstance(stmt.target, ast.Name)):
        return stmt.value, stmt.target.id
    if (isinstance(stmt, ast.Assign) and len(stmt.targets) == 1 and isinstance(stmt.targets[0], ast.Name)
            and isinstance(stmt.value, ast.Call) and ast.unparse(stmt.value.func) == "zlib.crc32"
            and len(stmt.value.args) == 2 and not stmt.value.keywords
            and ast.unparse(stmt.value.args[1]) == stmt.targets[0].id):
        expr = stmt.value.args[0]
        if (isinstance(expr, ast.Call) and isinstance(expr.func, ast.Attribute)
                and expr.func.attr == "encode" and not expr.keywords
                and all(isinstance(a, ast.Constant) for a in expr.args)):
            expr = expr.func.value
        return expr, stmt.targets[0].id
    return None, None


def chain(call, config):
    # Unwind outermost first, then restore execution order. Each edge
    # must be a unary call to a retained export. Never skip an unknown edge.
    outer = []
    while (config.get("pipeline") and isinstance(call, ast.Call) and len(call.args) == 1
           and not call.keywords and isinstance(call.args[0], ast.Call)):
        fn = call.func
        if isinstance(fn, ast.Name):
            name = fn.id
        elif isinstance(fn, ast.Attribute) and isinstance(fn.value, ast.Name):
            name = fn.attr
        else:
            break
        if name not in config["ports"] or len(outer) == 7:
            return None, []
        outer.append((name, fn))
        call = call.args[0]
    return call, outer[::-1]


def escapes(node, driver, local):
    # A later for-loop rebinds its target before executing the body. Reads
    # in its iterator, else block, or following statements still count.
    for name in local:
        loads = {n for n in ast.walk(driver) if isinstance(n, ast.Name)
                 and n.id == name and isinstance(n.ctx, ast.Load) and n.lineno > node.end_lineno}
        if loads:
            for loop in ast.walk(driver):
                if (isinstance(loop, ast.For) and loop.lineno > node.end_lineno
                        and isinstance(loop.target, ast.Name) and loop.target.id == name):
                    for stmt in loop.body:
                        loads.difference_update(ast.walk(stmt))
        if loads:
            return True
    return False


def match(node, config, tree, driver):
    if isinstance(node, ast.ListComp):
        if len(node.generators) != 1:
            return
        loop = node.generators[0]
        if loop.ifs or loop.is_async or not isinstance(loop.target, ast.Name):
            return
        expr = loop.iter
        if not (isinstance(expr, ast.Name) or ranged(expr)):
            return
        call, other = chain(node.elt, config)
        if any(loop.target.id in names(fn) for _, fn in other):
            return
        if (callsite(call, config, tree) is None or loop.target.id in names(call.func)
                or ast.unparse(call.args[0]) != loop.target.id):
            return
        return call, ast.unparse(expr), other
    if (not isinstance(node, ast.For) or node.orelse or len(node.body) not in (1, 2)
            or not isinstance(node.target, ast.Name) or not ranged(node.iter)):
        return
    call, dest = consumer(node.body[-1])
    call, other = chain(call, config)
    if callsite(call, config, tree) is None:
        return
    arg = call.args[0]
    local = {node.target.id}
    if len(node.body) == 2:
        init = node.body[0]
        if not (isinstance(init, ast.Assign) and len(init.targets) == 1
                and isinstance(init.targets[0], ast.Name) and isinstance(arg, ast.Name)
                and init.targets[0].id == arg.id and arg.id not in local
                and arg.id not in names(init.value)):
            return
        local.add(arg.id)
        arg = init.value
    if any(names(fn) & (local | {dest}) for _, fn in other):
        return
    if (not simple(arg) or dest in names(arg) | local or names(call.func) & (local | {dest})
            or escapes(node, driver, local)):
        return
    return call, f"({ast.unparse(arg)} for {node.target.id} in {ast.unparse(node.iter)})", other


def plan(config):
    path = Path(config["script"])
    text = path.read_bytes().decode("utf-8-sig")
    driver = ast.parse(text)
    tree = ast.parse(Path(config["file"]).read_bytes())
    multiple = config.pop("multiple", False)
    slot = config.get("slot", 1)
    suffix = "" if slot == 1 else f"_{slot}"
    module, alias, value = (name + suffix for name in ("_turbo_batch", "_turbo_map", "_turbo_value"))
    if (any(name in text for name in (module, alias, value))
            or any(Path(p).exists() for p in (module + ".py", module))):
        return {"reason": "Reserved batch names already in use"}
    matches = [(n, result) for n in ast.walk(driver) if (result := match(n, config, tree, driver))]
    if not matches or (not multiple and len(matches) != 1):
        return {"reason": f"Expected one independent map for {config['name']}, found {len(matches)}"}
    lines = text.splitlines(keepends=True)
    newline = "\r\n" if lines[0].endswith("\r\n") else "\n"
    offsets = [0]
    for line in lines:
        offsets.append(offsets[-1] + len(line.encode()))
    edits = []
    selected = None
    for node, result in sorted(matches, key=lambda m: (m[0].lineno, m[0].col_offset)):
        site = rewrite(config.copy(), driver, tree, node, result, alias, value, len(edits))
        if "reason" in site:
            if len(matches) == 1:
                return site
            continue
        if selected and site["config"] != selected["config"]:
            continue  # A different adapter or reduction needs its own binding.
        selected = site
        start = offsets[node.lineno-1] + node.col_offset
        end = offsets[node.end_lineno-1] + node.end_col_offset
        if edits and start < edits[-1][1]:
            return {"reason": "Overlapping batch sites"}
        indent = lines[node.lineno-1].encode()[:node.col_offset].decode()
        replacement = site["replacement"].replace("\n", newline + indent)
        edits.append((start, end, replacement.encode(), node.lineno))
    if not selected:
        return {"reason": "No compatible group of maps"}
    source = text.encode()
    for start, end, replacement, _ in reversed(edits):
        source = source[:start] + replacement + source[end:]
    import_line = driver.body[0].lineno - 1
    if getattr(driver.body[0], "decorator_list", None):
        import_line = driver.body[0].decorator_list[0].lineno - 1
    for stmt in driver.body:
        if (isinstance(stmt, ast.ImportFrom) and stmt.module == "__future__") or (
                isinstance(stmt, ast.Expr) and isinstance(stmt.value, ast.Constant)):
            import_line = stmt.end_lineno
        else:
            break
    pos = offsets[import_line]
    header = f"from {module} import {selected.pop('entrypoint')} as {alias}" + newline
    source = (source[:pos] + header.encode() + source[pos:]).decode()
    compile(source, str(path), "exec")
    selected.pop("replacement")
    return dict(selected, source=source, line=edits[0][3], lines=[e[3] for e in edits])


def rewrite(config, driver, tree, node, result, alias, value, index):
    call, items, other = result
    adapt = callsite(call, config, tree)
    fn = ast.unparse(call.func)
    mapped = f"{alias}({fn}, {items})"
    reduction = None
    if config.get("pipeline"):
        stages = [config["name"]]
        secondary = "None"
        if other:
            if adapt:
                return {"reason": "Nested wrapper stages are unsupported"}
            bindings = []
            for name, outer in other:
                crate = config["ports"][name]
                binding = dict(symbol=name, crate=crate)
                if name == config["symbol"]:
                    binding["repeat"] = True
                else:
                    manifest = Path(crate) / "rust-anything.json"
                    if manifest.exists():
                        exports = json.loads(manifest.read_text())["exports"]
                        entry = next(e for e in exports if e["name"] == name)
                        if entry.get("returns") == "string":
                            binding["string"] = True
                bindings.append(binding)
                stages.append(name)
            config["next"] = bindings[0]
            secondary = ast.unparse(other[0][1])
            if len(bindings) > 1:
                config["tail"] = bindings[1:]
                secondary = "(" + ", ".join(ast.unparse(f) for _, f in other) + ")"
            call = node.elt if isinstance(node, ast.ListComp) else consumer(node.body[-1])[0]
        elif adapt:
            if any(type(n) is not int or not -(2**63) <= n < 2**63 for n in adapt.values()):
                return {"reason": "Expected integer wrapper constants"}
            stages.append(fn)
        if isinstance(node, ast.For):
            sink = node.body[-1]
            _, dest = consumer(sink)
            if isinstance(sink, ast.Assign):
                expr = sink.value.args[0]
                if (not isinstance(expr, ast.Call) or not isinstance(expr.func, ast.Attribute)
                        or expr.func.value is not call or expr.func.attr != "encode" or expr.keywords
                        or len(expr.args) > 1 or (expr.args and expr.args[0].value not in ("utf-8", "utf8", "ascii"))):
                    return {"reason": "Expected strict UTF-8 or ASCII encoding"}
                if not any(isinstance(stmt, ast.Import) and any(
                        alias.name == "zlib" and not alias.asname for alias in stmt.names)
                        for stmt in driver.body):
                    return {"reason": "Expected a direct zlib import"}
                config["encoding"] = expr.args[0].value if expr.args else "utf-8"
                reduction = "crc32"
                stages.extend(["str.encode", "zlib.crc32"])
            elif isinstance(sink, ast.AugAssign):
                reduction = "sum"
                stages.append("sum")
        if len(stages) < 2:
            return {"reason": "No compatible downstream function or reduction"}
        config["stages"] = stages
        config["reduction"] = reduction
        mapped = f"{alias}({fn}, {items}, {secondary})"
        if reduction:
            mapped = f"{alias}({fn}, {items}, {secondary}, {dest})"
    if index:
        mapped = mapped[:-1] + f", _site={index})"
    # Only fuse an immediate, strict UTF-8 conversion. Other codecs and
    # error handlers must retain their original Python semantics.
    config["utf8"] = False
    if isinstance(node, ast.For) and not adapt and not config.get("standard") and not config.get("pipeline"):
        for expr in ast.walk(node.body[-1]):
            if (isinstance(expr, ast.Call) and isinstance(expr.func, ast.Attribute)
                    and expr.func.value is call and expr.func.attr == "encode"
                    and not expr.keywords and (not expr.args or (len(expr.args) == 1
                    and isinstance(expr.args[0], ast.Constant)
                    and expr.args[0].value in ("utf-8", "utf8")))):
                call = expr
                config["utf8"] = True
                break
    if reduction:
        replacement = f"{dest} = {mapped}"
    elif isinstance(node, ast.ListComp):
        replacement = f"list({mapped})"
    else:
        class Replace(ast.NodeTransformer):
            def visit_Call(self, target):
                if target is call:
                    return ast.Name(value, ast.Load())
                return self.generic_visit(target)
        sink = Replace().visit(node.body[-1])
        replacement = f"for {value} in {mapped}:\n    {ast.unparse(sink)}"
    entrypoint = "map_items"
    if config.get("pipeline"):
        entrypoint = "reduce_items" if reduction else "pipeline_items"
    export = json.loads((Path(config["crate"]) / "rust-anything.json").read_text())["exports"]
    entry = next(e for e in export if e["name"] == config["symbol"])
    params = entry["params"]
    config["dictionary"] = (isinstance(node, ast.ListComp) and entry.get("returns") in ("int", "boolean")
                            and not adapt and bool(params) and params[0].get("ts_type") == "string")
    fields = (config["bridge"] or {}).get("fields", [])
    if not params or params[0].get("optional") or params[0].get("rest"):
        return {"reason": "Expected one required leading item"}
    if config["bridge"]:
        # Retain the Phase 6 exact-type checks even when the scalar wrapper
        # is bypassed. The bridge module has normalized scalar annotations.
        module = ast.parse(Path(config["symbol"] + ".py").read_bytes())
        bridge = next(f for f in module.body if isinstance(f, ast.FunctionDef) and f.name == config["symbol"])
        config["types"] = [a.annotation.id for a in bridge.args.args]
    defaults = []
    for p in params[1:]:
        if p["name"].startswith("turbo_field") and p["name"][11:] in fields:
            continue
        if p.get("rest") or not p.get("optional"):
            return {"reason": "Additional required call arguments cannot be batched"}
        try:
            fixed = ast.literal_eval(p.get("default", "None"))
        except (SyntaxError, ValueError):
            fixed = None  # Rust Anything represents unresolved optional values by None.
        if type(fixed) not in (bool, int, float, str, type(None)):
            return {"reason": "Expected immutable scalar defaults"}
        defaults.append(fixed)
    batch_class = "".join(p[:1].upper() + p[1:] for p in config["symbol"].split("_")) + "Batch"
    config.update(adapter=adapt, defaults=defaults, fields=fields, batch_class=batch_class)
    return {"line": node.lineno, "call": fn, "parameter": params[0]["name"],
            "replacement": replacement, "entrypoint": entrypoint, "config": config}


if __name__ == "__main__":
    print(json.dumps(plan(json.loads(sys.argv[1]))))
