from _multibytecodec import _getcodec


def getcodec(name, /):
    return _getcodec(name, ["cp949","euc_kr","johab"])
