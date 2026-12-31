from counting import count_vowels

for sample, expected in [("", 0), ("aEiOu", 5), ("rhythm", 0), ("café", 1), ("A\x00Ωo", 2)]:
    if count_vowels(sample) != expected:
        raise SystemExit(f"wrong result for {sample!r}")
