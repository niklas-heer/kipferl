from _structseq import StructSequence as _StructSequence

path = []
modules = {}
meta_path = []
path_hooks = []
warnoptions = []
orig_argv = []
builtin_module_names = ()
dont_write_bytecode = True
maxsize = 9223372036854775807
maxunicode = 1114111
api_version = 1013
abiflags = ""
float_repr_style = "short"
pycache_prefix = None
platlibdir = "lib"
copyright = "Copyright (c) Kipferl contributors"
ps1 = ">>> "
ps2 = "... "
_interned = {}


# As in CPython, each record hides its class.
class version_info(_StructSequence):
    _title = "sys.version_info"
    _fields = ("major", "minor", "micro", "releaselevel", "serial")


class flags(_StructSequence):
    _title = "sys.flags"
    _fields = ("debug", "inspect", "interactive", "optimize",
               "dont_write_bytecode", "no_user_site", "no_site",
               "ignore_environment", "verbose", "bytes_warning", "quiet",
               "hash_randomization", "isolated", "dev_mode", "utf8_mode",
               "warn_default_encoding", "safe_path", "int_max_str_digits")


class float_info(_StructSequence):
    _title = "sys.float_info"
    _fields = ("max", "max_exp", "max_10_exp", "min", "min_exp", "min_10_exp",
               "dig", "mant_dig", "epsilon", "radix", "rounds")


class _Implementation:
    def __init__(self, version):
        self.name = "pocketpy"
        self.cache_tag = None
        self.version = version
        self.hexversion = 0x030C00F0

    def __repr__(self):
        return "namespace(name=%r, cache_tag=%r, version=%r, hexversion=%r)" % (
            self.name, self.cache_tag, self.version, self.hexversion)


# The language version whose behaviour Kipferl follows.
version_info = version_info((3, 12, 0, "final", 0))
hexversion = 0x030C00F0
implementation = _Implementation(version_info)
flags = flags((0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, False, 1, 0, False, 0))
float_info = float_info((1.7976931348623157e+308, 1024, 308,
                         2.2250738585072014e-308, -1021, -307, 15, 53,
                         2.220446049250313e-16, 2, 1))


def exit(status=None):
    raise SystemExit() if status is None else SystemExit(status)


def intern(string):
    if not isinstance(string, str):
        raise TypeError("intern() argument must be str, not "
                        + type(string).__name__)
    return _interned.setdefault(string, string)


def audit(event, *args):
    """Tell audit hooks about an event. Kipferl has none, so nothing runs."""


def get_int_max_str_digits():
    return 0


def getswitchinterval():
    return 0.005


def getdefaultencoding():
    return "utf-8"


def getfilesystemencoding():
    return "utf-8"


def getfilesystemencodeerrors():
    return "surrogateescape"


def is_finalizing():
    return False


def displayhook(value):
    if value is not None:
        print(repr(value))
