# behaviour: logging.Formatter.names-the-place-of-the-call
# behaviour: logging.info.names-the-place-of-the-call
import logging
import os
import sys

FORMAT = "%(filename)s|%(module)s|%(funcName)s|%(lineno)d|%(message)s"
logging.basicConfig(stream=sys.stdout, level=logging.DEBUG, format=FORMAT)
logging.info("module level")


def function():
    logging.warning("function")
    logging.getLogger("a.b").error("logger")
    logging.log(20, "log")


class Service:
    def method(self):
        logging.info("method")
        (lambda: logging.info("lambda"))()
        [logging.info("comprehension") for _ in range(1)]

        def inner():
            logging.info("inner")

        inner()


def generator():
    logging.info("generator")
    yield 1


function()
Service().method()
list(generator())
logging.info(
    "several %s",
    "lines",
)
try:
    int("x")
except ValueError as error:
    print(type(error).__name__, error.args)
    logging.getLogger().handlers[0].setFormatter(logging.Formatter(FORMAT + "|%(exc_text)s"))
    logging.error("with an error")


class Paths(logging.Handler):
    def emit(self, record):
        print(os.path.isabs(record.pathname), os.path.basename(record.pathname), record.lineno)


logging.getLogger("paths").addHandler(Paths())
logging.getLogger("paths").propagate = False
logging.getLogger("paths").info("path")
