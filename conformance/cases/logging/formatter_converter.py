# behaviour: logging.Formatter.converter.is-called-with-the-seconds-alone
import logging
import time


class Clock(logging.Formatter):
    converter = time.gmtime

    def formatTime(self, record, datefmt=None):
        return time.strftime("%H:%M:%S", self.converter(record.created))


class Later(logging.Formatter):
    def converter(self, seconds):
        return time.gmtime(seconds + 60)


record = logging.makeLogRecord({"msg": "text", "created": 3661.5, "msecs": 500})
print(logging.Formatter().converter(86400 * 2)[:2], logging.Formatter.converter is time.localtime)
for formatter in (Clock, Later):
    print(formatter("%(asctime)s %(message)s").format(record), formatter().converter(5)[:6])
own = logging.Formatter("%(asctime)s")
own.converter = time.gmtime
print(own.format(record), own.converter(1)[5])
