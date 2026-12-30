# behaviour: logging.getLogger.builds-a-tree-of-loggers
import logging
import sys

logging.basicConfig(format="%(name)s %(message)s", stream=sys.stdout, level=logging.INFO)
deep = logging.getLogger("a.b.c")
middle = logging.getLogger("a.b")
top = logging.getLogger("a")
print(deep.parent.name, middle.parent.name, top.parent.name, logging.getLogger("a.b") is middle, top.getChild("b") is middle)
top.setLevel(logging.ERROR)
print(deep.getEffectiveLevel(), logging.getLevelName(40), logging.getLevelName("INFO"), logging.getLevelName(41))
deep.warning("hidden")
deep.setLevel("DEBUG")
deep.debug("shown")


class OnlyShort(logging.Filter):
    def filter(self, record):
        return len(record.getMessage()) < 8


deep.addFilter(OnlyShort())
deep.info("short")
deep.info("far too long")
logging.disable(logging.CRITICAL)
deep.critical("no")
logging.disable(logging.NOTSET)
adapter = logging.LoggerAdapter(deep, {"user": "tim"})
adapter.info("hi %s", 1)
for wrong in ("LOUD", 2.5):
    try:
        deep.setLevel(wrong)
    except (ValueError, TypeError) as error:
        print(type(error).__name__, error)
