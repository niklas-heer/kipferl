# behaviour: logging.basicConfig.sets-level-format-and-stream
import logging
import sys

logging.basicConfig(level=logging.DEBUG, format="%(levelname)-8s|%(name)s|%(message)s", stream=sys.stdout)
logging.basicConfig(level=logging.ERROR, format="ignored")
logging.debug("one %(key)s", {"key": "value"})
log = logging.getLogger("app.db")
log.info("two")
log.warning("%5.2f%%", 12.345)
log.log(25, "custom")
logging.addLevelName(25, "NOTICE")
log.log(25, "named")
logging.basicConfig(force=True, format="{levelname}:{message:>6}", style="{", stream=sys.stdout, level="INFO")
log.info("three")
log.debug("hidden")
logging.basicConfig(force=True, format="$levelname $$ ${message}", style="$", stream=sys.stdout)
log.error("four")
for options in ({"force": True, "style": "?"}, {"force": True, "colour": 1}, {"force": True, "stream": sys.stdout, "filename": "x"}, {"force": True, "format": "no fields"}):
    try:
        logging.basicConfig(**options)
    except ValueError as error:
        print(error)
