def score(start, count):
    return sum((i * 37 % 1009) * (i % 97 + 1) for i in range(start, start + count))
