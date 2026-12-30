# behaviour: logging.Formatter.converter.can-be-replaced-for-all-formatters
import logging
import time

logging.Formatter.converter = time.gmtime
print(logging.Formatter().converter(3661)[3:6], logging.Formatter("%(asctime)s").format(logging.makeLogRecord({"created": 3661.5, "msecs": 500})))
