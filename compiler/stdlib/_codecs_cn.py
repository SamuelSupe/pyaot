from _multibytecodec import _getcodec


def getcodec(name, /):
    return _getcodec(name, ["gb18030","gb2312","gbk","hz"])
