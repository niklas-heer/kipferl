from _structseq import StructSequence as _StructSequence


class struct_group(_StructSequence):
    _title = "grp.struct_group"
    _fields = ("gr_name", "gr_passwd", "gr_gid", "gr_mem")


def getgrgid(id):
    if not isinstance(id, int):
        raise TypeError("gid should be integer, not %s" % type(id).__name__)
    if not -1 <= id < 1 << 32:
        # CPython says so for a large number, too.
        raise OverflowError("gid is less than minimum")
    row = _find(id)
    if row is None:
        raise KeyError("getgrgid(): gid not found: %d" % (-1 if id == (1 << 32) - 1 else id))
    return struct_group(row)


def getgrnam(name):
    if not isinstance(name, str):
        raise TypeError("getgrnam() argument 'name' must be str, not %s" % type(name).__name__)
    row = _find(name)
    if row is None:
        raise KeyError("getgrnam(): name not found: %r" % name)
    return struct_group(row)


def getgrall():
    return [struct_group(row) for row in _all()]
