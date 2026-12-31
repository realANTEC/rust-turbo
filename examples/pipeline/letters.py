def count_vowels(text: str) -> int:
    """Count English ASCII vowels."""
    total = 0
    for ch in text:
        if ch in "aeiouAEIOU":
            total += 1
    return total
