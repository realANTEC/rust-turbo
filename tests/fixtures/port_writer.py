"""Local stand-in for Codex used only by the opt-in end-to-end test.

Give Rust Anything two real ports and a deliberately incorrect middle port.
All compilation, replay, verification and benchmarking use the real engine.
"""
import json
from pathlib import Path
import sys

sys.stdin.read()
name = json.loads(Path("rust-anything.json").read_text())["exports"][0]["name"]
body = {
    "count_vowels": 'b"aeiouAEIOU".contains(c)',
    "count_digits": "c.is_ascii_alphabetic()",  # wrong on purpose
    "count_spaces": "*c == b' '",
}[name]
Path("src/port.rs").write_text(
    f"""#![forbid(unsafe_code)]

pub fn {name}(text: String) -> Result<i64, String> {{
    Ok(text.bytes().filter(|c| {body}).count() as i64)
}}
"""
)
import subprocess

subprocess.run(["rustfmt", "--edition", "2024", "src/port.rs"], check=True)
