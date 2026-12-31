def count_vowels(text: str) -> int:
    """Count ASCII vowels in a string. All other characters are ignored."""
    total = 0
    for letter in text:
        if letter in "aeiouAEIOU":
            total += 1
    return total
