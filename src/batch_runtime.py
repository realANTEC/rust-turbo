"""Generated runtime for one verified scalar mapping. No dependencies outside the trial."""
import importlib
from importlib.machinery import ExtensionFileLoader
from itertools import islice
import json
import os
from pathlib import Path
import sys
import types


_SCALARS = {"str": str, "int": int, "float": float, "bool": bool}


def _binding(fn):
    spec = _CONFIG
    if os.environ.get("RUST_ANYTHING_MODE") == "old":
        return
    symbol = spec["symbol"]
    target = fn
    fixed = list(spec["defaults"])
    if spec["bridge"] or spec["adapter"]:
        code = getattr(fn, "__code__", None)
        if code is None or Path(code.co_filename).resolve() != (Path(__file__).parent / spec["file"]).resolve():
            return
    if spec["bridge"]:
        if "." in spec["name"]:
            owner = getattr(fn, "__self__", None)
            if isinstance(owner, type):
                cls = owner
            elif owner is not None:
                cls = type(owner)
            else:
                cls = None
            if cls is not None and (cls is not fn.__globals__.get(spec["name"].split(".")[0])
                                    or getattr(cls, fn.__name__, None) not in (fn, getattr(fn, "__func__", None))):
                return
            if spec["fields"] and owner is None:
                return
            for dependency in spec["bridge"]["helpers"]:
                name = dependency.split("::")[-1]
                if "." in name and name.split(".")[-1] in getattr(owner, "__dict__", {}):
                    return
            fixed.extend(getattr(owner, field) for field in spec["fields"])
        if [type(x) for x in fixed] != [_SCALARS[name] for name in spec["types"][1:]]:
            return
        if symbol not in getattr(getattr(fn, "__code__", None), "co_names", ()):
            return
        target = getattr(importlib.import_module(symbol), symbol)
    elif spec["adapter"]:
        target = getattr(fn, "__globals__", {}).get(symbol)
    if not isinstance(target, types.BuiltinFunctionType):
        return
    native = sys.modules.get(target.__module__)
    if not isinstance(getattr(native, "__loader__", None), ExtensionFileLoader) or getattr(native, symbol, None) is not target:
        return
    root = (Path(__file__).parent / spec["crate"] / "python").resolve()
    if root not in Path(native.__file__).resolve().parents:
        return
    entry = "_turbo_owned" if spec.get("owned") else spec["batch_class"]
    cls = getattr(native, "_turbo_pipeline" if spec.get("pipeline") else entry, None)
    if cls is not None:
        return cls, fixed


def _chunks(items, size):
    if type(items) in (list, tuple):
        for offset in range(0, len(items), size):
            yield items[offset:offset + size]
    else:
        iterator = iter(items)
        while chunk := list(islice(iterator, size)):
            yield chunk


def _scalar(fn, x):
    value = fn(x)
    return value.encode() if _CONFIG.get("utf8") else value


def _counts(calls, count, transferred, peak, site):
    suffix = f" {site}" if site else ""
    print(f"TURBO_BATCH {calls} {count} {transferred} {peak}{suffix}", file=sys.stderr)


def map_items(fn, items, *, _site=0):
    """Map one independent scalar function in bounded, ordered chunks."""
    audit = os.environ.get("_RUST_TURBO_BATCH_AUDIT") == str(_CONFIG.get("slot", 1))
    binding = _binding(fn)
    if not binding:
        if audit or os.environ.get("RUST_ANYTHING_MODE") == "new":
            raise RuntimeError("Expected a batch from this project's native extension")
        yield from (_scalar(fn, x) for x in items)
        return
    batch, fixed = binding
    adapter = _CONFIG["adapter"]
    item_type = _SCALARS[_CONFIG["types"][0]] if _CONFIG.get("types") else None
    owned = _CONFIG.get("owned")
    # Compact repeated exact strings within a chunk. Only plain immutable
    # integer/boolean outputs qualify. Never share a cache between chunks.
    dictionary = _CONFIG.get("dictionary") and type(items) in (list, tuple)
    if dictionary:
        sample = items[:4096]
        dictionary = (all(type(x) is str for x in sample)
                      and len(set(sample)) * 4 <= len(sample) * 3)
    calls = count = transferred = peak = 0
    for chunk in _chunks(items, _CONFIG["size"]):
        if item_type and any(type(x) is not item_type for x in chunk):
            if audit or os.environ.get("RUST_ANYTHING_MODE") == "new":
                raise RuntimeError("Batch would bypass a scalar type guard")
            yield from (_scalar(fn, x) for x in chunk)
            continue
        inputs = chunk
        if dictionary and all(type(x) is str for x in chunk):
            inputs = list(dict.fromkeys(chunk))
        values = batch(inputs, *fixed) if owned else batch(inputs).run(*fixed)
        if len(values) != len(inputs):
            raise RuntimeError("Incorrect number of batch results")
        if inputs is not chunk:
            lookup = dict(zip(inputs, values))
            values = list(map(lookup.__getitem__, chunk))
        if _CONFIG.get("utf8") and not owned:
            values = [v.encode() for v in values]
        if adapter:
            if "empty" in adapter:
                values = [v + adapter["add"] if x else adapter["empty"] for x, v in zip(chunk, values)]
            else:
                values = [v + adapter["add"] for v in values]
        if audit:
            for i, (x, value) in enumerate(zip(chunk, values)):
                expected = _scalar(fn, x)
                peak = max(peak, sys.getsizeof(x) + sys.getsizeof(value))
                if type(value) is not type(expected) or value != expected:
                    raise RuntimeError(f"Batch differs from the scalar function at item {count+i}")
            calls += 1
            count += len(chunk)
            transferred += len(inputs)
        yield from values
    if audit:
        _counts(calls, count, transferred, peak, _site)


