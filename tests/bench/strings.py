def compute(n):
    total = 0
    for i in range(n):
        line = f"  section-{i}: 观测云 example  "
        total += len(line.strip().replace("-", ".").upper().split(":")[1])
    return total
