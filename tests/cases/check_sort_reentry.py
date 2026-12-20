items=[4,3,2]
class Key:
    def __init__(self,n): self.n=n
    def __lt__(self,y):
        items.append(0)
        items.pop()
        return self.n<y.n
try: items.sort(key=Key)
except ValueError as e: print(e,items)
class Final:
    def __init__(self,n): self.n=n
    def __lt__(self,y): return self.n<y.n
    def __del__(self): items.append(42)
try: items.sort(key=Final,reverse=True)
except ValueError as e: print(e,items)

