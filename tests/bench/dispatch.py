class Counter:
    def __init__(self):
        self.n = 0
    def add(self, index):
        self.n = self.n + index

def compute(n):
    c = Counter()
    for i in range(n):
        c.add(i)
    return c.n
