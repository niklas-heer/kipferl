# Adapted from CPython 3.12 Lib/linecache.py. See LICENSE-PSF.txt.

__all__ = ["getline", "clearcache", "checkcache", "lazycache"]

cache = {}


def clearcache():
    cache.clear()


def getline(filename, lineno, module_globals=None):
    lines = getlines(filename, module_globals)
    if 1 <= lineno <= len(lines):
        return lines[lineno - 1]
    return ''


def getlines(filename, module_globals=None):
    if filename in cache:
        return cache[filename]
    return updatecache(filename, module_globals)


def checkcache(filename=None):
    if filename is None:
        cache.clear()
    elif filename in cache:
        del cache[filename]


def updatecache(filename, module_globals=None):
    if not filename or (filename.startswith('<') and filename.endswith('>')):
        return []
    try:
        with open(filename, 'r') as fp:
            text = fp.read()
    except Exception:
        return []
    lines = [line + '\n' for line in text.split('\n')]
    if lines and lines[-1] == '\n':
        lines.pop()
    cache[filename] = lines
    return lines


def lazycache(filename, module_globals):
    return False
