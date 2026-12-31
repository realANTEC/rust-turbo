"""Compare complete XLSX bytes from two working directories with turbo compare."""
import datetime
import hashlib
import io
import os
from pathlib import Path
import sys

root = Path.cwd()
sys.path.insert(0, str(root))
os.environ["RUST_ANYTHING_MODE"] = "new"
os.environ.pop("RUST_ANYTHING_UNIT_XL_PIXEL_WIDTH", None)

import xlsxwriter
from xlsxwriter.worksheet import xl_pixel_width

assert Path(xlsxwriter.__file__).resolve().parent.parent == root
if (root / "rust").is_dir():
    assert xl_pixel_width.__module__ == "xl_pixel_width_rs._native"


def main():
    output = io.BytesIO()
    with xlsxwriter.Workbook(output, {"in_memory": True}) as book:
        # Keep workbook metadata identical between processes.
        book.set_properties({"created": datetime.datetime(2025, 1, 1)})
        sheet = book.add_worksheet("Orders")
        header = book.add_format({"bold": True, "bg_color": "#CDEBDD"})
        money = book.add_format({"num_format": "$#,##0.00"})
        sheet.write_row(0, 0, ["Order", "Description", "Amount"], header)
        for index in range(35000):
            label = (f"Warehouse {index:05d} — São Paulo / Zürich | summary of items shipped, "
                     f"back orders, returns and outstanding invoices for Q{index % 4 + 1} (USD)")
            sheet.write_number(index + 1, 0, index)
            sheet.write_string(index + 1, 1, label)
            sheet.write_number(index + 1, 2, (index % 89000) / 100, money)
        sheet.autofit()
    print(len(output.getvalue()), hashlib.sha256(output.getvalue()).hexdigest())


if __name__ == "__main__":
    main()
