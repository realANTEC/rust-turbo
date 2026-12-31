from counting import count_vowels


def main():
    total = 0
    for i in range(6_000):
        text = "Counting vowels in a batch of sample text. " * 52 + str(i)
        total += count_vowels(text)
    print(total)


if __name__ == "__main__":
    main()
