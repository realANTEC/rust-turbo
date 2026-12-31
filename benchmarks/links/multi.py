"""Build a spreadsheet index with two text columns and a URL checksum."""
from pathlib import Path
import zlib

import mdurl
import xlsxwriter
from xlsxwriter.utility import xl_pixel_width

for package in (mdurl, xlsxwriter):
    assert Path(package.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    records = [f"Section {i}: " + "Documentation and installation notes " * 26
               for i in range(100)]
    primary = records * 150
    secondary = records[::-1] * 150
    titles = [xl_pixel_width(text) for text in primary]
    captions = [xl_pixel_width(text) for text in secondary]
    checksum = 0
    path = "guide/東京/São Paulo/résumé/" * 26
    for i in range(12500):
        url = f"https://example.org/{path}?item={i}#support"
        checksum = zlib.crc32(mdurl.encode(url).encode(), checksum)
    print(zlib.crc32(str((titles, captions)).encode()), checksum)


if __name__ == "__main__":
    main()
