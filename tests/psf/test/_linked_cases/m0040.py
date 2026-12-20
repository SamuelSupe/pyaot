
x = "global"
def outer():
    x = "nonlocal"
    class Cls:
        nonlocal x
        type Alias = x
        x = "class"
    return Cls
