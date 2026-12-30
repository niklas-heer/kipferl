# behaviour: logging.FileHandler.writes-what-its-level-allows
import io
import logging

log = logging.getLogger("tool")
log.setLevel(logging.DEBUG)
log.propagate = False
stream = io.StringIO()
console = logging.StreamHandler(stream)
console.setLevel(logging.WARNING)
console.setFormatter(logging.Formatter("%(name)s: %(message)s"))
file = logging.FileHandler("run.log", mode="w", encoding="utf-8")
file.setFormatter(logging.Formatter("%(levelno)s %(message)s"))
log.addHandler(console)
log.addHandler(file)
log.addHandler(console)
log.debug("détail")
log.warning("careful")
log.removeHandler(console)
log.error("only in the file")
file.close()
print(repr(stream.getvalue()), len(log.handlers), log.hasHandlers(), console)
print(repr(open("run.log", encoding="utf-8").read()))
log.addHandler(logging.NullHandler())
