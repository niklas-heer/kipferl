# behaviour: logging.exception.adds-the-traceback
# volatile: traceback
import logging

try:
    {}["key"]
except KeyError as error:
    logging.exception("failed: %s", error)
    logging.error("again", exc_info=True)
print("done")
