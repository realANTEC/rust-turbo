def count_spaces(text: str) -> int:
    """Count literal space characters."""
    total = 0
    for ch in text:
        if ch == " ":
            total += 1
    return total
