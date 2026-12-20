def compute(n):
    total = 0
    index = 0
    while index < n:
        total += index * 3 + 1
        index += 1
    return total
