def get_content(name):
    import pkgutil
    return pkgutil.get_data(__package__, name)
