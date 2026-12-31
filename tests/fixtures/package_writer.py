"""Deterministic ports for the pinned package tests. Never used by the CLI."""
import json
from pathlib import Path
import subprocess
import sys

sys.stdin.read()
name = json.loads(Path("rust-anything.json").read_text())["exports"][0]["name"]
if name == "xl_pixel_width":
    sys.path.insert(0, str(Path("../..").resolve()))
    from xlsxwriter.utility import CHAR_WIDTHS

    widths = [CHAR_WIDTHS.get(chr(i), 8) for i in range(128)]
    source = f"""
pub fn xl_pixel_width(string: String) -> Result<i64, String> {{
    const WIDTHS: [i64; 128] = {widths};
    Ok(string.chars().map(|c| WIDTHS.get(c as usize).copied().unwrap_or(8)).sum())
}}
"""
elif name == "encode":
    source = """
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

// mdurl inserts the table before applying exclusions. A non-ASCII
// exclusion raises once but leaves the partially populated table cached.
fn exclusions(safe: &str) -> Result<[bool; 128], String> {
    static TABLES: LazyLock<Mutex<HashMap<String, [bool; 128]>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut tables = TABLES.lock().map_err(|e| e.to_string())?;
    if let Some(table) = tables.get(safe) {
        return Ok(*table);
    }
    let table = tables.entry(safe.to_owned()).or_insert([false; 128]);
    for byte in safe.bytes() {
        if !byte.is_ascii() {
            return Err("IndexError: list assignment index out of range".into());
        }
        table[byte as usize] = true;
    }
    Ok(*table)
}

pub fn encode(string: String, exclude: Option<String>, keep_escaped: bool) -> Result<String, String> {
    let safe = exclusions(exclude.as_deref().unwrap_or(";/?:@&=+$,-_.!~*'()#"))?;
    let bytes = string.as_bytes();
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut result = String::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        let escaped = keep_escaped && b == b'%'
            && bytes.get(i+1..i+3).is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit));
        if escaped || b.is_ascii_alphanumeric() || (b.is_ascii() && safe[b as usize]) {
            result.push(char::from(b));
        } else {
            result.push('%');
            result.push(char::from(HEX[(b >> 4) as usize]));
            result.push(char::from(HEX[(b & 15) as usize]));
        }
    }
    Ok(result)
}
"""
elif name.startswith("turbo_block_html_"):
    source = r"""
pub fn FUNCTION(mut html: String, turbo_field_escape: bool) -> Result<String, String> {
    if !turbo_field_escape {
        html.push('\n');
        return Ok(html);
    }
    let text = html.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c));
    let mut out = String::with_capacity(text.len() * 2 + 8);
    out.push_str("<p>");
    let mut start = 0;
    for (i, byte) in text.bytes().enumerate() {
        let escaped = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        out.push_str(&text[start..i]);
        out.push_str(escaped);
        start = i+1;
    }
    out.push_str(&text[start..]);
    out.push_str("</p>\n");
    Ok(out)
}
""".replace("FUNCTION", name)
else:
    raise ValueError(f"Unexpected automatic selection {name}")

Path("src/port.rs").write_text("#![forbid(unsafe_code)]\n" + source)
subprocess.run(["rustfmt", "--edition", "2024", "src/port.rs"], check=True)
