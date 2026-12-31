import mdurl
from xlsxwriter.utility import CHAR_WIDTHS, xl_pixel_width

for text, expected in [("", ""), ("100%", "100%25"), ("hello world", "hello%20world"),
                       ("π", "%CF%80"), ("/guide?q=%20", "/guide?q=%20")]:
    encoded = mdurl.encode(text)
    assert encoded == expected
    assert xl_pixel_width(encoded) == sum(CHAR_WIDTHS.get(c, 8) for c in expected)
