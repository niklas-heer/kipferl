# behaviour: logging.Formatter.converter.can-be-replaced-for-all-formatters
# known-failure: a built-in function that is an attribute of a class is bound to the instance and gets it as an argument
# known-signature: TypeError: gmtime() takes from 0 to 1 positional arguments but 2 were given
import logging
import time

logging.Formatter.converter = time.gmtime
print(logging.Formatter().converter(3661)[3:6], logging.Formatter("%(asctime)s").format(logging.makeLogRecord({"created": 3661.5, "msecs": 500})))
