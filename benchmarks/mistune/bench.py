"""Render a collection of Markdown release notes to HTML."""
from pathlib import Path
import mistune
import zlib

assert Path(mistune.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    render = mistune.create_markdown()
    checksum = 0
    for i in range(1800):
        doc = (f"# Release {i}\n\nSee [notes](/docs/{i}) for **changes** and `examples`.\n\n"
               "- Added a table of contents\n- Updated _search_ support\n\n"
               "> Read the guide before upgrading.\n\n```python\nprint('ready')\n```\n")
        checksum = zlib.crc32(render(doc).encode(), checksum)
    print(checksum)


if __name__ == "__main__":
    main()
