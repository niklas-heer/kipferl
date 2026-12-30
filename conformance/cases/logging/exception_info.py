# behaviour: logging.exception.adds-the-traceback
# volatile: traceback
# known-failure: the engine cannot tell a callee which exception is being handled
# known-signature: stderr line 2: expected '<traceback>', got 'ERROR:root:again'
import logging

try:
    {}["key"]
except KeyError as error:
    logging.exception("failed: %s", error)
    logging.error("again", exc_info=True)
print("done")
