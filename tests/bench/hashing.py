def compute(n):
    counts = {}
    for i in range(n):
        key = i % 257
        counts[key] = counts.get(key, 0) + 1
    return sum(counts.values()), len(counts)
