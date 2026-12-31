from xlsxwriter.utility import CHAR_WIDTHS, cell_autofit_width, xl_pixel_width

for text in ["", "iiii", "W.W", "Δ € 👀", "Order #047", "ABCxyz-123", "a\nβ"] + list(CHAR_WIDTHS):
    width = sum(CHAR_WIDTHS.get(char, 8) for char in text)
    assert xl_pixel_width(text) == width
    assert cell_autofit_width(text) == (width + 7 if text else 0)
