
def outer():
    class Cls:
        global x
        type Alias = x
    Cls.x = "class"
    return Cls
