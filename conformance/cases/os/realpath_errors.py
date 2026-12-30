# behaviour: os.path.realpath.keeps-what-it-cannot-resolve
# behaviour: os.path.realpath.raises-every-error-when-strict
# behaviour: os.path.ALLOW_MISSING.lets-realpath-raise-all-but-a-missing-file
# behaviour: os.path.realpath.follows-more-than-forty-links-in-a-row
import errno
import os
import tempfile

with tempfile.TemporaryDirectory() as folder:
    folder = os.path.realpath(folder)
    os.chdir(folder)
    os.makedirs("d/e/f")
    os.makedirs("locked/inside")
    with open("file", "w") as file:
        file.write("x")
    links = {"loop": "loop", "a": "b", "b": "a", "de": "d/e", "gone": "missing/x", "lf": "file", "d/up": "../d", "in": "locked/inside", "tol": "de/../loop", "dot": "."}
    for name, target in links.items():
        os.symlink(target, name)
    previous = "file"
    for number in range(45):
        os.symlink(previous, f"n{number}")
        previous = f"n{number}"
    os.chmod("locked", 0)
    paths = ["", "file", "lf", "de/f/../..", "d/up/up/e", "missing", "missing/../file", "gone/y", "file/x", "file/x/..", "lf/x", "loop", "loop/x/../y", "loop/../file", "a", "b/x", "tol/x", "locked/inside/x", "in", "x" * 300, "d/" + "y" * 300 + "/z", "n44", "dot/" * 50 + "file", b"lf/x", b"de"]
    for path in paths:
        for strict in (False, os.path.ALLOW_MISSING, True):
            try:
                result = os.fsdecode(os.path.realpath(path, strict=strict)).replace(folder, "TOP")
            except OSError as error:
                # An unlocked folder has no errors for root
                result = f"{type(error).__name__} {errno.errorcode[error.errno]} {error.filename!r:.40}"
            print(f"{path!r:.30}", result[:60])
    os.chmod("locked", 0o700)
    os.chdir("/")
