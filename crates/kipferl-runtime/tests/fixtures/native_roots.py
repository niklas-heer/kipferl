# Python code that runs in the middle of a native call and collects garbage.
# Every value that the native code still needs must survive that. The expected
# output comes from CPython 3.12.14.
import fnmatch, gc, io, os, subprocess, sys, time, shutil, tempfile

N = 0
def fresh(text):
    global N
    N += 1
    junk = [str(i) * 5 for i in range(50)]
    gc.collect()
    return "".join([text, "-"] + [str(N)])[: len(text)]

class P:
    def __init__(self, text): self.text = text
    def __fspath__(self): return fresh(self.text)

def show(call):
    try: print(call())
    except Exception as e: print(type(e).__name__, e, getattr(e, "filename", None), getattr(e, "filename2", None))
    gc.collect()

A, B = "missing-directory/a-rather-long-name", "another-missing-directory/with-a-long-name"
for f in (os.rename, os.replace, os.link):
    show(lambda: f(P(A), P(B)))
show(lambda: os.stat(P(A))); show(lambda: open(P(A))); show(lambda: os.listdir(P(A)))
def failing_name(*arguments, **options):
    try: subprocess.run(*arguments, **options)
    except FileNotFoundError as error: return type(error.filename).__name__, error.errno
show(lambda: failing_name([P(A), P("x" * 40)])); show(lambda: failing_name(["true"], cwd=P(A)))
show(lambda: subprocess.run([P("echo"), P("y" * 40), P("z" * 40)], capture_output=True).stdout)
show(lambda: shutil.copy(P(A), P(B)))
show(lambda: fnmatch.fnmatch(P("some-long-file-name.txt"), P("some-long-*.txt")))
show(lambda: os.path.commonprefix([P("some/long/prefix/a"), P("some/long/prefix/b")]))
show(lambda: os.path.relpath(P("some/long/prefix/a"), P("some/long/other/b")))

def opener(path, flags):
    fresh("x"); return os.open("made-by-the-opener.txt", flags, 0o600)
with open(P("a-long-name-that-the-opener-ignores"), "w", opener=opener) as f:
    print(f.name, f.write("text")); gc.collect(); print(f.name, repr(f))

class Shrinks:
    def __init__(self, items, text): self.items, self.text = items, text
    def __fspath__(self): self.items.clear() if len(self.items) > 3 else None; return fresh(self.text)
items = []; items.extend([Shrinks(items, "echo"), "a" * 40, "b" * 40, "c" * 40])
show(lambda: subprocess.run(items, executable="/bin/echo", capture_output=True).returncode)
class Index:
    def __init__(self, items, n): self.items, self.n = items, n
    def __index__(self): fresh("x"); return self.n
t = []; t.extend([Index(t, n) for n in (2024, 1, 2, 3, 4, 5, 0, 1, 0)])
show(lambda: time.asctime(tuple(t)))

class Raw(io.BytesIO):
    @property
    def name(self): return fresh("a-name-that-is-computed-every-time")
w = io.TextIOWrapper(Raw(b"line one\nline two\n")); gc.collect(); print(w.name, w.readline(), w.read())

class Target:
    def __init__(self): self.seen = []
    def write(self, text): fresh("x"); self.seen.append(text)
    def flush(self): fresh("x")
old = sys.stdout
class Evil:
    def __str__(self): sys.stdout = old; fresh("x"); return "evil text"
target = sys.stdout = Target(); print("before", Evil(), "after", sep=", "); print(target.seen)
sys.stdout = io.TextIOWrapper(io.BytesIO()); print(Evil(), Evil()); sys.stdout = old

class Computed(OSError):
    @property
    def errno(self): return fresh("an-error-number-as-text")
    @property
    def strerror(self): return fresh("a-reason-that-is-computed")
    @property
    def filename(self): return fresh("a-file-name-that-is-computed")
    @property
    def filename2(self): return fresh("a-second-name-that-is-computed")
print(Computed())
class Text:
    def __str__(self): fresh("x"); return "text"
print(OSError(Text(), Text(), "name"))
print(repr(OSError(2, fresh("a-long-message-here"), fresh("a-long-file-name-here"))))
