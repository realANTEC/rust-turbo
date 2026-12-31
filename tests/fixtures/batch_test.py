"""Independent-loop selection, order and tail handling without native compilation."""
import contextlib
import io
import json
import os
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

plan = runpy.run_path("src/batch_plan.py")["plan"]
runtime = runpy.run_path("src/batch_runtime.py")["map_items"]


class FakeBatch:
    chunks = []

    def __init__(self, items):
        self.items = items
        self.chunks.append(items)

    def run(self, scale):
        return [scale * i for i in self.items]


class TestRuntime(unittest.TestCase):
    def setUp(self):
        FakeBatch.chunks = []
        config = {"size": 3, "adapter": {}}
        scope = patch.dict(runtime.__globals__, _CONFIG=config, _binding=lambda fn: (FakeBatch, [2]))
        scope.start()
        self.addCleanup(scope.stop)
        self.config = config

    def test_short_tail_order_and_empty(self):
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"), contextlib.redirect_stderr(io.StringIO()) as log:
            self.assertEqual(list(runtime(lambda x: x*2, iter([2, 5, 3, 4]))), [4, 10, 6, 8])
            self.assertEqual(list(runtime(lambda x: x*2, [])), [])
        self.assertEqual(FakeBatch.chunks, [[2, 5, 3], [4]])
        self.assertIn("TURBO_BATCH 2 4", log.getvalue())

    def test_lazy_bounded_input_and_scalar_fallback(self):
        self.assertEqual(next(runtime(lambda x: x*2, range(100000))), 0)
        self.assertEqual(FakeBatch.chunks, [[0, 1, 2]])
        with patch.dict(runtime.__globals__, _binding=lambda fn: None), patch.dict(os.environ, RUST_ANYTHING_MODE="old", _RUST_TURBO_BATCH_AUDIT="0"):
            self.assertEqual(list(runtime(lambda x: x+1, [3])), [4])

    def test_differential_veto(self):
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"):
            with self.assertRaisesRegex(RuntimeError, "item 1"):
                list(runtime(lambda x: x, [0, 1]))
        with patch.object(FakeBatch, "run", lambda self, scale: []):
            with self.assertRaisesRegex(RuntimeError, "number of batch results"):
                list(runtime(lambda x: x, [0]))

    def test_owned_utf8_and_scalar_fallback(self):
        self.config.update(owned=True, utf8=True)
        words = ["", "東京", "naïve", "🪐"]
        expected = [s.encode() for s in words]
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"):
            def direct(items):
                return [s.encode() for s in items]
            with patch.dict(runtime.__globals__, _binding=lambda fn: (direct, [])):
                self.assertEqual(list(runtime(str, words)), expected)
            with patch.dict(runtime.__globals__, _binding=lambda fn: (list, [])):
                with self.assertRaisesRegex(RuntimeError, "item 0"):
                    list(runtime(str, words))
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="0", RUST_ANYTHING_MODE="old"):
            with patch.dict(runtime.__globals__, _binding=lambda fn: None):
                self.assertEqual(list(runtime(str, words)), expected)

    def test_dictionary_expands_duplicates_and_resets_between_chunks(self):
        self.config.update(owned=True, dictionary=True)
        chunks = []
        def direct(items):
            chunks.append(items)
            return [len(x) for x in items]
        words = ("Résumé", "", "Résumé", "東京", "", "東京", "")
        with patch.dict(runtime.__globals__, _binding=lambda fn: (direct, [])), \
             patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"), \
             contextlib.redirect_stderr(io.StringIO()) as log:
            self.assertEqual(list(runtime(len, words)), list(map(len, words)))
        self.assertEqual(chunks, [["Résumé", ""], ["東京", ""], [""]])
        self.assertIn("TURBO_BATCH 3 7 5 ", log.getvalue())

    def test_non_string_inputs_are_never_merged(self):
        self.config.update(owned=True, dictionary=True)
        values = [False, 0, 0, True, 1]
        with patch.dict(runtime.__globals__, _binding=lambda fn: (list, [])):
            self.assertEqual(list(map(type, runtime(str, values))), list(map(type, values)))

    def test_method_type_guard(self):
        self.config["types"] = ["int", "int"]
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"):
            with self.assertRaisesRegex(RuntimeError, "type guard"):
                list(runtime(lambda x: x*2, [True, 2]))
        with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="0", RUST_ANYTHING_MODE=""):
            self.assertEqual(list(runtime(str, [True, 2])), ["True", "2"])
        self.assertEqual(FakeBatch.chunks, [])

    def test_required_native_refuses_fallback(self):
        with patch.dict(runtime.__globals__, _binding=lambda fn: None), patch.dict(os.environ, RUST_ANYTHING_MODE="new"):
            with self.assertRaisesRegex(RuntimeError, "native extension"):
                list(runtime(lambda x: x, [3]))

    def test_wrapper_adjustment(self):
        self.config["adapter"] = {"add": 7, "empty": 0}
        self.assertEqual(list(runtime(lambda x: x*2+7 if x else 0, [0, 1, 2])), [0, 9, 11])


