"""Fixed names and bodies from test_class.py."""


def build(trackCall):

    @trackCall
    def __hash__(self, *args):
        return hash(id(self))

    @trackCall
    def __str__(self, *args):
        return "AllTests"

    @trackCall
    def __repr__(self, *args):
        return "AllTests"

    @trackCall
    def __int__(self, *args):
        return 1

    @trackCall
    def __index__(self, *args):
        return 1

    @trackCall
    def __float__(self, *args):
        return 1.0

    @trackCall
    def __eq__(self, *args):
        return True

    @trackCall
    def __ne__(self, *args):
        return False

    @trackCall
    def __lt__(self, *args):
        return False

    @trackCall
    def __le__(self, *args):
        return True

    @trackCall
    def __gt__(self, *args):
        return False

    @trackCall
    def __ge__(self, *args):
        return True
    @trackCall
    def __add__(self, *args):
        pass
    @trackCall
    def __radd__(self, *args):
        pass
    @trackCall
    def __sub__(self, *args):
        pass
    @trackCall
    def __rsub__(self, *args):
        pass
    @trackCall
    def __mul__(self, *args):
        pass
    @trackCall
    def __rmul__(self, *args):
        pass
    @trackCall
    def __matmul__(self, *args):
        pass
    @trackCall
    def __rmatmul__(self, *args):
        pass
    @trackCall
    def __truediv__(self, *args):
        pass
    @trackCall
    def __rtruediv__(self, *args):
        pass
    @trackCall
    def __floordiv__(self, *args):
        pass
    @trackCall
    def __rfloordiv__(self, *args):
        pass
    @trackCall
    def __mod__(self, *args):
        pass
    @trackCall
    def __rmod__(self, *args):
        pass
    @trackCall
    def __divmod__(self, *args):
        pass
    @trackCall
    def __rdivmod__(self, *args):
        pass
    @trackCall
    def __pow__(self, *args):
        pass
    @trackCall
    def __rpow__(self, *args):
        pass
    @trackCall
    def __rshift__(self, *args):
        pass
    @trackCall
    def __rrshift__(self, *args):
        pass
    @trackCall
    def __lshift__(self, *args):
        pass
    @trackCall
    def __rlshift__(self, *args):
        pass
    @trackCall
    def __and__(self, *args):
        pass
    @trackCall
    def __rand__(self, *args):
        pass
    @trackCall
    def __or__(self, *args):
        pass
    @trackCall
    def __ror__(self, *args):
        pass
    @trackCall
    def __xor__(self, *args):
        pass
    @trackCall
    def __rxor__(self, *args):
        pass
    @trackCall
    def __contains__(self, *args):
        pass
    @trackCall
    def __getitem__(self, *args):
        pass
    @trackCall
    def __setitem__(self, *args):
        pass
    @trackCall
    def __delitem__(self, *args):
        pass
    @trackCall
    def __neg__(self, *args):
        pass
    @trackCall
    def __pos__(self, *args):
        pass
    @trackCall
    def __abs__(self, *args):
        pass
    @trackCall
    def __init__(self, *args):
        pass
    return {
        '__hash__': __hash__,
        '__str__': __str__,
        '__repr__': __repr__,
        '__int__': __int__,
        '__index__': __index__,
        '__float__': __float__,
        '__eq__': __eq__,
        '__ne__': __ne__,
        '__lt__': __lt__,
        '__le__': __le__,
        '__gt__': __gt__,
        '__ge__': __ge__,
        '__add__': __add__,
        '__radd__': __radd__,
        '__sub__': __sub__,
        '__rsub__': __rsub__,
        '__mul__': __mul__,
        '__rmul__': __rmul__,
        '__matmul__': __matmul__,
        '__rmatmul__': __rmatmul__,
        '__truediv__': __truediv__,
        '__rtruediv__': __rtruediv__,
        '__floordiv__': __floordiv__,
        '__rfloordiv__': __rfloordiv__,
        '__mod__': __mod__,
        '__rmod__': __rmod__,
        '__divmod__': __divmod__,
        '__rdivmod__': __rdivmod__,
        '__pow__': __pow__,
        '__rpow__': __rpow__,
        '__rshift__': __rshift__,
        '__rrshift__': __rrshift__,
        '__lshift__': __lshift__,
        '__rlshift__': __rlshift__,
        '__and__': __and__,
        '__rand__': __rand__,
        '__or__': __or__,
        '__ror__': __ror__,
        '__xor__': __xor__,
        '__rxor__': __rxor__,
        '__contains__': __contains__,
        '__getitem__': __getitem__,
        '__setitem__': __setitem__,
        '__delitem__': __delitem__,
        '__neg__': __neg__,
        '__pos__': __pos__,
        '__abs__': __abs__,
        '__init__': __init__,
    }
