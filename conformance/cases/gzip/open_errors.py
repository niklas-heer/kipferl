# behaviour: gzip.open.rejects-wrong-arguments
# behaviour: gzip.open.reports-damaged-files
# profiles: full
import gzip
import io

good = gzip.compress(b"abc" * 50, mtime=5)
for action in (
    lambda: gzip.open("a.gz", "rbt"),
    lambda: gzip.open("a.gz", "rb", encoding="utf-8"),
    lambda: gzip.open("missing.gz"),
    lambda: gzip.open(5.5),
    lambda: gzip.open(io.BytesIO(), "wb").read(),
    lambda: gzip.open(io.BytesIO(good)).write(b"x"),
    lambda: gzip.open(io.BytesIO(), "wb").write("text"),
    lambda: gzip.open(io.BytesIO(b"plain text")).read(),
    lambda: gzip.open(io.BytesIO(good[:20])).read(),
    lambda: gzip.open(io.BytesIO(good[:-8] + b"1234" + good[-4:])).read(),
):
    try:
        print(action())
    except (OSError, ValueError, TypeError, EOFError) as error:
        print(type(error).__name__, error)
