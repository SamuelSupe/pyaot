
x = "global"
def outer():
    x = "nonlocal"
    class Cls:
        global x
        type Alias = x
        x = "global from class"
    Cls.x = "class"
    return Cls
