"""Encode internationalized links for a documentation index."""
from pathlib import Path
import mdurl
import zlib

assert Path(mdurl.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    checksum = 0
    for index in range(38000):
        url = f"https://example.org/guide/{index}/São Paulo/東京?q=one%20two&group=Q{index % 4 + 1}#résumé"
        checksum = zlib.crc32(mdurl.encode(url).encode("ascii"), checksum)
    print(checksum)


if __name__ == "__main__":
    main()
