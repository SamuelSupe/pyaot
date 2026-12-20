"""   模块
\t标题
\t  第二行

    """

class C:
    """ leading
        内容
            child
        """

    def method(self):
        """
            α\tX

          body
        """

def f():
    """    trail
    """

def g():
    """  first """ "and more\n  分支\r\tlast"

def h():
    return """    non-doc
            literal
      """

print(repr(__doc__), repr(C.__doc__), repr(C.method.__doc__))
print(repr(f.__doc__), repr(g.__doc__), repr(h()), h.__doc__)
print(("α\tX\n\tY").expandtabs(4))
