def count_digits(text: str) -> int:
    """Only ASCII decimal digits contribute."""
    total = 0
    for ch in text:
        if ch in "0123456789":
            total += 1
    return total
