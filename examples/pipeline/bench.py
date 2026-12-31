"""Independent modules, weighted so that the hottest function changes after a port."""
from letters import count_vowels
from digits import count_digits
from spacing import count_spaces


def main():
    vowels = digits = spaces = 0
    for i in range(5_000):
        row = "Sample data for batch 12, row 34. " * 15 + str(i)
        vowels += count_vowels(row * 5)
        digits += count_digits(row * 3)
        spaces += count_spaces(row * 2)
    print(vowels, digits, spaces)


if __name__ == "__main__":
    main()
