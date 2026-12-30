from _structseq import StructSequence as _StructSequence


class struct_passwd(_StructSequence):
    _title = "pwd.struct_passwd"
    _fields = ("pw_name", "pw_passwd", "pw_uid", "pw_gid", "pw_gecos", "pw_dir", "pw_shell")


def getpwuid(uid, /):
    if not isinstance(uid, int):
        raise TypeError("uid should be integer, not %s" % type(uid).__name__)
    row = _find(uid)
    if row is None:
        if uid == (1 << 32) - 1:
            uid = -1
        shown = ": %d" % uid if -1 <= uid < 1 << 32 else ""
        raise KeyError("getpwuid(): uid not found" + shown)
    return struct_passwd(row)


def getpwnam(name, /):
    if not isinstance(name, str):
        raise TypeError("getpwnam() argument must be str, not %s" % type(name).__name__)
    row = _find(name)
    if row is None:
        raise KeyError("getpwnam(): name not found: %r" % name)
    return struct_passwd(row)


def getpwall():
    return [struct_passwd(row) for row in _all()]
