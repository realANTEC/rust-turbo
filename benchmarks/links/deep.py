"""Exercise two escaping passes followed by spreadsheet width and a running sum."""
from pathlib import Path
import mdurl
import xlsxwriter
from xlsxwriter.utility import xl_pixel_width

for package in (mdurl, xlsxwriter):
    assert Path(package.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    # The second escaping pass deliberately sees previously escaped input.
    path = "guide/東京/São Paulo/résumé/" * 8
    total = 7
    for i in range(6500):
        url = f"https://example.org/{path}?id={i}#usage"
        total += xl_pixel_width(mdurl.encode(mdurl.encode(url)))
    print(total)


if __name__ == "__main__":
    main()