class TestPlan(unittest.TestCase):
    def rewrite(self, source, **options):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "job.py"
            path.write_bytes(source.encode())
            (root / "rust-anything.json").write_text(json.dumps({"exports": [
                {"name":"scale", "params":[{"name":"n"}]}
            ]}))
            return plan(dict(name="scale", symbol="scale", file=str(path), script=str(path),
                             size=64, bridge=None, crate=str(root), **options))

    def test_multiple_sites_utf8_and_replanning(self):
        source = ('label = "東京"; x, y = [scale(i) for i in a], [scale(i) for i in b]\n'
                  'z = [scale(i) for i in a if i]\n')
        plan = self.rewrite(source, multiple=True)
        self.assertEqual(plan["lines"], [1, 1])
        self.assertEqual(plan["source"].count("_turbo_map("), 2)
        self.assertIn("if i]", plan["source"])
        scope = {"a": [1, 2, 3], "b": [5, 6], "scale": lambda x: x*3}
        with patch.dict("sys.modules", {"_turbo_batch": type("Runtime", (), {"map_items": lambda fn, xs, **kw: map(fn, xs)})}):
            exec(plan["source"], scope)
        self.assertEqual((scope["x"], scope["y"]), ([3, 6, 9], [15, 18]))
        second = self.rewrite(plan["source"] + "w = [scale(i) for i in a]", multiple=True, slot=2)
        self.assertIn("from _turbo_batch_2 import map_items as _turbo_map_2", second["source"])
        self.assertIn("w = list(_turbo_map_2(scale, a))", second["source"])
        self.assertEqual(second["source"].count("_turbo_map("), 2)
        self.assertIn("reason", self.rewrite(second["source"], multiple=True, slot=2))

    def test_loop_variable_rebinding_and_liveness(self):
        code = "for i in range(7):\n    x += scale(i)\nfor i in range(5):\n    y += scale(i)"
        grouped = self.rewrite(code, multiple=True)
        self.assertEqual(grouped["lines"], [1, 3])
        self.assertIn("_site=1", grouped["source"])
        self.assertIn("reason", self.rewrite(code + "\nprint(i)", multiple=True))
        iterator = self.rewrite(code.replace("range(5)", "range(i)"), multiple=True)
        self.assertEqual(iterator["lines"], [3])

    def test_independent_audit_counts(self):
        self_config = {"size": 3, "adapter": {}, "slot": 2}
        with patch.dict(runtime.__globals__, _CONFIG=self_config, _binding=lambda fn: (FakeBatch, [2])), \
             contextlib.redirect_stderr(io.StringIO()) as log:
            for slot in ["1", "2"]:
                with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT=slot):
                    list(runtime(lambda x: x * 2, range(7)))
        self.assertEqual(log.getvalue().count("TURBO_BATCH 3 7 7"), 1)

    def test_comprehension_and_reduction(self):
        r = self.rewrite("print([scale(x) for x in data])")
        self.assertIn("list(_turbo_map(scale, data))", r["source"])
        r = self.rewrite("total=0\nfor i in range(35):\n    x=i+2\n    total += scale(x)\nprint(total)")
        self.assertIn("total += _turbo_value", r["source"])
        self.assertTrue(r["source"].endswith("print(total)"))

    def test_rewritten_loop_preserves_output_and_future_import(self):
        code = ('#!/usr/bin/env python\n"""driver"""\nfrom __future__ import annotations\n'
                'out = []\nfor i in range(7):\n    out.append(scale(i + 2))')
        rewritten = self.rewrite(code)["source"]
        self.assertTrue(rewritten.startswith(code.split("out =")[0]))
        env = {"scale": lambda x: x * 3}
        with patch.dict("sys.modules", {"_turbo_batch": type("Runtime", (), {"map_items": map})}):
            exec(rewritten, env)
        self.assertEqual(env["out"], [6, 9, 12, 15, 18, 21, 24])

    def test_only_strict_utf8_sinks_are_fused(self):
        for args, fused in [("", True), ("'utf-8'", True), ("'ascii'", False),
                            ("'utf-8', 'replace'", False)]:
            code = f"for i in range(12):\n    crc = zlib.crc32(scale(i).encode({args}), crc)"
            result = self.rewrite(code)
            self.assertEqual(result["config"]["utf8"], fused)
            self.assertEqual("_turbo_value.encode" in result["source"], not fused)

    def test_reject_dependency_side_effect_and_ambiguity(self):
        for code in [
            "for i in range(12):\n    total += scale(total + i)",
            "for i in range(12):\n    total += scale(read(i))",
            "for i in range(12):\n    total += scale(i)\nprint(i)",
            "print([scale(i) for i in data if i])",
            "print([scale.scale(scale) for scale in data])",
            "def _turbo_map(): pass\nprint([scale(x) for x in data])",
            "print([scale(i) for i in a], [scale(i) for i in b])",
            "for i in range(12):\n    total += scale(i)\n    notify()",
        ]:
            self.assertIn("reason", self.rewrite(code), code)


if __name__ == "__main__":
    unittest.main()
