# behaviour: logging.Handler.emits-records-of-a-subclass
import logging
import time


class Collect(logging.Handler):
    def __init__(self):
        super().__init__(level=logging.INFO)
        self.lines = []

    def emit(self, record):
        self.lines.append((record.levelname, record.getMessage(), record.args, record.user, self.format(record)))


handler = Collect()
log = logging.getLogger("collect")
log.setLevel(1)
log.addHandler(handler)
log.propagate = False
log.info("hello %s", "you", extra={"user": "tim"})
log.debug("hidden", extra={"user": "tim"})
print(handler.lines, handler)
record = logging.makeLogRecord({"msg": "made", "levelname": "INFO", "created": 0.25, "msecs": 250.0})
formatter = logging.Formatter("%(asctime)s %(message)s", datefmt="%H:%M")
print(formatter.format(record), "|", logging.Formatter("%(asctime)s %(message)s").format(record), "|", formatter.usesTime())
try:
    log.info("clash", extra={"message": "x"})
except KeyError as error:
    print(error)
formatter.converter = time.gmtime
print(formatter.format(record))
