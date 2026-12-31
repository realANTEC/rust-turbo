"""Measure the widths of long product specifications in a parts catalog."""
from pathlib import Path
import zlib

import xlsxwriter
from xlsxwriter.utility import xl_pixel_width

assert Path(xlsxwriter.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    # Each part has a compatibility list. Reuse that list across warehouse rows.
    parts = [
        f"Assembly {i:05d}. Compatible with " + ", ".join(
            f"Model {i+j:05d} (revision {j % 8 + 1})" for j in range(80)
        )
        for i in range(1000)
    ]
    descriptions = parts * 80
    widths = [xl_pixel_width(description) for description in descriptions]
    print(len(widths), max(widths), zlib.crc32(str(widths).encode()))


if __name__ == "__main__":
    main()
