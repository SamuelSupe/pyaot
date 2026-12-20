
T = "global"
class C:
    T = "class"
    type Alias[T] = [T for _ in (1,)]
