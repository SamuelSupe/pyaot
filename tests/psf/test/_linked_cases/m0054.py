
def f():
    class X[T]: pass
    _X_foo = 2
    __foo = 1
    assert locals()['__foo'] == 1
    return __foo
