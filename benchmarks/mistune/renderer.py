"""Render raw HTML blocks, including a mixture of entities and Unicode."""
from pathlib import Path
import zlib
import mistune

assert Path(mistune.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    renderer = mistune.HTMLRenderer(escape=True)
    body = ('<a href="/?a=1&b=2" title="東京">A & B</a>\n' * 96)
    checksum = 0
    for i in range(10000):
        block = f"  <section id=\"part-{i}\">\n{body}</section>  \n"
        checksum = zlib.crc32(renderer.block_html(block).encode(), checksum)
    print(checksum)


if __name__ == "__main__":
    main()
