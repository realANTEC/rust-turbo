"""Measure the total spreadsheet width of a documentation link column."""
from pathlib import Path
import mdurl
import xlsxwriter
from xlsxwriter.utility import xl_pixel_width

for package in (mdurl, xlsxwriter):
    assert Path(package.__file__).resolve().parent.parent == Path(__file__).resolve().parent


def main():
    total = 0
    for i in range(48000):
        url = (f"https://example.org/guide/{i}/São Paulo/東京/installation notes/"
               f"troubleshooting and support?group={i % 27}&format=full%20text#résumé")
        total += xl_pixel_width(mdurl.encode(url))
    print(total)


if __name__ == "__main__":
    main()
