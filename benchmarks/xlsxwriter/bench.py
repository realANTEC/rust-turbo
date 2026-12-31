"""Calculate auto-fit widths for a batch of spreadsheet descriptions."""
from pathlib import Path
import xlsxwriter
from xlsxwriter.utility import cell_autofit_width
import zlib

assert Path(xlsxwriter.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    widths = []
    for index in range(70000):
        label = (f"Warehouse {index:05d} — São Paulo / Zürich | summary of items shipped, "
                 f"back orders, returns and outstanding invoices for Q{index % 4 + 1} (USD)")
        widths.append(cell_autofit_width(label))
    print(len(widths), max(widths), zlib.crc32(str(widths).encode()))


if __name__ == "__main__":
    main()