def _downstream(fn):
    specs = ([_CONFIG["next"]] + _CONFIG.get("tail", [])) if "next" in _CONFIG else []
    functions = _functions(fn)
    return len(specs) == len(functions) and all(
        _native_stage(f, spec) for f, spec in zip(functions, specs))


def _functions(other):
    if other is None:
        return ()
    return other if type(other) is tuple else (other,)


def _apply(fn, other, item):
    result = fn(item)
    for stage in _functions(other):
        result = stage(result)
    return result


def _native_stage(fn, spec):
    if not isinstance(fn, types.BuiltinFunctionType):
        return False
    module = sys.modules.get(fn.__module__)
    root = (Path(__file__).parent / spec["crate"] / "python").resolve()
    return (isinstance(getattr(module, "__loader__", None), ExtensionFileLoader)
            and getattr(module, spec["symbol"], None) is fn
            and root in Path(module.__file__).resolve().parents)


def _fold(state, values):
    if _CONFIG["reduction"] == "crc32":
        import zlib
        for text in values:
            state = zlib.crc32(text.encode(_CONFIG["encoding"]), state)
    else:
        for value in values:
            state += value
    return state


def pipeline_items(fn, items, other=None, seed=0, *, _site=0):
    """Carry only the reduction state across chunks. Audit returns each value too."""
    audit = os.environ.get("_RUST_TURBO_BATCH_AUDIT") == str(_CONFIG.get("slot", 1))
    strict = audit or os.environ.get("RUST_ANYTHING_MODE") == "new"
    binding = _binding(fn)
    reduction = _CONFIG["reduction"]
    if not _downstream(other) or (reduction and type(seed) is not int):
        binding = None
    item_type = _SCALARS[_CONFIG["types"][0]] if _CONFIG.get("types") else str
    calls = count = peak = 0
    for chunk in _chunks(items, _CONFIG["size"]):
        if not binding or any(type(x) is not item_type for x in chunk):
            if strict:
                raise RuntimeError("Pipeline binding or scalar guard mismatch")
            values = [_apply(fn, other, x) for x in chunk]
            if reduction:
                seed = _fold(seed, values)
                yield seed
            else:
                yield from values
            continue
        native, fixed = binding
        initial = (seed & 0xffffffff) if reduction == "crc32" else 0
        values, state = native(chunk, initial, audit, *fixed)
        if len(values) != (len(chunk) if audit or not reduction else 0):
            raise RuntimeError("Incorrect pipeline output length")
        if reduction == "sum":
            state += seed
        if audit:
            expected = []
            for i, (x, actual) in enumerate(zip(chunk, values)):
                value = _apply(fn, other, x)
                if type(actual) is not type(value) or actual != value:
                    raise RuntimeError(f"Pipeline differs at item {count+i}")
                expected.append(value)
                peak = max(peak, sys.getsizeof(x) + sys.getsizeof(value))
            if reduction and (type(state) is not int or state != _fold(seed, expected)):
                raise RuntimeError(f"Pipeline reduction differs at chunk {calls}")
            calls += 1
            count += len(chunk)
        if reduction:
            seed = state
            yield seed
        else:
            yield from values
    if audit:
        _counts(calls, count, count, peak, _site)


def reduce_items(fn, items, other, seed, *, _site=0):
    for state in pipeline_items(fn, items, other, seed, _site=_site):
        seed = state
    return seed
