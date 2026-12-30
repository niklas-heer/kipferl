# behaviour: logging.LoggerAdapter.names-the-place-of-the-call
import logging
import sys

logging.basicConfig(stream=sys.stdout, level=logging.DEBUG, format="%(funcName)s|%(lineno)d|%(user)s|%(message)s")
adapter = logging.LoggerAdapter(logging.getLogger("adapter"), {"user": "ada"})
adapter.info("module level")


def helper():
    adapter.warning("in the helper")
    adapter.log(30, "for the caller", stacklevel=2)


def caller():
    helper()


caller()
