"""Composition and audit checks using a stand-in for the generated extension."""
import ast
import contextlib
import io
import json
import os
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib


plan = runpy.run_path("src/batch_plan.py")["plan"]
runtime = runpy.run_path("src/batch_runtime.py")
reduce_items = runtime["reduce_items"]
pipeline_items = runtime["pipeline_items"]


class TestPlan(unittest.TestCase):
    def rewrite(self, source):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "job.py"
            path.write_bytes(source.encode())
            (root / "rust-anything.json").write_text(json.dumps({"exports": [
                {"name": "encode", "params": [{"name": "text"}]}
            ]}))
            return plan(dict(name="encode", symbol="encode", file=str(path), script=str(path),
                             pipeline=True, size=64, bridge=None, crate=str(root),
                             ports={"width": "rust/width-rs", "encode": "rust/encode-rs"}))

    def test_two_retained_calls(self):
        code = "n=2\nfor i in range(20):\n    value = f'row {i}'\n    n += width(mod.encode(value))"
        r = self.rewrite(code)
        self.assertEqual(r["config"]["stages"], ["encode", "width", "sum"])
        self.assertIn("reduce_items as _turbo_map", r["source"])
        self.assertIn(", width, n)", r["source"])
        self.assertNotIn("width(mod.encode", r["source"])
        ast.parse(r["source"])
        r = self.rewrite("out = [mod.width(encode(x)) for x in words]")
        self.assertIsNone(r["config"]["reduction"])
        self.assertIn("list(_turbo_map(encode, words, mod.width))", r["source"])

    def test_deep_chain_and_limit(self):
        code = "n=7\nfor i in range(30):\n    n += width(mod.encode(mod.encode(i)))"
        result = self.rewrite(code)
        self.assertEqual(result["config"]["stages"], ["encode", "encode", "width", "sum"])
        self.assertTrue(result["config"]["next"]["repeat"])
        self.assertEqual(result["config"]["tail"][0]["symbol"], "width")
        self.assertIn("(mod.encode, width), n)", result["source"])
        for expr in ("encode(" * 9 + "x" + ")" * 9, "width(unknown(encode(x)))",
                     "width(x.encode(encode(x)))", "width(encode(encode(x), force=True))"):
            self.assertIn("reason", self.rewrite(f"out = [{expr} for x in names]"))

    def test_only_strict_crc_sinks(self):
        template = "import zlib\nfor i in range(7):\n    n=zlib.crc32(encode(i).encode({}), n)"
        for encoding in ("", "'utf-8'", "'ascii'"):
            r = self.rewrite(template.format(encoding))
            self.assertEqual(r["config"]["stages"], ["encode", "str.encode", "zlib.crc32"])
            self.assertIn("n = _turbo_map", r["source"])
        for encoding in ("'latin1'", "'ascii', 'ignore'", "codec"):
            self.assertIn("reason", self.rewrite(template.format(encoding)))

    def test_wrapper_and_vetoes(self):
        r = self.rewrite("def pad(x):\n    if not x: return 0\n    return encode(x) + 7\n"
                         "for i in range(12):\n    out.append(pad(i))")
        self.assertEqual(r["config"]["adapter"], {"empty": 0, "add": 7})
        for bad in ["out = [encode(x) for x in items]",
                    "out = [unknown(encode(x)) for x in items]",
                    "out = [width(encode(x), 9) for x in items]",
                    "out = [x.width(encode(x)) for x in items]",
                    "for x in range(5):\n    n += width(encode(n + x))",
                    "for x in range(5):\n    n += width(encode(read(x)))"]:
            self.assertIn("reason", self.rewrite(bad), bad)


class TestRuntime(unittest.TestCase):
    def setUp(self):
        self.config = {"size": 2, "reduction": "sum"}
        self.seeds = []
        def native(chunk, seed, audit):
            self.seeds.append(seed)
            if self.config["reduction"] == "crc32":
                values = [x.upper() for x in chunk]
                state = zlib.crc32("".join(values).encode(), seed)
            else:
                values = [len(x.upper()) for x in chunk]
                state = sum(values)
            return (values if audit else []), state

        for ctx in [patch.dict(reduce_items.__globals__, _CONFIG=self.config,
                               _binding=lambda fn: (native, []), _downstream=lambda fn: True),
                    patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="1"),
                    contextlib.redirect_stderr(io.StringIO())]:
            ctx.__enter__()
            self.addCleanup(ctx.__exit__, None, None, None)

    def test_ordered_chain_audit_and_fallback(self):
        chain = (str.upper, len)
        self.assertEqual(reduce_items(str.upper, ["ß", "東京", "a"], chain, 5), 10)
        with self.assertRaisesRegex(RuntimeError, "item 0"):
            reduce_items(str.upper, ["a"], (lambda s: s * 2, len), 0)
        with patch.dict(reduce_items.__globals__, _binding=lambda fn: None), patch.dict(
                os.environ, RUST_ANYTHING_MODE="old", _RUST_TURBO_BATCH_AUDIT="0"):
            self.assertEqual(reduce_items(str.upper, ["a"], (lambda s: s * 2, len), 7), 9)

    def test_ordered_sum_tail_and_empty(self):
        words = ["ß", "a", "東京"]
        for audit in ("1", "0"):
            with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT=audit):
                self.assertEqual(reduce_items(str.upper, iter(words), len, 2**90), 2**90 + 5)
        self.assertEqual(reduce_items(str.upper, [], len, 76), 76)

    def test_crc_preserves_order_seed_and_unicode(self):
        self.config.update(reduction="crc32", encoding="utf-8")
        words = ["東京", "abc", "", "Ω", "🍵"]
        result = reduce_items(str.upper, words, None, 75)
        self.assertEqual(result, zlib.crc32("".join(words).upper().encode(), 75))
        self.assertEqual(self.seeds[:2], [75, zlib.crc32("東京ABC".encode(), 75)])

    def test_item_and_reduction_vetoes(self):
        with self.assertRaisesRegex(RuntimeError, "item 0"):
            reduce_items(str.upper, ["abc"], lambda s: 1, 0)
        with patch.dict(reduce_items.__globals__, _binding=lambda fn: (lambda *args: ([3], 0), [])):
            with self.assertRaisesRegex(RuntimeError, "reduction"):
                reduce_items(str.upper, ["abc"], len, 0)

    def test_disabled_native_and_strict_binding(self):
        with patch.dict(reduce_items.__globals__, _downstream=lambda fn: False):
            with self.assertRaisesRegex(RuntimeError, "binding"):
                reduce_items(str.upper, ["abc"], len, 0)
            with patch.dict(os.environ, _RUST_TURBO_BATCH_AUDIT="0", RUST_ANYTHING_MODE="old"):
                self.assertEqual(reduce_items(str.upper, ["a", "abcd"], len, 2), 7)
                self.config.update(reduction=None)
                self.assertEqual(list(pipeline_items(str.upper, ["a", "abcd"], len)), [1, 4])


if __name__ == "__main__":
    unittest.main()
